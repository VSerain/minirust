//! Écran 320×170, contrôleur ST7789, relié par le bus VOP.
//!
//! Point clé : l'écran garde sa propre image en mémoire. Il n'y a pas de
//! framebuffer à rafraîchir : on ouvre une fenêtre (`window`), on envoie ses
//! pixels un par un, et le reste de l'écran ne bouge pas.
//!
//! Le bus a deux modes : octets pour les commandes, pixels 16 bits pour l'image.
//! Couleurs en RGB565 : 5 bits rouge, 6 vert, 5 bleu (voir `rgb`).
use crate::gpio::Pin;
use crate::{clock, reg};
use core::sync::atomic::{AtomicBool, AtomicU8, Ordering};

const BASE: u32 = 0x6007_0000;
const CON: u32 = BASE;
/// Durées des phases d'une écriture sur le bus de l'écran, comptées en cycles d'horloge :
/// à changer avec l'horloge du cœur (`board::CoreClock`).
pub(crate) const TIMING: u32 = BASE + 0x08;
const COMMAND: u32 = BASE + 0x28;
const DATA: u32 = BASE + 0x2C;
const CON_BYTES: u32 = 0x800;
const CON_PIXELS: u32 = 0x002;
/// La zone visible commence à cette ligne de la mémoire de l'écran.
const FIRST_ROW: u16 = 35;
/// Registre de contrôle auxiliaire du Cortex-M3, et son bit DISDEFWBUF.
const ACTLR: u32 = 0xE000_E008;
const DISABLE_WRITE_BUFFER: u32 = 1 << 1;

pub const WIDTH: u16 = 320;
pub const HEIGHT: u16 = 170;

const COLUMN_ADDRESS: u8 = 0x2A;
const ROW_ADDRESS: u8 = 0x2B;
const MEMORY_WRITE: u8 = 0x2C;
const DISPLAY_OFF: u8 = 0x28;
const DISPLAY_ON: u8 = 0x29;

/// Séquence d'initialisation : commande puis paramètres, comme le firmware d'origine.
const INIT: &[(u8, &[u8])] = &[
    (0x36, &[0x60]),
    (0x3A, &[0x05]),
    (0xA4, &[0x44, 0x44]),
    (0xB2, &[0x0C, 0x0C, 0x00, 0x33, 0x33]),
    (0xB7, &[0x35]),
    (0xBB, &[0x1A]),
    (0xC0, &[0x2C]),
    (0xC2, &[0x01]),
    (0xC3, &[0x0B]),
    (0xC4, &[0x20]),
    (0xC6, &[0x0F]),
    (0xD0, &[0xA4, 0xA1]),
    (0xD6, &[0xA1]),
    (0xE0, &[0xF0, 0x06, 0x0B, 0x07, 0x07, 0x24, 0x2E, 0x32, 0x46, 0x37, 0x13, 0x13, 0x2D, 0x33]),
    (0xE1, &[0xF0, 0x02, 0x06, 0x09, 0x08, 0x05, 0x29, 0x44, 0x42, 0x38, 0x14, 0x14, 0x2A, 0x30]),
    (0x21, &[]),
];

/// Vrai si des pixels ont pu partir depuis la dernière commande.
static PIXELS_SENT: AtomicBool = AtomicBool::new(false);
/// Temps laissé au VOP pour finir d'envoyer ses pixels avant de repasser en commandes.
const DRAIN_US: u32 = 4;

fn command(c: u8, params: &[u8]) {
    // Le VOP garde des pixels en attente sans faire patienter le cœur. Juste après une image
    // envoyée d'une traite, une commande partait trop tôt et se perdait : sur le vrai
    // lecteur, la pochette (125 px de large) était dessinée dans la fenêtre de l'image
    // d'avant (136 px), en biais. L'origine, plus lente (un appel de fonction par pixel), ne
    // le voit pas ; l'émulateur non plus.
    if PIXELS_SENT.swap(false, Ordering::Relaxed) {
        clock::delay_us(DRAIN_US);
    }
    reg::write(CON, CON_BYTES);
    reg::write(COMMAND, c as u32);
    for p in params {
        reg::write(DATA, *p as u32);
    }
}

