//! Images utilisées par l'interface, et leur numéro dans le pack d'origine.
//! Numéros relevés en croisant les écrans avec les lectures disque du firmware.

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Image {
    HomeMusic,
    HomeLibrary,
    HomeFiles,
    HomeMusicSettings,
    HomeSystem,
    ListBackground,
    PlayerBackground,
    /// Fond de l'écran de lecture avec pochette.
    CoverBackground,
    /// Morceau de ce fond sans le disque.
    CoverBlank,
    /// Panneau droit sans les tags, pour les paroles.
    CoverPanelBlank,
    CoverBadgeBlank,
    VolumeBackground,
    /// Écran d'extinction.
    Goodbye,
    /// Icône de batterie, de 0 à 4.
    Battery(u8),
    BatteryCharging(u8),
    /// Bouton radio : coché ou non, et sur la ligne visée ou non.
    Radio { checked: bool, focused: bool },
    SubmenuIcon,
    IconCover,
    IconVolumeLimit,
    IconRepeat,
    IconEqualizer,
    IconFilter,
    IconGain,
    IconKeys,
    IconVolumeKeys,
    IconLyrics,
    IconBalance,
    IconBluetooth,
    IconScreen,
    IconPower,
    IconClock,
    IconTheme,
    IconLanguage,
    IconInfo,
    IconFormats,
    IconReset,
    /// Formatage de la mémoire interne, puis de la carte.
    /// Icône d'un menu de réglages sur une ligne non choisie : l'image qui suit, dans le
    /// pack d'origine, celle de la ligne choisie. Voir `Image::unselected`.
    IconUnselected(u32),
    /// Chiffre de 0 à 9 pour l'affichage du volume.
    Digit(u8),
    /// Chiffre de 0 à 9 du compteur de morceaux et des durées.
    SmallDigit(u8),
    SmallSlash,
    SmallColon,
    /// Image de l'animation des bobines, de 0 à `REEL_FRAMES - 1`.
    Reel(u8),
    Headphone,
    PlayIcon,
    PauseIcon,
    ProgressKnob,
    /// Nom du filtre du DAC, dans l'ordre des options.
    FilterName(u8),
    /// Badge de l'égaliseur, dans l'ordre des options.
    EqBadge(u8),
    RepeatAllIcon,
    RepeatOneIcon,
    SequentialIcon,
    ShuffleIcon,
    /// Légende des modes de touches, sous leurs options.
    KeyModeLegend,
    VolumeKeysLegend,
    /// Pastille de qualité : SQ, HR et DSD.
    BadgeSq,
    BadgeHr,
    BadgeDsd,
    /// Bobines de l'écran de volume, au repos ou animées.
    VolumeReel(u8),
    /// Chiffres de l'écran de volume.
    VolumeDigit(u8),
    VolumeLabel,
    /// Barre animée de la mise à jour de la médiathèque, de 0 à 3.
    UpdateBar(u8),
    ClockBackground,
    ClockDigit(u8),
    TimeBackground,
    TimeArrow,
    Dialog,
    BluetoothIcon,
    /// Boutons d'une confirmation, avec Confirmer ou Annuler sélectionné.
    DialogButtons(bool),
    CardIcon,
    /// Panneau de la balance, et ce qu'on y pose.
    BalancePanel,
    BalanceDigit(u8),
    BalanceLeft,
    BalanceRight,
    /// Curseur : rouge pendant le réglage.
    BalanceKnob(bool),
    BalanceFill,
    /// Écran de l'égaliseur personnalisé : fond à cinq glissières, colonne d'une glissière
    /// avec ou sans la flèche de la bande choisie, curseur rouge sur cette bande.
    EqBackground,
    EqColumn(bool),
    EqKnob(bool),
    /// Graduations allumées de l'écran de volume.
    VolumeTickTall,
    VolumeTickShort,
    /// Icônes des rubriques de la médiathèque.
    LibraryNowPlaying,
    LibraryAll,
    LibraryArtists,
    LibraryAlbums,
    LibraryGenres,
    LibraryFolders,
    LibraryPlaylists,
    LibraryUpdate,
    /// Barres de sélection des deux panneaux.
    SelectionLeft,
    SelectionRight,
    /// Icône du support, dans le panneau gauche.
    DriveIcon,
    /// Icônes de liste, selon que la ligne est sélectionnée.
    ListFolder(bool),
    ListAudio(bool),
    ListPlaylist(bool),
}

/// Images communes à tous les thèmes : ensuite, chaque thème a sa série complète.
pub const FIRST_THEMED: u32 = 68;
pub const IMAGES_PER_THEME: u32 = 313;
/// Thème dont les numéros figurent dans `stock_id`.
pub const REFERENCE_THEME: u32 = 1;

