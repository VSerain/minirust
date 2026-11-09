#!/usr/bin/env python3
"""Renders Windows-1252 from a TTF to firmware/src/resources/font.rs, 1 bit per pixel."""
import sys
from PIL import Image, ImageDraw, ImageFont
ttf, size, height = sys.argv[1], 13, 16
f = ImageFont.truetype(ttf, size)
out = ['//! Police de secours, générée par tools/make_font.py à partir de DejaVu Sans.', f'pub const HEIGHT: usize = {height};', '',
       '/// Largeur et lignes d\'un caractère Windows-1252 ; le bit 15 est son pixel le plus à gauche.',
       'pub fn glyph(c: u8) -> (u8, &\'static [u16; HEIGHT]) {',
       '    let i = match c {', '        32..=126 => c as usize - 32,', '        128..=255 => c as usize - 128 + 95,', '        _ => 31,', '    };',
       '    (WIDTHS[i], &ROWS[i])', '}', '']
widths, rows = [], []
for c in list(range(32, 127)) + list(range(128, 256)):
    char = bytes([c]).decode('cp1252', 'replace').replace('\ufffd', '?')
    w = min(int(f.getlength(char) + 0.99), 15) or 4
    im = Image.new('1', (16, height), 0)
    ImageDraw.Draw(im).text((0, 0), char, fill=1, font=f)
    r = []
    for y in range(height):
        v = 0
        for x in range(w):
            if im.getpixel((x, y)):
                v |= 1 << (15 - x)
        r.append(v)
    widths.append(w)
    rows.append(r)
out.append(f'const WIDTHS: [u8; {len(widths)}] = {widths};')
out.append(f'const ROWS: [[u16; HEIGHT]; {len(rows)}] = [')
for r in rows:
    out.append('    [' + ', '.join(hex(v) for v in r) + '],')
out.append('];')
open('firmware/src/resources/font.rs', 'w').write('\n'.join(out) + '\n')
