#!/usr/bin/env python3
"""Extracts everything the Rust firmware reuses from a stock image into plain files.

usage: extract_stock.py STOCK.IMG OUT_DIR

The output is what `pack_firmware.py` builds from: edit a PNG and the next build uses it.
It stays out of git: this content belongs to FiiO and must not be redistributed.
"""
import json, os, re, struct, sys, zlib

LOAD_BASE, TABLE = 0x03050000, 0x208
IMAGE_MAGIC = b'ROCK26IMAGERES'
IMAGE_HEADER, IMAGE_ENTRY = 32, 16
# File offset and size of the sections after the code, see docs/HARDWARE_API.md.
SECTIONS = {
    'fonts/font_small.bin': (0x18C640, 0x201C06),
    'fonts/font_ui.bin': (0x38E246, 0x211C06),
    'tables/charsets.bin': (0x59FE4C, 0x1CA34A),
    'text/menus.bin': (0x76A196, 0x2573A8),
}
CODECS = {'mp3': 73, 'wma': 74, 'aac': 75, 'wav': 76, 'ogg': 77, 'flac': 78, 'alac': 79, 'ape': 80, 'dff': 81, 'dsf': 82}
FONT_UI_STRIDE, FONT_ROWS = 33, 16
PREVIEW_COLUMNS = 64
PREVIEW_RANGES = [(0x20, 0x180), (0x3040, 0x3100), (0x4E00, 0x4F00)]
LANGUAGE_TABLE = 2
TEXT_FIRST = 0x3A
TEXT_STRIDE = 0x102


def png(path, width, height, rgb):
    def chunk(kind, body):
        return struct.pack('>I', len(body)) + kind + body + struct.pack('>I', zlib.crc32(kind + body))
    stride = width * 3
    rows = b''.join(b'\0' + rgb[y * stride:(y + 1) * stride] for y in range(height))
    header = struct.pack('>IIBBBBB', width, height, 8, 2, 0, 0, 0)
    with open(path, 'wb') as f:
        f.write(b'\x89PNG\r\n\x1a\n' + chunk(b'IHDR', header) + chunk(b'IDAT', zlib.compress(rows, 6)) + chunk(b'IEND', b''))


