//! Images utilisées par l'interface. Chacune est dessinée par `drawings.rs`, à la taille
//! de l'image du firmware d'origine qu'elle remplace.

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
    IconLanguage,
    IconInfo,
    IconFormats,
    IconReset,
    /// Icône d'un menu de réglages sur une ligne non choisie, par sa place dans la liste
    /// des icônes de `drawings.rs`. Voir `Image::unselected`.
    IconUnselected(u8),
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

/// Nombre d'images de l'animation des bobines.
pub const REEL_FRAMES: u8 = 12;

impl Image {
    /// Version pour une ligne non choisie d'une icône de menu de réglages.
    pub fn unselected(self) -> Image {
        Image::IconUnselected(super::drawings::setting_icon_index(self))
    }
}
