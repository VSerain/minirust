//! Textes de l'interface, en français et en anglais, écrits ici.
//!
//! Un texte est désigné par son numéro (`Text(n)`) : ceux de 0 à 373 reprennent la place
//! qu'avait le même texte dans le fichier du firmware d'origine, que les écrans utilisaient ;
//! ceux à partir de 1000 sont propres à ce firmware. Les mots sont les nôtres.

pub const MAX_CHARS: usize = 96;
pub const LANGUAGES: u8 = 2;
pub const LANGUAGE_FRENCH: u8 = 0;
pub const LANGUAGE_ENGLISH: u8 = 1;
/// Nom de chaque langue, dans cette langue.
const LANGUAGE_NAMES: [&str; LANGUAGES as usize] = ["Français", "English"];

/// Langue d'après l'octet des réglages. Avant, il comptait les 21 langues de l'origine
/// (anglais 2, français 5) : un réglage de cette époque reste en anglais ou passe en français.
pub fn language_from_saved(value: u8) -> u8 {
    match value {
        LANGUAGE_ENGLISH | 2 => LANGUAGE_ENGLISH,
        _ => LANGUAGE_FRENCH,
    }
}

/// Nom d'une langue, pour la liste du choix de la langue.
pub fn language_name(index: usize) -> Label {
    Label::from_str(LANGUAGE_NAMES.get(index).copied().unwrap_or(""))
}

/// Numéro d'un texte de l'interface.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Text(pub u16);

impl Text {
    /// « Mode debug » (version `etapes`) : écrit par `Context::text`.
    #[cfg(feature = "etapes")]
    pub const DEBUG_MODE: Text = Text(u16::MAX);
    pub const MUSIC_PLAYBACK: Text = Text(0);
    pub const BROWSE_FILES: Text = Text(3);
    pub const NO_CARD: Text = Text(85);
    pub const UNSUPPORTED: Text = Text(68);
    pub const DRIVE_FLASH: Text = Text(80);
    pub const DRIVE_CARD: Text = Text(82);
    pub const LIBRARY: Text = Text(88);
    pub const NOW_PLAYING: Text = Text(89);
    pub const ALL_TRACKS: Text = Text(90);
    pub const ARTISTS: Text = Text(91);
    pub const ALBUMS: Text = Text(92);
    pub const GENRES: Text = Text(93);
    pub const PLAYLISTS: Text = Text(94);
    pub const FOLDERS: Text = Text(95);
    pub const UPDATE_LIBRARY: Text = Text(98);
    pub const MUSIC_SETTINGS: Text = Text(232);
    pub const SYSTEM_SETTINGS: Text = Text(296);
    pub const PLAY_ALL: Text = Text(1000);
}

/// Texte chargé en mémoire.
#[derive(Clone, Copy)]
pub struct Label {
    chars: [u16; MAX_CHARS],
    length: usize,
}

impl Label {
    pub const EMPTY: Label = Label { chars: [0; MAX_CHARS], length: 0 };

    /// Ajoute un caractère, s'il reste de la place.
    pub fn push(&mut self, code: u16) {
        if self.length < MAX_CHARS {
            self.chars[self.length] = code;
            self.length += 1;
        }
    }

    pub fn as_slice(&self) -> &[u16] {
        &self.chars[..self.length]
    }

    pub fn is_empty(&self) -> bool {
        self.length == 0
    }

    /// Fabrique un texte depuis de l'ASCII.
    pub fn ascii(text: &[u8]) -> Label {
        let mut label = Label::EMPTY;
        for (slot, byte) in label.chars.iter_mut().zip(text) {
            *slot = *byte as u16;
            label.length += 1;
        }
        label
    }

    /// Fabrique un texte depuis une chaîne. Les caractères au-delà de U+FFFF, que les polices
    /// n'ont pas, deviennent « ? ».
    pub fn from_str(text: &str) -> Label {
        let mut label = Label::EMPTY;
        for c in text.chars() {
            label.push(u16::try_from(c as u32).unwrap_or(b'?' as u16));
        }
        label
    }
}