/// Réveille l'écran et le configure.
/// Broches du bus de l'écran, réglées comme l'origine juste avant sa première image
/// (0,978 s), après sa lecture de l'identifiant de la dalle, que nous sautons.
/// GPIO0.15 à 0.25 passent en fonction 1 (le bus) : par défaut ce sont de simples GPIO, et
/// l'émulateur, qui ignore ce multiplexage, affichait quand même.
const PANEL_PINS: &[(u32, u32)] = &[
    (0x5001_0044, 0x000C_0000),
    (0x5001_0054, 0x0002_0000),
    (0x5001_0004, 0x0300_0000), // GPIO0.12 en GPIO
    (0x5001_0014, 0x0010_0000),
    (0x5001_0008, 0xFFFF_5555), // GPIO0.16 à 0.23 : données
    (0x5001_000C, 0x000F_0005), // GPIO0.24 et 0.25
    (0x5001_0004, 0xC000_4000), // GPIO0.15
    (0x5001_0044, 0xC000_0000),
];
/// Sorties posées par l'origine au même moment : GPIO0.24 et 0.25 hautes, GPIO0.15 et
/// GPIO2.9 basses. Rôles inconnus ; les trois premières passent ensuite au bus.
const PANEL_OUTPUTS: [(Pin, bool); 4] = [(Pin::new(0, 24), true), (Pin::new(0, 25), true), (Pin::new(0, 15), false), (Pin::new(2, 9), false)];

pub fn init() {
    // Sur le vrai lecteur, avec le tampon d'écriture du cœur, des pixels se perdaient : le
    // texte dessiné avant le test de RAM du diagnostic (qui coupe ce tampon) n'en gardait que
    // des bribes, celui dessiné après était parfait. Sans tampon, chaque écriture attend que
    // le bus de l'écran l'accepte. Coût : les écritures en mémoire attendent aussi, ce qui
    // ralentit un peu le cœur 0. L'émulateur ne perd rien et ne le montre pas.
    reg::modify(ACTLR, |value| value | DISABLE_WRITE_BUFFER);
    for (pin, high) in PANEL_OUTPUTS {
        pin.output(high);
    }
    for (address, value) in PANEL_PINS {
        reg::write(*address, *value);
    }
    reg::write(TIMING, crate::board::CLOCK_96_MHZ.screen_timing);
    command(0x11, &[]);
    clock::delay_ms(120);
    for (c, params) in INIT {
        command(*c, params);
    }
    command(0x29, &[]);
}

/// Éteint ou rallume la dalle. Son image reste en mémoire.
pub fn set_on(on: bool) {
    command(if on { DISPLAY_ON } else { DISPLAY_OFF }, &[]);
}

/// Rectangle de l'écran, en pixels.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Rect {
    pub x: u16,
    pub y: u16,
    pub width: u16,
    pub height: u16,
}

impl Rect {
    pub const SCREEN: Rect = Rect { x: 0, y: 0, width: WIDTH, height: HEIGHT };

    pub const fn new(x: u16, y: u16, width: u16, height: u16) -> Rect {
        Rect { x, y, width, height }
    }

    pub fn is_empty(&self) -> bool {
        self.width == 0 || self.height == 0
    }

    pub fn right(&self) -> u16 {
        self.x + self.width
    }

    pub fn bottom(&self) -> u16 {
        self.y + self.height
    }

    /// La partie commune, vide si les deux ne se touchent pas.
    pub fn intersect(&self, other: Rect) -> Rect {
        let (x0, y0) = (self.x.max(other.x), self.y.max(other.y));
        let (x1, y1) = (self.right().min(other.right()), self.bottom().min(other.bottom()));
        if x1 <= x0 || y1 <= y0 {
            return Rect::default();
        }
        Rect::new(x0, y0, x1 - x0, y1 - y0)
    }

    pub fn touches(&self, other: Rect) -> bool {
        !self.intersect(other).is_empty()
    }

    /// Le plus petit rectangle qui contient les deux.
    pub fn union(&self, other: Rect) -> Rect {
        if self.is_empty() {
            return other;
        }
        if other.is_empty() {
            return *self;
        }
        let (x0, y0) = (self.x.min(other.x), self.y.min(other.y));
        let (x1, y1) = (self.right().max(other.right()), self.bottom().max(other.bottom()));
        Rect::new(x0, y0, x1 - x0, y1 - y0)
    }
}

