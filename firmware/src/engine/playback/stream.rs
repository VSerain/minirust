//! Lecture d'un morceau : la source remplit l'anneau, et cette partie le vide vers
//! la sortie audio. `pump` est à appeler en boucle, il ne bloque jamais longtemps.
use minirust_sdk::{clock, interrupts};
const REPORT_MS: u32 = 2000;
use crate::engine::trace;
use super::{feeder, health};
use super::ring;
use super::sink::Sink;
use super::wav_source::WavSource;
use crate::engine::codecs::format::Format;
use crate::engine::codecs::modules;
use crate::engine::codecs::ours::OurCodec;
use crate::engine::codecs::stock::StockCodec;
use crate::engine::storage::fat::{Entry, Volume};
use crate::engine::storage::file::File;
use crate::engine::effects::equalizer::Equalizer;
use crate::engine::storage::settings::{Choice, Settings, EQ_BANDS};
use minirust_sdk::audio::{self, Rate};
use super::output;
use minirust_sdk::dma;

const WAV_BITS: u32 = 16;
const WAV_CHANNELS: u32 = 2;
const KILO: u32 = 1000;
const MILLISECONDS: u64 = 1000;

enum Source {
    Wav(WavSource),
    Codec(StockCodec),
    /// Notre programme du cœur 1 : il décode et égalise.
    Ours(OurCodec),
}

impl Source {
    fn open(entry: &Entry, volume: &mut Volume) -> Option<Source> {
        let mut file = File::new(entry);
        match Format::detect(entry, &mut file, volume)? {
            // Formats confiés à notre programme du cœur 1 (`coeur1 wav|mp3|flac on`). Un
            // fichier qu'il refuse (FLAC à plus de deux voies…) passe par le décodeur d'origine.
            format if modules::is_ours(format) => OurCodec::open(format, file, volume)
                .map(Source::Ours)
                .or_else(|| StockCodec::open(format, File::new(entry), volume).map(Source::Codec)),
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
            Source::Ours(source) => source.hertz(),
        }
    }

    fn duration_ms(&self) -> u32 {
        match self {
            Source::Wav(source) => source.duration_ms(),
            Source::Codec(source) => source.duration_ms(),
            Source::Ours(source) => source.duration_ms(),
        }
    }

    fn pump(&mut self, volume: &mut Volume, sink: &mut Sink) {
        match self {
            Source::Wav(source) => source.pump(volume, sink),
            Source::Codec(source) => source.pump(volume, sink),
            Source::Ours(source) => source.pump(volume, sink),
        }
    }

    fn finished(&self) -> bool {
        match self {
            Source::Wav(source) => source.finished(),
            Source::Codec(source) => source.finished(),
            Source::Ours(source) => source.finished(),
        }
    }

    /// Vrai si la source a du travail sans attendre personne.
    fn busy(&self, sink: &Sink) -> bool {
        match self {
            Source::Wav(source) => source.busy(sink),
            Source::Codec(source) => source.busy(sink),
            Source::Ours(source) => source.busy(sink),
        }
    }

    /// Vrai si la source ne doit pas attendre : voir `StockCodec::needs_core0`.
    fn urgent(&self, sink: &Sink) -> bool {
        match self {
            Source::Wav(source) => source.busy(sink),
            Source::Codec(source) => source.needs_core0(sink),
            Source::Ours(source) => source.needs_core0(sink),
        }
    }

    fn stop(&self) {
        match self {
            Source::Codec(source) => source.stop(),
            Source::Ours(source) => source.stop(),
            Source::Wav(_) => {}
        }
    }

