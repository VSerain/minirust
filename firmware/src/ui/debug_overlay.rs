//! Mode debug (version `etapes`) : une ligne en haut de l'écran, « C0 12% C1 18% P27K/40K »,
//! refaite toutes les deux secondes. Il s'allume dans Réglages système et s'éteint au
//! redémarrage : rien n'est enregistré.
//!
//! - **C0** : part du temps où le cœur 0 ne dort pas, d'après le relevé `TACHES`
//!   (`engine::exec`).
//! - **C1** : part des cycles du cœur 1 passés à décoder, d'après ses compteurs
//!   (`core1_api`). « -- » quand notre programme n'y tourne pas (décodeur d'origine).
//! - **P** : plus grande profondeur atteinte par la pile du cœur 0 depuis le démarrage.
use crate::engine::codecs::core1_api as api;
use crate::resources::texts::Label;
use crate::ui::components::text;
use core::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use minirust_sdk::display::{self, rgb};

/// Entre le volume et les icônes de droite de la barre d'état.
const X: u16 = 58;
const WIDTH: u16 = 186;
const HEIGHT: u16 = 20;
const TEXT_Y: u16 = 2;
const BACKGROUND: u16 = rgb(0, 0, 0);
const FOREGROUND: u16 = rgb(255, 255, 0);
const PERMILLE: u32 = 1000;
const STACK_KB: u32 = 40;
/// Pas de mesure du cœur 1 : marque d'une valeur absente.
const NONE: u32 = u32::MAX;

static ON: AtomicBool = AtomicBool::new(false);
static ERASE: AtomicBool = AtomicBool::new(false);
/// Dernier relevé : charges en pour mille, pile en octets ; et le numéro du relevé
/// `TACHES` dessiné, pour ne redessiner qu'au changement.
static CORE0: AtomicU32 = AtomicU32::new(0);
static CORE1: AtomicU32 = AtomicU32::new(NONE);
static STACK: AtomicU32 = AtomicU32::new(0);
static DRAWN: AtomicU32 = AtomicU32::new(u32::MAX);
/// Compteurs du cœur 1 au relevé précédent : cycles, cycles de travail.
static LAST_NOW: AtomicU32 = AtomicU32::new(0);
static LAST_WORK: AtomicU32 = AtomicU32::new(0);

pub fn is_on() -> bool {
    ON.load(Relaxed)
}

pub fn toggle() {
    ON.store(!is_on(), Relaxed);
    DRAWN.store(u32::MAX, Relaxed);
    ERASE.store(!is_on(), Relaxed);
}

/// Vrai une fois après l'extinction : la barre d'état est à redessiner sous la ligne.
pub fn take_erase() -> bool {
    ERASE.swap(false, Relaxed)
}

/// Reprend un nouveau relevé `TACHES` : fenêtre et sommeil du cœur 0, en ms.
fn update(window_ms: u32, slept_ms: u32) {
    let busy = window_ms.saturating_sub(slept_ms);
    CORE0.store(if window_ms == 0 { 0 } else { busy * PERMILLE / window_ms }, Relaxed);
    let core1 = if api::get(api::W_MAGIC) == api::MAGIC && api::get(api::W_VERSION) == api::VERSION {
        let (now, work) = (api::get(api::W_NOW_CYCLES), api::get(api::W_WORK_CYCLES));
        let total = now.wrapping_sub(LAST_NOW.swap(now, Relaxed));
        let done = work.wrapping_sub(LAST_WORK.swap(work, Relaxed));
        if total == 0 { 0 } else { (done as u64 * PERMILLE as u64 / total as u64).min(PERMILLE as u64) as u32 }
    } else {
        NONE
    };
    CORE1.store(core1, Relaxed);
    STACK.store(crate::ui::console::stack_used(), Relaxed);
}

fn push(label: &mut Label, text: &[u8]) {
    for &b in text {
        label.push(b as u16);
    }
}

fn push_number(label: &mut Label, value: u32) {
    let mut digits = [0u16; 10];
    for c in text::number(value, &mut digits) {
        label.push(*c);
    }
}

/// Redessine la ligne si le relevé a changé, ou si l'écran vient d'être redessiné
/// (`covered`) : elle passe par-dessus la barre d'état.
pub fn draw(covered: bool) {
    if !is_on() {
        return;
    }
    let (updates, slept_ms, window_ms) = crate::engine::exec::last_report();
    let fresh = DRAWN.load(Relaxed) != updates;
    if !covered && !fresh {
        return;
    }
    if fresh {
        update(window_ms, slept_ms);
    }
    DRAWN.store(updates, Relaxed);
    let mut label = Label::EMPTY;
    push(&mut label, b"C0 ");
    push_number(&mut label, CORE0.load(Relaxed) / 10);
    push(&mut label, b"% C1 ");
    match CORE1.load(Relaxed) {
        NONE => push(&mut label, b"--"),
        permille => {
            push_number(&mut label, permille / 10);
            push(&mut label, b".");
            push_number(&mut label, permille % 10);
            push(&mut label, b"%");
        }
    }
    push(&mut label, b" P");
    push_number(&mut label, (STACK.load(Relaxed) + 1023) / 1024);
    push(&mut label, b"K/");
    push_number(&mut label, STACK_KB);
    push(&mut label, b"K");
    display::fill(X, 0, WIDTH, HEIGHT, BACKGROUND);
    text::draw(X + 2, TEXT_Y, label.as_slice(), FOREGROUND, X + WIDTH);
}