/// Découpe et cible du dessin. Sans découpe, `pixel` écrit directement sur le bus. Avec,
/// chaque pixel est situé dans la fenêtre demandée et seuls ceux de la zone partent : tout
/// le code de dessin existant peut redessiner une partie de lui-même sans le savoir. La
/// cible peut aussi être une bande en mémoire (capture d'écran) au lieu de la dalle.
struct Surface {
    clipped: bool,
    clip: Rect,
    /// Fenêtre demandée par `window`, et position du prochain pixel dans celle-ci.
    window: Rect,
    next_x: u16,
    next_y: u16,
    /// Partie visible de la fenêtre (fenêtre ∩ découpe).
    visible: Rect,
    /// Bande en mémoire qui reçoit les pixels au lieu de l'écran, et la zone qu'elle couvre.
    band: *mut u16,
    band_area: Rect,
}

static mut SURFACE: Surface = Surface {
    clipped: false,
    clip: Rect::SCREEN,
    window: Rect::SCREEN,
    next_x: 0,
    next_y: 0,
    visible: Rect::SCREEN,
    band: core::ptr::null_mut(),
    band_area: Rect::SCREEN,
};

#[inline(always)]
fn surface() -> &'static mut Surface {
    unsafe { &mut *core::ptr::addr_of_mut!(SURFACE) }
}

/// Restreint le dessin à `clip`, ou le libère (`None`). Une bande de capture reste active.
pub fn set_clip(clip: Option<Rect>) {
    let s = surface();
    let banded = !s.band.is_null();
    s.clipped = clip.is_some() || banded;
    s.clip = clip.unwrap_or(Rect::SCREEN);
    // Jamais au-delà de la bande : on écrirait hors du tampon.
    if banded {
        s.clip = s.clip.intersect(s.band_area);
    }
}

/// Zone de découpe en cours, s'il y en a une.
pub fn clip() -> Option<Rect> {
    let s = surface();
    s.clipped.then_some(s.clip)
}

/// Lignes `[first, last)` d'une image de `height` lignes posée en `y` qui touchent la
/// découpe : un dessin peut sauter les autres sans les lire.
pub fn visible_rows(y: u16, height: u16) -> (u16, u16) {
    let s = surface();
    if !s.clipped {
        return (0, height);
    }
    let first = s.clip.y.saturating_sub(y).min(height);
    let last = s.clip.bottom().saturating_sub(y).min(height).max(first);
    (first, last)
}

/// Dessine dans `band` (largeur de l'écran, `band.len() / WIDTH` lignes à partir de `top`)
/// au lieu de l'écran, jusqu'à `end_capture` : sert à relire une image que l'écran, lui,
/// ne rend pas.
pub fn capture_into(band: &mut [u16], top: u16) {
    draw_into(band, Rect::new(0, top, WIDTH, (band.len() / WIDTH as usize) as u16));
}

/// Dessine dans `band` au lieu de l'écran, jusqu'à `end_capture` : `band` reçoit la zone
/// `area` ligne par ligne (`area.width * area.height` pixels au moins). Sert à composer une
/// zone en mémoire avant de l'envoyer d'un coup (`send`), sans que l'écran montre les
/// couches intermédiaires.
pub fn draw_into(band: &mut [u16], area: Rect) {
    assert!(band.len() >= area.width as usize * area.height as usize);
    let s = surface();
    s.band = band.as_mut_ptr();
    s.band_area = area;
    s.clipped = true;
    s.clip = area;
}

/// Envoie à l'écran une zone composée en mémoire (`draw_into`), déjà assombrie s'il le fallait.
pub fn send(area: Rect, pixels: &[u16]) {
    if area.is_empty() {
        return;
    }
    panel_window(area.x, area.y, area.width, area.height);
    for &color in &pixels[..area.width as usize * area.height as usize] {
        reg::write(DATA, color as u32);
    }
}

pub fn end_capture() {
    let s = surface();
    s.band = core::ptr::null_mut();
    s.clipped = false;
    s.clip = Rect::SCREEN;
}

