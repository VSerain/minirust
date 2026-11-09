//! Table du menu « Paramètres musicaux », dans l'ordre du firmware d'origine.
use super::menu::{Entry, Item};
use crate::engine::storage::settings::Choice;
use crate::resources::{Image, Text};

const ON_OFF: &[Text] = &[Text(234), Text(235)];

const PLAYBACK: &[Item] = &[
    Item {
        label: Text(238),
        icon: Image::IconRepeat,
        entry: Entry::Choice(Choice::Repeat, &[Text(239), Text(240), Text(241), Text(242)]),
    },
    Item { label: Text(243), icon: Image::IconRepeat, entry: Entry::Choice(Choice::NextFolder, &[Text(244), Text(245)]) },
];

pub const ITEMS: &[Item] = &[
    Item { label: Text(233), icon: Image::IconCover, entry: Entry::Choice(Choice::CoverArt, ON_OFF) },
    Item { label: Text(236), icon: Image::IconVolumeLimit, entry: Entry::VolumeLimit },
    Item { label: Text(237), icon: Image::IconRepeat, entry: Entry::Submenu(PLAYBACK) },
    Item {
        label: Text(246),
        icon: Image::IconEqualizer,
        entry: Entry::Choice(
            Choice::Equalizer,
            &[Text(247), Text(248), Text(249), Text(250), Text(251), Text(252), Text(253), Text(254)],
        ),
    },
    Item {
        label: Text(255),
        icon: Image::IconFilter,
        entry: Entry::Choice(Choice::Filter, &[Text(256), Text(257), Text(258), Text(259), Text(260)]),
    },
    Item { label: Text(261), icon: Image::IconGain, entry: Entry::Choice(Choice::Gain, &[Text(262), Text(263)]) },
    Item { label: Text(264), icon: Image::IconKeys, entry: Entry::Choice(Choice::KeyMode, &[Text(265), Text(266), Text(267)]) },
    Item { label: Text(268), icon: Image::IconVolumeKeys, entry: Entry::Choice(Choice::VolumeKeys, &[Text(269), Text(270)]) },
    Item { label: Text(271), icon: Image::IconLyrics, entry: Entry::Choice(Choice::Lyrics, &[Text(272), Text(273)]) },
    Item { label: Text(274), icon: Image::IconBalance, entry: Entry::Balance },
];
