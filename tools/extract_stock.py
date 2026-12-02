#!/usr/bin/env python3
"""Extracts everything the Rust firmware reuses from a stock image into plain files.

usage: extract_stock.py STOCK.IMG OUT_DIR

The output is what `pack_firmware.py` builds from: edit a PNG and the next build uses it.
It stays out of git: this content belongs to FiiO and must not be redistributed.
"""
import json, os, re, struct, sys, zlib

IMAGE_MAGIC = b'ROCK26IMAGERES'
IMAGE_HEADER, IMAGE_ENTRY = 32, 16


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


README = '''# Contenu repris du firmware d'origine

Tout ce qui vient de `HIFIEC40.IMG` est ici, sous forme de fichiers. `firmware/build.sh`
construit l'image à partir d'eux : modifie un PNG, et il changera dans le firmware.

Ce dossier appartient à FiiO : il n'est pas suivi par git et ne doit pas être redistribué.
Pour le recréer : `python3 tools/extract_stock.py HIFIEC40.IMG firmware/src/stock`.

| Dossier | Contenu | Utilisé par |
|---|---|---|
| `images/` | 1632 images PNG, `index.json` garde leur ordre | `src/resources/rock.rs`, `ids.rs` |
'''


def main():
    stock, out = sys.argv[1:3]
    data = open(stock, 'rb').read()
    with open(f'{out}/README.md', 'w', encoding='utf-8') as f:
        f.write(README)
    print(f'{images(data, out)} images -> {out}')


main()