/// Ouvre une zone de dessin ; les pixels suivants la remplissent ligne par ligne.
pub fn window(x: u16, y: u16, width: u16, height: u16) {
    let s = surface();
    if s.clipped {
        s.window = Rect::new(x, y, width, height);
        s.next_x = x;
        s.next_y = y;
        s.visible = s.window.intersect(s.clip);
        if s.visible.is_empty() || !s.band.is_null() {
            return;
        }
        let v = s.visible;
        return panel_window(v.x, v.y, v.width, v.height);
    }
    panel_window(x, y, width, height);
}

fn panel_window(x: u16, y: u16, width: u16, height: u16) {
    let (x1, y0) = (x + width - 1, y + FIRST_ROW);
    let y1 = y0 + height - 1;
    command(COLUMN_ADDRESS, &[(x >> 8) as u8, x as u8, (x1 >> 8) as u8, x1 as u8]);
    command(ROW_ADDRESS, &[(y0 >> 8) as u8, y0 as u8, (y1 >> 8) as u8, y1 as u8]);
    command(MEMORY_WRITE, &[]);
    reg::write(CON, CON_PIXELS);
    PIXELS_SENT.store(true, Ordering::Relaxed);
}

/// Mode assombri : chaque composante des pixels envoyés est décalée de ce nombre de bits.
static DIM: AtomicU8 = AtomicU8::new(0);

/// Assombrit tout ce qui sera dessiné : `shift` = 1 divise la lumière par 2, 3 par 8,
/// 0 rend l'affichage normal. L'écran ne se relit pas : pour assombrir ce qui est affiché,
/// on le redessine dans ce mode. Le firmware d'origine s'en sert sous ses fenêtres, par 2
/// sous une question, par 8 sous un simple message.
pub fn set_dim(shift: u8) {
    DIM.store(shift, Ordering::Relaxed);
}

/// Divise chaque composante RGB565 par 2 puissance `shift`, comme le firmware d'origine.
const fn dimmed(color: u16, shift: u8) -> u16 {
    let red = (color >> 11) >> shift;
    let green = ((color >> 5) & 0x3F) >> shift;
    let blue = (color & 0x1F) >> shift;
    (red << 11) | (green << 5) | blue
}

/// Envoie un pixel RGB565 dans la zone ouverte.
#[inline(always)]
pub fn pixel(color: u16) {
    let shift = DIM.load(Ordering::Relaxed);
    let color = if shift != 0 { dimmed(color, shift) } else { color };
    let s = surface();
    if !s.clipped {
        reg::write(DATA, color as u32);
        return;
    }
    clipped_pixel(s, color);
}

/// Un pixel sous découpe : situé dans la fenêtre demandée, envoyé seulement s'il est visible.
#[inline(never)]
fn clipped_pixel(s: &mut Surface, color: u16) {
    let (x, y) = (s.next_x, s.next_y);
    s.next_x += 1;
    if s.next_x == s.window.right() {
        s.next_x = s.window.x;
        s.next_y += 1;
    }
    let v = s.visible;
    if x < v.x || x >= v.right() || y < v.y || y >= v.bottom() {
        return;
    }
    if s.band.is_null() {
        reg::write(DATA, color as u32);
    } else {
        let b = s.band_area;
        let at = (y - b.y) as usize * b.width as usize + (x - b.x) as usize;
        unsafe { s.band.add(at).write(color) };
    }
}

pub fn fill(x: u16, y: u16, width: u16, height: u16, color: u16) {
    // Sous découpe, on ne remplit que la partie visible, sans parcourir le reste.
    let area = match clip() {
        Some(clip) => Rect::new(x, y, width, height).intersect(clip),
        None => Rect::new(x, y, width, height),
    };
    if area.is_empty() {
        return;
    }
    window(area.x, area.y, area.width, area.height);
    for _ in 0..area.width as u32 * area.height as u32 {
        pixel(color);
    }
}

/// Remplit tout l'écran.
pub fn clear(color: u16) {
    fill(0, 0, WIDTH, HEIGHT, color);
}

/// Convertit une couleur rouge/vert/bleu sur 8 bits en RGB565.
pub const fn rgb(r: u8, g: u8, b: u8) -> u16 {
    ((r as u16 & 0xF8) << 8) | ((g as u16 & 0xFC) << 3) | (b as u16 >> 3)
}