def rgb565_to_rgb(pixels):
    out = bytearray(len(pixels) // 2 * 3)
    for i in range(len(pixels) // 2):
        v = pixels[2 * i] << 8 | pixels[2 * i + 1]
        # Each channel keeps its bits on top, so that the way back is exact.
        r, g, b = v >> 11, v >> 5 & 63, v & 31
        out[3 * i:3 * i + 3] = bytes(((r << 3) | (r >> 2), (g << 2) | (g >> 4), (b << 3) | (b >> 2)))
    return bytes(out)


def images(data, out):
    base = data.index(IMAGE_MAGIC)
    count = struct.unpack_from('<I', data, base + 16)[0]
    os.makedirs(f'{out}/images', exist_ok=True)
    index = []
    for i in range(count):
        width, height, a, b, size, offset = struct.unpack_from('<HHHHII', data, base + IMAGE_HEADER + IMAGE_ENTRY * i)
        entry = {'id': i, 'width': width, 'height': height, 'a': a, 'b': b}
        if width * height * 2 == size and size:
            name = f'{i:04d}_{width}x{height}.png'
            png(f'{out}/images/{name}', width, height, rgb565_to_rgb(data[base + offset:base + offset + size]))
        else:
            name = f'{i:04d}.raw'
            with open(f'{out}/images/{name}', 'wb') as f:
                f.write(data[base + offset:base + offset + size])
        entry['file'] = name
        index.append(entry)
    with open(f'{out}/images/index.json', 'w') as f:
        json.dump({'header': data[base:base + IMAGE_HEADER].hex(), 'images': index}, f, indent=0)
    return count


def font_preview(font, out):
    chars = [c for lo, hi in PREVIEW_RANGES for c in range(lo, hi)]
    columns, cell = PREVIEW_COLUMNS, 17
    height = (len(chars) + columns - 1) // columns * cell
    width = columns * cell
    rgb = bytearray(b'\x10\x18\x1c' * (width * height))
    for n, c in enumerate(chars):
        x0, y0 = n % columns * cell, n // columns * cell
        glyph = font[c * FONT_UI_STRIDE:(c + 1) * FONT_UI_STRIDE]
        for y in range(FONT_ROWS):
            bits = glyph[2 * y] << 8 | glyph[2 * y + 1]
            for x in range(16):
                if bits >> (15 - x) & 1:
                    at = ((y0 + y) * width + x0 + x) * 3
                    rgb[at:at + 3] = b'\xf0\xf0\xf0'
    png(out, width, height, bytes(rgb))


def menu_text(menus, out):
    languages = struct.unpack_from('<H', menus, 0)[0]
    starts = struct.unpack_from(f'<{languages}I', menus, LANGUAGE_TABLE)
    with open(out, 'w', encoding='utf-8') as f:
        for number, start in enumerate(starts):
            end = starts[number + 1] if number + 1 < languages else len(menus)
            f.write(f'## langue {number}\n')
            for at in range(start + TEXT_FIRST, end - TEXT_STRIDE, TEXT_STRIDE):
                raw = menus[at:at + TEXT_STRIDE]
                text = raw.decode('utf-16-le', 'replace').split('\0')[0]
                if text:
                    f.write(f'{(at - start - TEXT_FIRST) // TEXT_STRIDE}\t{text}\n')
    return languages


README = '''# Contenu repris du firmware d'origine

Tout ce qui vient de `HIFIEC40.IMG` est ici, sous forme de fichiers. `firmware/build.sh`
construit l'image à partir d'eux : modifie un PNG, et il changera dans le firmware.

Ce dossier appartient à FiiO : il n'est pas suivi par git et ne doit pas être redistribué.
Pour le recréer : `python3 tools/extract_stock.py HIFIEC40.IMG firmware/src/stock`.

| Dossier | Contenu | Utilisé par |
|---|---|---|
| `images/` | 1632 images PNG, `index.json` garde leur ordre | `src/resources/rock.rs`, `ids.rs` |
| `fonts/font_ui.bin` | police de l'interface, 33 octets par caractère Unicode | `src/resources/glyphs.rs` |
| `fonts/font_ui_apercu.png` | aperçu de cette police | à regarder |
| `fonts/font_small.bin` | petite police, 32 octets par caractère | `src/resources/glyphs.rs` |
| `text/menus.bin`, `menus.txt` | textes en 21 langues ; le numéro de ligne de `menus.txt` est celui de `Text(n)` | `src/resources/texts.rs` |
| `codecs/*.bin` | décodeurs du cœur 1 : code et données | `src/engine/codecs/` |
| `tables/charsets.bin` | tables d'encodage (GBK...) | pas encore utilisées |
'''


def main():
    stock, out = sys.argv[1:3]
    data = open(stock, 'rb').read()
    for name, (offset, size) in SECTIONS.items():
        os.makedirs(os.path.dirname(f'{out}/{name}'), exist_ok=True)
        with open(f'{out}/{name}', 'wb') as f:
            f.write(data[offset:offset + size])
    os.makedirs(f'{out}/codecs', exist_ok=True)
    for name, module in CODECS.items():
        code_load, _, code_len, data_load, _, data_len, _, _ = struct.unpack_from('<8I', data, TABLE + 32 * module)
        for part, load, length in (('code', code_load, code_len), ('data', data_load, data_len)):
            start = 0x200 + load - LOAD_BASE
            with open(f'{out}/codecs/{name}.{part}.bin', 'wb') as f:
                f.write(data[start:start + length])
    with open(f'{out}/README.md', 'w', encoding='utf-8') as f:
        f.write(README)
    font_preview(open(f'{out}/fonts/font_ui.bin', 'rb').read(), f'{out}/fonts/font_ui_apercu.png')
    languages = menu_text(open(f'{out}/text/menus.bin', 'rb').read(), f'{out}/text/menus.txt')
    print(f'{images(data, out)} images, {len(CODECS)} décodeurs, {languages} langues -> {out}')


main()