/// Nombre d'images de l'animation des bobines.
pub const REEL_FRAMES: u8 = 12;

impl Image {
    /// Version pour une ligne non choisie d'une icône de menu de réglages : l'origine range
    /// chaque icône par paire, la ligne choisie d'abord.
    pub fn unselected(self) -> Image {
        Image::IconUnselected(self.stock_id() + 1)
    }

    /// Numéro de l'image dans le pack d'origine.
    pub fn stock_id(self) -> u32 {
        match self {
            Image::HomeMusic => 382,
            Image::HomeLibrary => 383,
            Image::HomeFiles => 384,
            Image::HomeSystem => 385,
            Image::HomeMusicSettings => 386,
            Image::ListBackground => 435,
            Image::PlayerBackground => 392,
            Image::CoverBackground => 641,
            Image::CoverBlank => 664,
            Image::CoverPanelBlank => 642,
            Image::CoverBadgeBlank => 643,
            Image::VolumeBackground => 526,
            Image::Goodbye => 42,
            Image::Battery(level) => 408 + level as u32,
            Image::BatteryCharging(level) => 636 + level as u32,
            Image::Radio { checked, focused } => (if checked { 436 } else { 443 }) + if focused { 0 } else { 2 },
            Image::SubmenuIcon => 560,
            Image::IconCover => 570,
            Image::IconVolumeLimit => 563,
            Image::IconRepeat => 565,
            Image::IconEqualizer => 567,
            Image::IconFilter => 572,
            Image::IconGain => 634,
            Image::IconKeys => 588,
            Image::IconVolumeKeys => 581,
            Image::IconLyrics => 583,
            Image::IconBalance => 585,
            Image::IconBluetooth => 540,
            Image::IconScreen => 544,
            Image::IconPower => 548,
            Image::IconClock => 546,
            Image::IconTheme => 570,
            Image::IconLanguage => 542,
            Image::IconInfo => 556,
            Image::IconFormats => 558,
            Image::IconReset => 550,
            Image::IconUnselected(id) => id,
            Image::Digit(n) => 604 + n as u32,
            Image::SmallDigit(n) => 492 + n as u32,
            Image::SmallSlash => 502,
            Image::SmallColon => 503,
            Image::Reel(n) => 514 + n as u32,
            Image::Headphone => 539,
            Image::PlayIcon => 396,
            Image::PauseIcon => 395,
            Image::ProgressKnob => 562,
            Image::FilterName(n) => 574 + n as u32,
            Image::EqBadge(n) => 504 + n as u32,
            Image::RepeatAllIcon => 399,
            Image::RepeatOneIcon => 397,
            Image::SequentialIcon => 398,
            Image::ShuffleIcon => 404,
            Image::KeyModeLegend => 587,
            Image::VolumeKeysLegend => 535,
            Image::BadgeSq => 630,
            Image::BadgeHr => 631,
            Image::BadgeDsd => 632,
            Image::VolumeReel(n) => 527 + n as u32,
            Image::VolumeDigit(n) => 670 + n as u32,
            Image::VolumeLabel => 534,
            Image::UpdateBar(n) => 457 + n as u32,
            Image::ClockBackground => 45,
            Image::ClockDigit(n) => 52 + n as u32,
            Image::TimeBackground => 590,
            Image::TimeArrow => 65,
            Image::Dialog => 387,
            Image::BluetoothIcon => 622,
            Image::DialogButtons(confirm) => 389 + confirm as u32,
            Image::CardIcon => 537,
            Image::BalancePanel => 660,
            Image::BalanceDigit(n) => 648 + n as u32,
            Image::BalanceLeft => 658,
            Image::BalanceRight => 659,
            Image::BalanceKnob(editing) => 661 + editing as u32,
            Image::BalanceFill => 663,
            Image::EqBackground => 669,
            Image::EqColumn(arrow) => if arrow { 665 } else { 667 },
            Image::EqKnob(selected) => if selected { 666 } else { 668 },
            Image::VolumeTickTall => 532,
            Image::VolumeTickShort => 533,
            Image::LibraryNowPlaying => 481,
            Image::LibraryAll => 483,
            Image::LibraryArtists => 484,
            Image::LibraryAlbums => 485,
            Image::LibraryGenres => 486,
            Image::LibraryFolders => 487,
            Image::LibraryPlaylists => 488,
            Image::LibraryUpdate => 480,
            Image::SelectionLeft => 446,
            Image::SelectionRight => 451,
            Image::DriveIcon => 618,
            Image::ListFolder(true) => 417,
            Image::ListAudio(true) => 418,
            Image::ListPlaylist(true) => 421,
            Image::ListFolder(false) => 423,
            Image::ListAudio(false) => 424,
            Image::ListPlaylist(false) => 427,
        }
    }
}
