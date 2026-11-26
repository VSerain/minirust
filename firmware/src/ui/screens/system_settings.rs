//! Table du menu « Configuration du système », dans l'ordre du firmware d'origine.
use super::menu::{Entry, Item};
use crate::engine::storage::settings::Choice;
use crate::resources::{Image, Text};

const SCREEN: &[Item] = &[
    Item {
        label: Text(304),
        icon: Image::IconScreen,
        entry: Entry::Choice(Choice::ScreenOff, &[Text(305), Text(306), Text(307), Text(308), Text(309), Text(310), Text(311)]),
    },
    Item {
        label: Text(312),
        icon: Image::IconScreen,
        entry: Entry::Choice(Choice::Brightness, &[Text(313), Text(314), Text(315), Text(316), Text(317)]),
    },
];

const POWER: &[Item] = &[
    Item {
        label: Text(319),
        icon: Image::IconPower,
        entry: Entry::Choice(Choice::AutoOff, &[Text(320), Text(321), Text(322), Text(323), Text(324), Text(325)]),
    },
    Item {
        label: Text(326),
        icon: Image::IconPower,
        entry: Entry::Choice(Choice::PowerSave, &[Text(327), Text(328), Text(329), Text(330)]),
    },
];

const BLUETOOTH: &[Item] = &[
    Item { label: Text(298), icon: Image::IconBluetooth, entry: Entry::Choice(Choice::Bluetooth, &[Text(299), Text(300)]) },
    Item { label: Text(301), icon: Image::IconBluetooth, entry: Entry::BluetoothSearch },
    Item { label: Text(302), icon: Image::IconBluetooth, entry: Entry::BluetoothPaired },
];

const DATE_TIME: &[Item] = &[
    Item { label: Text(332), icon: Image::IconClock, entry: Entry::Clock },
    Item { label: Text(333), icon: Image::IconClock, entry: Entry::SetTime },
    Item {
        label: Text(334),
        icon: Image::IconClock,
        entry: Entry::Choice(
            Choice::ScreenSaver,
            &[Text(335), Text(336), Text(337), Text(338), Text(339), Text(340), Text(341), Text(342)],
        ),
    },
];

/// Les entrées, dans l'ordre de l'origine, puis `extra`.
macro_rules! items {
    ($($extra:expr),*) => {
        &[
    Item { label: Text(297), icon: Image::IconBluetooth, entry: Entry::Submenu(BLUETOOTH) },
    Item { label: Text(303), icon: Image::IconScreen, entry: Entry::Submenu(SCREEN) },
    Item { label: Text(318), icon: Image::IconPower, entry: Entry::Submenu(POWER) },
    Item { label: Text(331), icon: Image::IconClock, entry: Entry::Submenu(DATE_TIME) },
    Item {
        label: Text(343),
        icon: Image::IconTheme,
        entry: Entry::Choice(Choice::Theme, &[Text(344), Text(345), Text(346), Text(347), Text(348)]),
    },
    Item { label: Text(349), icon: Image::IconLanguage, entry: Entry::Language },
    Item { label: Text(371), icon: Image::IconInfo, entry: Entry::Info },
    Item { label: Text(372), icon: Image::IconFormats, entry: Entry::Formats },
    Item { label: Text(373), icon: Image::IconReset, entry: Entry::Reset },
    $($extra),*
        ]
    };
}

#[cfg(not(feature = "etapes"))]
pub const ITEMS: &[Item] = items!();
/// Version `etapes` : le mode debug en dernier.
#[cfg(feature = "etapes")]
pub const ITEMS: &[Item] = items!(Item { label: Text::DEBUG_MODE, icon: Image::IconInfo, entry: Entry::Debug });