    fn seek(&mut self, position_ms: u32) {
        match self {
            Source::Wav(source) => source.seek(position_ms),
            Source::Codec(source) => source.seek(position_ms),
            Source::Ours(source) => source.seek(position_ms),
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
    /// Le son a déjà circulé une fois : un nouveau départ est une reprise.
    has_flowed: bool,
    /// Relevés de la version `etapes`.
    report_at: u32,
    report_played: u32,
    report_dma: u32,
    report_mailbox: u32,
    busy_ms: u32,
    reports: u32,
    /// Dernier appel de `pump`, et le plus long écart entre deux appels depuis le relevé
    /// précédent : le temps où la boucle principale n'a ni rempli l'anneau ni lu les touches.
    last_pump_at: u32,
    longest_gap_ms: u32,
}

impl Stream {
    /// Ouvre un fichier et prépare la sortie. `None` si le format n'est pas pris en charge.
    pub fn open(volume: &mut Volume, entry: &Entry, settings: &Settings) -> Option<Stream> {
        // Sortie au repos avant d'ouvrir : l'ouverture d'un décodeur remet la RAM du cœur 1 à
        // zéro, et l'anneau peut y être.
        feeder::reset();
        trace::step("OUVERTURE DU FICHIER");
        let source = Source::open(entry, volume)?;
        let Some(rate) = rate(source.hertz()) else {
            trace::step("FREQUENCE REFUSEE");
            source.stop();
            return None;
        };
        trace::step("VIDAGE DE LA SORTIE");
        // Notre programme du cœur 1 écrit l'anneau de sa RAM, que le DMA lit directement.
        ring::use_core1(matches!(source, Source::Ours(_)));
        feeder::reset();
        trace::step("ALLUMAGE DES DAC (I2C0)");
        let fresh = output::power_up();
        trace::step("I2S ET PLL AUDIO");
        audio::start(rate);
        if fresh {
            trace::step("DAC: FIN DE MISE EN ROUTE");
            output::finish_power_up(rate);
        }
        trace::step("REGLAGES DES DAC (I2C0)");
        output::apply(settings);
        trace::step("FREQUENCE DES DAC");
        output::set_rate(rate);
        trace::step("SORTIE PRETE");
        let sink = Sink::default();
        let mut stream = Stream { source, sink, start_ms: 0, flowing: false, has_flowed: false, report_at: clock::now_ms(), report_played: 0, report_dma: 0, report_mailbox: 0, busy_ms: 0, reports: 0, last_pump_at: clock::now_ms(), longest_gap_ms: 0 };
        stream.set_equalizer(settings.get(Choice::Equalizer), &settings.custom_eq);
        Some(stream)
    }

    /// Version `etapes` : toutes les deux secondes environ, « J C A % E G » : trames jouées
    /// depuis le relevé précédent, coupures depuis le début, trames d'avance dans l'anneau,
    /// pour cent du temps passé à remplir, durée réelle de la fenêtre (ms) et plus long écart
    /// entre deux passages de la boucle principale depuis le début du morceau (ms) : il se lit
    /// encore au repos, après un défilement qui recouvrait la ligne ; « T L M » : durée moyenne d'un
    /// décodage (ms), demandes de fichier et leur durée moyenne (ms), puis « D » : décodages
    /// faits depuis le relevé précédent (J / D = trames rendues par décodage). Si tout va bien, J vaut
    /// la fréquence d'échantillonnage fois E / 1000.
    fn report(&mut self) {
        let now = clock::now_ms();
        let elapsed = now.wrapping_sub(self.report_at);
        if elapsed < REPORT_MS {
            return;
        }
        let played = feeder::played_frames();
        let busy = self.busy_ms * 100 / elapsed.max(1);
        let (dma, mailbox) = interrupts::counts();
        let [decodes, decode_ms, reads, read_ms] = crate::engine::codecs::stock::take_timings();
        self.reports += 1;
        let show = trace::status;
        show(
            "JCA%EG TLMD",
            &[
                played.wrapping_sub(self.report_played),
                health::underruns(),
                (self.sink.ring.len() / WAV_CHANNELS as usize) as u32,
                busy,
                elapsed,
                self.longest_gap_ms,
                decode_ms,
                reads,
                read_ms,
                decodes,
            ],
        );
        self.report_dma = dma;
        self.report_mailbox = mailbox;
        self.report_at = now;
        self.report_played = played;
        self.busy_ms = 0;
    }

    /// Fait avancer la lecture. Renvoie `false` quand le morceau est terminé.
    pub fn pump(&mut self, volume: &mut Volume, paused: bool) -> bool {
        let started = if trace::enabled() { Some(clock::now_ms()) } else { None };
        if let Some(now) = started {
            self.longest_gap_ms = self.longest_gap_ms.max(now.wrapping_sub(self.last_pump_at));
            self.last_pump_at = now;
        }
        self.source.pump(volume, &mut self.sink);
        if let Some(started) = started {
            self.busy_ms += clock::now_ms().wrapping_sub(started);
            self.report();
        }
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
        // Pendant un saut chez notre programme du cœur 1, l'anneau contient encore l'ancien son.
        let holding = matches!(&self.source, Source::Ours(source) if source.holding());
        if !holding && (finished || self.sink.ring.len() >= dma::MAX_BLOCK as usize) {
            // Seulement au vrai départ : en fin de morceau, `flowing` repasse à faux à chaque
            // tour tant que l'anneau se vide, et la ligne se répétait sans fin.
            if !self.flowing && !finished {
                trace::step("SON LANCE (DMA)");
                // Reprise vers un casque : l'I2S repart de zéro, comme à un changement de
                // morceau. Le vrai module ne reprend sa diffusion que s'il voit la sortie audio
                // redémarrer ; relancer seulement l'envoi des échantillons laissait le casque
                // muet jusqu'au morceau suivant. L'origine refait elle aussi le démarrage de la
                // sortie à la reprise.
                if self.has_flowed && output::to_bluetooth() {
                    if let Some(rate) = rate(self.source.hertz()) {
                        feeder::wait_idle();
                        audio::start(rate);
                    }
                }
                self.has_flowed = true;
                output::stream_flowing();
            }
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

    /// Vrai si `pump` doit passer tout de suite : une tâche plus longue rend alors la main.
    pub fn urgent(&self) -> bool {
        self.source.urgent(&self.sink)
    }

    /// Vrai si la réserve de son atteint un quart (~90 ms) : la pochette peut avancer d'un pas.
    /// À moitié, elle n'avançait jamais sur le vrai lecteur, où la réserve plafonne vers là.
    pub fn comfortable(&self) -> bool {
        self.sink.ring.len() * 4 >= self.sink.ring.capacity()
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
            Source::Ours(source) => source.bits(),
        }
    }

    pub fn format(&self) -> Format {
        match &self.source {
            Source::Wav(_) => Format::Wav,
            Source::Codec(source) => source.format(),
            Source::Ours(source) => source.format(),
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
            Source::Ours(source) => source.bitrate(),
        }
    }

    /// Change l'égaliseur du morceau en cours.
    pub fn set_equalizer(&mut self, preset: usize, bands: &[i8; EQ_BANDS]) {
        let equalizer = Equalizer::new(preset, self.source.hertz(), bands);
        // Notre programme du cœur 1 égalise lui-même : le cœur 0 n'a plus qu'à recopier.
        if let Source::Ours(codec) = &mut self.source {
            codec.set_equalizer(equalizer.as_ref());
            self.sink.set_equalizer(None);
            return;
        }
        self.sink.set_equalizer(equalizer);
    }
}