/// Un texte en français, puis en anglais. Vide pour un numéro inconnu.
fn strings(text: Text) -> (&'static str, &'static str) {
    match text.0 {
        0 => ("Lecture musicale", "Music"),
        3 => ("Parcourir les fichiers", "Browse files"),
        24 => ("Inconnu", "Unknown"),
        57 => ("Oui", "Yes"),
        58 => ("Non", "No"),
        61 => ("Batterie faible", "Battery low"),
        64 => ("Rétablir les réglages par défaut ?", "Restore default settings?"),
        68 => ("Format non pris en charge", "Unsupported format"),
        70 => ("Aucun fichier audio", "No audio files"),
        80 => ("C:MÉMOIRE", "C:MEMORY"),
        82 => ("D:CARTE SD", "D:SD CARD"),
        85 => ("Aucune carte SD", "No SD card"),
        88 => ("Médiathèque", "Library"),
        89 => ("En cours de lecture", "Now playing"),
        90 => ("Toutes les pistes", "All tracks"),
        91 => ("Artistes", "Artists"),
        92 => ("Albums", "Albums"),
        93 => ("Genres", "Genres"),
        94 => ("Listes M3U", "M3U playlists"),
        95 => ("Fichiers", "Files"),
        98 => ("Actualiser la médiathèque", "Refresh library"),
        108 => ("Actualisation de la médiathèque…", "Refreshing the library…"),
        109 => ("Actualiser la médiathèque ?", "Refresh the library?"),
        121 => ("Déconnecter l'appareil ?", "Disconnect this device?"),
        123 => ("Recherche…", "Searching…"),
        124 => ("Connexion…", "Connecting…"),
        126 => ("Connecté", "Connected"),
        128 => ("Activez d'abord le Bluetooth", "Turn Bluetooth on first"),
        130 => ("Aucun appareil appairé", "No paired device"),
        // Jours de la semaine, du dimanche au samedi (horloge).
        132 => ("Dimanche", "Sunday"),
        133 => ("Lundi", "Monday"),
        134 => ("Mardi", "Tuesday"),
        135 => ("Mercredi", "Wednesday"),
        136 => ("Jeudi", "Thursday"),
        137 => ("Vendredi", "Friday"),
        138 => ("Samedi", "Saturday"),
        // USB.
        219 => ("USB connecté", "USB connected"),
        220 => ("Ne pas débrancher", "Do not unplug"),
        221 => ("Mode USB", "USB mode"),
        222 => ("Transfert de fichiers", "File transfer"),
        223 => ("DAC USB", "USB DAC"),
        230 => ("Volume du lecteur", "Player volume"),
        // Réglages musique.
        232 => ("Réglages musique", "Music settings"),
        233 => ("Pochettes", "Album art"),
        234 | 245 | 272 => ("Activé", "On"),
        235 | 244 | 247 | 273 | 320 | 327 | 335 => ("Désactivé", "Off"),
        236 => ("Limite de volume", "Volume limit"),
        237 => ("Mode de lecture", "Play mode"),
        238 => ("Répétition", "Repeat"),
        239 => ("Tout répéter", "Repeat all"),
        240 => ("Répéter le morceau", "Repeat track"),
        241 => ("Dans l'ordre", "In order"),
        242 => ("Aléatoire", "Shuffle"),
        243 => ("Enchaîner le dossier suivant", "Continue to next folder"),
        246 => ("Égaliseur", "Equalizer"),
        248 => ("Rétro", "Retro"),
        249 => ("Basses", "Bass"),
        250 => ("Métal", "Metal"),
        251 => ("Pop", "Pop"),
        252 => ("Jazz", "Jazz"),
        253 => ("Original", "Original"),
        254 => ("Personnalisé", "Custom"),
        255 => ("Filtre numérique", "Digital filter"),
        256 => ("Rapide, phase minimale", "Fast, minimum phase"),
        257 => ("Rapide, phase linéaire", "Fast, linear phase"),
        258 => ("Lent, phase minimale", "Slow, minimum phase"),
        259 => ("Lent, phase linéaire", "Slow, linear phase"),
        260 => ("Sans suréchantillonnage", "No oversampling"),
        261 => ("Gain", "Gain"),
        262 => ("Faible", "Low"),
        263 => ("Élevé", "High"),
        264 => ("Rôle des touches", "Button layout"),
        265 | 269 => ("Mode A", "Mode A"),
        266 | 270 => ("Mode B", "Mode B"),
        267 => ("Mode C", "Mode C"),
        268 => ("Sens des touches de volume", "Volume button direction"),
        271 => ("Paroles", "Lyrics"),
        274 => ("Balance", "Balance"),
        // Réglages système.
        296 => ("Réglages système", "System settings"),
        297 => ("Bluetooth", "Bluetooth"),
        298 => ("Bluetooth", "Bluetooth"),
        299 => ("Activé", "On"),
        300 => ("Désactivé", "Off"),
        301 => ("Rechercher des appareils", "Search for devices"),
        302 => ("Appareils appairés", "Paired devices"),
        303 => ("Écran", "Screen"),
        304 => ("Extinction de l'écran", "Screen timeout"),
        305 | 336 => ("15 s", "15 s"),
        306 | 337 => ("30 s", "30 s"),
        307 | 338 => ("1 min", "1 min"),
        308 | 339 => ("3 min", "3 min"),
        309 | 340 => ("5 min", "5 min"),
        310 | 341 => ("30 min", "30 min"),
        311 | 342 => ("Jamais", "Never"),
        312 => ("Luminosité", "Brightness"),
        313 => ("1", "1"),
        314 => ("2", "2"),
        315 => ("3", "3"),
        316 => ("4", "4"),
        317 => ("5", "5"),
        318 => ("Arrêt", "Power"),
        319 => ("Minuterie d'arrêt", "Sleep timer"),
        321 | 330 => ("10 min", "10 min"),
        322 => ("15 min", "15 min"),
        323 => ("30 min", "30 min"),
        324 => ("1 h", "1 h"),
        325 => ("2 h", "2 h"),
        326 => ("Arrêt si inactif", "Power off when idle"),
        328 => ("1 min", "1 min"),
        329 => ("5 min", "5 min"),
        331 => ("Date et heure", "Date and time"),
        332 => ("Horloge", "Clock"),
        333 => ("Régler l'heure", "Set the time"),
        334 => ("Économiseur d'écran", "Screen saver"),
        343 => ("Thème", "Theme"),
        344 => ("Blanc", "White"),
        345 => ("Noir", "Black"),
        346 => ("Rose", "Pink"),
        347 => ("Bleu", "Blue"),
        348 => ("Or", "Gold"),
        349 => ("Langue", "Language"),
        371 => ("À propos", "About"),
        372 => ("Formats audio", "Audio formats"),
        373 => ("Réglages par défaut", "Reset settings"),
        // Propres à ce firmware.
        1000 => ("Tout lire", "Play all"),
        _ => ("", ""),
    }
}

/// Langue du dernier texte chargé : celle de l'interface, pour les dessins qui portent
/// des mots.
static LAST_LANGUAGE: core::sync::atomic::AtomicU8 = core::sync::atomic::AtomicU8::new(LANGUAGE_FRENCH);

pub fn last_language() -> u8 {
    LAST_LANGUAGE.load(core::sync::atomic::Ordering::Relaxed)
}

/// Un texte dans une langue.
pub fn load(text: Text, language: u8) -> Label {
    LAST_LANGUAGE.store(language, core::sync::atomic::Ordering::Relaxed);
    let (french, english) = strings(text);
    Label::from_str(if language == LANGUAGE_ENGLISH { english } else { french })
}
