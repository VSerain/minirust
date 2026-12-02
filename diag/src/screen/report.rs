//! La page du rapport : une ligne par information, en lettres capitales.
use super::font::LINE_HEIGHT;
use super::line::Line;
use crate::probes::cpu::Cpu;
use crate::probes::ram::{End, Zone};
use minirust_sdk::display::{self, rgb};

const PAPER: u16 = rgb(0, 0, 0);
const INK: u16 = rgb(255, 255, 255);
const TITLE: u16 = rgb(115, 251, 247);
const MUTED: u16 = rgb(150, 150, 150);
const LEFT: u16 = 4;
const TOP: u16 = 2;

const ROW_TITLE: u16 = 0;
const ROW_CORE: u16 = 1;
const ROW_CPUID: u16 = 2;
const ROW_MEASURED: u16 = 3;
const ROW_CONFIGURED: u16 = 4;
const ROW_REFERENCE: u16 = 5;
const ROW_RAM: u16 = 6;
const ROW_HELP: u16 = 8;

fn show(row: u16, line: Line, ink: u16) {
    line.draw(LEFT, TOP + row * LINE_HEIGHT, ink, PAPER);
}

/// Écran noir et titre : visible dès que l'écran marche, avant toute mesure.
pub fn draw_title() {
    display::clear(PAPER);
    show(ROW_TITLE, Line::new().text("DIAGNOSTIC ECHO MINI"), TITLE);
}

/// Indique ce qui est en cours, à la place des résultats de RAM.
pub fn draw_progress(text: &str) {
    show(ROW_RAM, Line::new().text(text), MUTED);
}

pub fn draw_cpu(cpu: &Cpu) {
    let core = match cpu.name {
        Some(name) => Line::new().text("CPU ").text(name).text(" R").decimal(cpu.variant).text("P").decimal(cpu.revision),
        None => Line::new().text("CPU INCONNU"),
    };
    show(ROW_CORE, core, INK);
    show(ROW_CPUID, Line::new().text("CPUID ").hex(cpu.id), MUTED);
    let measured = match cpu.measured_hz {
        Some(hz) => Line::new().text("MESURE ").megahertz(hz),
        None => Line::new().text("MESURE IMPOSSIBLE"),
    };
    show(ROW_MEASURED, measured, INK);
    show(ROW_CONFIGURED, Line::new().text("REGLAGE ").megahertz(cpu.configured_hz), MUTED);
    let reference = match cpu.reference_hz {
        Some(hz) => Line::new().text("REF ").megahertz(hz),
        None => Line::new().text("STCALIB ").hex(cpu.calibration),
    };
    show(ROW_REFERENCE, reference, MUTED);
}

fn end_label(end: End) -> &'static str {
    match end {
        End::Fault => "FAUTE",
        End::NoMemory => "VIDE",
        End::Mirror => "MIROIR",
        End::Limit => "LIMITE",
    }
}

pub fn draw_ram(zones: &[Zone]) {
    for (index, zone) in zones.iter().enumerate() {
        let line = Line::new().text(zone.name).text(" ").kilobytes(zone.bytes).text(" ").text(end_label(zone.end));
        show(ROW_RAM + index as u16, line, INK);
    }
}

pub fn draw_help() {
    show(ROW_HELP, Line::new().text("MARCHE LONG: ETEINDRE"), MUTED);
}
