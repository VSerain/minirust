//! Lecture d'un morceau : la source remplit l'anneau, et cette partie le vide vers
//! la sortie audio. `pump` est à appeler en boucle, il ne bloque jamais longtemps.
use super::{feeder, health};
use super::sink::Sink;
use super::wav_source::WavSource;
use crate::engine::codecs::format::Format;
use crate::engine::codecs::stock::StockCodec;
use crate::engine::storage::fat::{Entry, Volume};
use crate::engine::storage::file::File;
use crate::engine::effects::equalizer::Equalizer;
use crate::engine::storage::settings::{Choice, Settings, EQ_BANDS};
use echo_sdk::audio::{self, Rate};
use super::output;
use echo_sdk::dma;

const WAV_BITS: u32 = 16;
const WAV_CHANNELS: u32 = 2;
const KILO: u32 = 1000;
const MILLISECONDS: u64 = 1000;

enum Source {
    Wav(WavSource),
    Codec(StockCodec),
}

impl Source {
    fn open(entry: &Entry, volume: &mut Volume) -> Option<Source> {
        let mut file = File::new(entry);
        match Format::detect(entry, &mut file, volume)? {
            // Notre lecteur WAV s'arrête au 16 bits stéréo : le reste passe par le décodeur.
            Format::Wav => WavSource::open(file, volume).map(Source::Wav).or_else(|| {
                StockCodec::open(Format::Wav, File::new(entry), volume).map(Source::Codec)
            }),
            format => StockCodec::open(format, file, volume).map(Source::Codec),
        }
    }

    fn hertz(&self) -> u32 {
        match self {
            Source::Wav(source) => source.hertz(),
            Source::Codec(source) => source.hertz(),
        }
    }

    fn duration_ms(&self) -> u32 {
        match self {
            Source::Wav(source) => source.duration_ms(),
            Source::Codec(source) => source.duration_ms(),
        }
    }

    fn pump(&mut self, volume: &mut Volume, sink: &mut Sink) {
        match self {
            Source::Wav(source) => source.pump(volume, sink),
            Source::Codec(source) => source.pump(volume, sink),
        }
    }

    fn finished(&self) -> bool {
        match self {
            Source::Wav(source) => source.finished(),
            Source::Codec(source) => source.finished(),
        }
    }

    /// Vrai si la source a du travail sans attendre personne.
    fn busy(&self, sink: &Sink) -> bool {
        match self {
            Source::Wav(source) => source.busy(sink),
            Source::Codec(source) => source.busy(sink),
        }
    }

    fn stop(&self) {
        if let Source::Codec(source) = self {
            source.stop();
        }
    }

    fn seek(&mut self, position_ms: u32) {
        match self {
            Source::Wav(source) => source.seek(position_ms),
            Source::Codec(source) => source.seek(position_ms),
        }
    }
}

fn rate(hertz: u32) -> Option<Rate> {
    match hertz {
        44_100 => Some(Rate::Hz44100),
        48_000 => Some(Rate::Hz48000),
        88_200 => Some(Rate::Hz88200),
        96_000 => Some(Rate::Hz96000),
        176_400 => Some(Rate::Hz176400),
        192_000 => Some(Rate::Hz192000),
        _ => None,
    }
}

pub struct Stream {
    source: Source,
    sink: Sink,
    /// Position du dernier saut. Les trames jouées depuis sont comptées par `feeder`.
    start_ms: u32,
    /// Vrai quand le son sort en continu : un anneau vide est alors une coupure. Faux au
    /// départ, après une pause ou un saut, le temps que l'anneau se remplisse.
    flowing: bool,
}

impl Stream {
    /// Ouvre un fichier et prépare la sortie. `None` si le format n'est pas pris en charge.
    pub fn open(volume: &mut Volume, entry: &Entry, settings: &Settings) -> Option<Stream> {
        let source = Source::open(entry, volume)?;
        let Some(rate) = rate(source.hertz()) else {
            source.stop();
            return None;
        };
        feeder::reset();
        audio::start(rate);
        output::apply(settings);
        output::set_rate(rate);
        let mut sink = Sink::default();
        sink.set_equalizer(Equalizer::new(settings.get(Choice::Equalizer), source.hertz(), &settings.custom_eq));
        Some(Stream { source, sink, start_ms: 0, flowing: false })
    }

    /// Fait avancer la lecture. Renvoie `false` quand le morceau est terminé.
    pub fn pump(&mut self, volume: &mut Volume, paused: bool) -> bool {
        self.source.pump(volume, &mut self.sink);
        if paused {
            feeder::pause();
            self.flowing = false;
            return true;
        }
        let finished = self.source.finished();
        if !finished {
            self.check_health();
        }
        // On attend un bloc entier : repartir sur trois fois rien casserait le son à nouveau.
        if finished || self.sink.ring.len() >= dma::MAX_BLOCK as usize {
            feeder::resume();
            self.flowing = !finished;
        }
        !(finished && feeder::idle() && self.sink.ring.len() == 0)
    }

    /// Vrai si `pump` a du travail à faire tout de suite. Sinon on peut dormir : la mailbox
    /// et la fin d'un bloc de son réveillent le processeur.
    pub fn busy(&self) -> bool {
        self.source.busy(&self.sink)
    }

    /// Note la réserve d'avance, et une coupure si l'anneau s'est vidé en pleine lecture.
    fn check_health(&mut self) {
        let low = feeder::take_low_water();
        if !self.flowing {
            return;
        }
        if let Some(samples) = low {
            let frames = (samples / WAV_CHANNELS as usize) as u64;
            health::note_reserve((frames * MILLISECONDS / self.source.hertz().max(1) as u64) as u32);
        }
        if feeder::idle() {
            health::note_underrun();
            self.flowing = false;
        }
    }

    /// Saute à `position_ms`. Ce qui était prêt à sortir est abandonné.
    pub fn seek(&mut self, position_ms: u32) {
        self.flowing = false;
        feeder::reset();
        self.source.seek(position_ms);
        self.start_ms = position_ms;
    }

    /// Arrête le décodeur, et la sortie une fois le bloc en cours joué.
    pub fn stop(&self) {
        self.source.stop();
        feeder::reset();
    }

    pub fn hertz(&self) -> u32 {
        self.source.hertz()
    }

    pub fn bits(&self) -> u32 {
        match &self.source {
            Source::Wav(_) => WAV_BITS,
            Source::Codec(source) => source.bits(),
        }
    }

    pub fn format(&self) -> Format {
        match &self.source {
            Source::Wav(_) => Format::Wav,
            Source::Codec(source) => source.format(),
        }
    }

    pub fn position_ms(&self) -> u32 {
        self.start_ms + (feeder::played_frames() as u64 * MILLISECONDS / self.source.hertz() as u64) as u32
    }

    pub fn duration_ms(&self) -> u32 {
        self.source.duration_ms()
    }

    /// Débit en kbit/s.
    pub fn bitrate(&self) -> u32 {
        match &self.source {
            Source::Wav(source) => source.hertz() * WAV_BITS * WAV_CHANNELS / KILO,
            Source::Codec(source) => source.bitrate(),
        }
    }

    /// Change l'égaliseur du morceau en cours.
    pub fn set_equalizer(&mut self, preset: usize, bands: &[i8; EQ_BANDS]) {
        let hertz = self.source.hertz();
        self.sink.set_equalizer(Equalizer::new(preset, hertz, bands));
    }
}
