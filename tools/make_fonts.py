#!/usr/bin/env python3
"""Construit les polices du firmware (firmware/fonts/*.bin.gz) depuis des polices libres.

usage: make_fonts.py FUSION12.bdf FUSION10.bdf FUSION8.bdf UNIFONT.hex.gz OUT_DIR

Sources (voir firmware/fonts/README.md pour les versions et les adresses) :
- Fusion Pixel Font, proportionnelle, 12 px pour l'interface, 10 px pour la petite police,
  8 px en secours de la petite ;
- GNU Unifont, en secours de l'interface pour les caractères que Fusion n'a pas.

Format produit, un enregistrement par caractère Unicode de 0 à 0xFFFF, rangé à `code × taille` :
- ui.bin : 33 octets, 16 lignes de 16 bits (gros-boutiste, bit de poids fort à gauche), puis
  la largeur d'avance ; ligne de base sous la ligne 12 ;
- small.bin : 32 octets, 12 lignes, la largeur au 25e octet ; ligne de base sous la ligne 9.
"""
import gzip
import os
import sys

CODES = 0x10000
WIDTH_MASK = 0x1F
UI = dict(stride=33, rows=16, width_at=32, baseline=13)
SMALL = dict(stride=32, rows=12, width_at=24, baseline=10)


def bdf(path, baseline, rows):
    """Caractères d'une police BDF : {code: (avance, lignes)}, la ligne de base à `baseline`."""
    glyphs, bitmap = {}, None
    for line in open(path, encoding='latin-1'):
        parts = line.split()
        if not parts:
            continue
        key = parts[0]
        if key == 'ENCODING':
            code = int(parts[1])
        elif key == 'DWIDTH':
            advance = int(parts[1])
        elif key == 'BBX':
            width, height, x_offset, y_offset = map(int, parts[1:5])
        elif key == 'BITMAP':
            bitmap = []
        elif key == 'ENDCHAR':
            if 0 <= code < CODES:
                lines = [0] * rows
                top = baseline - (y_offset + height)
                for i, hexa in enumerate(bitmap):
                    y = top + i
                    if not 0 <= y < rows:
                        continue
                    bits, value = len(hexa) * 4, int(hexa, 16)
                    value = value >> (bits - 16) if bits > 16 else value << (16 - bits)
                    value = value >> x_offset if x_offset >= 0 else value << -x_offset
                    lines[y] = value & 0xFFFF
                glyphs[code] = (advance, lines)
            bitmap = None
        elif bitmap is not None:
            bitmap.append(key)
    return glyphs


def unifont(path):
    """Caractères d'Unifont (.hex) : 8 ou 16 colonnes, avance prise sur le dessin."""
    glyphs = {}
    for line in gzip.open(path, 'rt'):
        code, hexa = line.strip().split(':')
        code = int(code, 16)
        if code >= CODES:
            continue
        if len(hexa) == 32:
            lines = [int(hexa[i:i + 2], 16) << 8 for i in range(0, 32, 2)]
        else:
            lines = [int(hexa[i:i + 4], 16) for i in range(0, 64, 4)]
        used = 0
        for value in lines:
            used |= value
        # Dernière colonne allumée, plus une colonne d'espace.
        advance = 16 - (used & -used).bit_length() + 2 if used else len(hexa) // 4
        glyphs[code] = (advance, lines)
    return glyphs


def write(path, layout, *sources):
    out = bytearray(CODES * layout['stride'])
    found = 0
    for code in range(CODES):
        glyph = next((source[code] for source in sources if code in source), None)
        if glyph is None:
            continue
        found += 1
        advance, lines = glyph
        at = code * layout['stride']
        for row in range(layout['rows']):
            out[at + 2 * row:at + 2 * row + 2] = lines[row].to_bytes(2, 'big')
        out[at + layout['width_at']] = min(advance, WIDTH_MASK)
    # Date à zéro : le même contenu donne le même fichier, d'une construction à l'autre.
    with open(path, 'wb') as raw, gzip.GzipFile(fileobj=raw, mode='wb', compresslevel=9, mtime=0) as f:
        f.write(out)
    print(f'{path}: {found} caractères')


def main():
    fusion12, fusion10, fusion8, unifont_hex, out = sys.argv[1:6]
    os.makedirs(out, exist_ok=True)
    write(os.path.join(out, 'ui.bin.gz'), UI, bdf(fusion12, UI['baseline'], UI['rows']), unifont(unifont_hex))
    write(os.path.join(out, 'small.bin.gz'), SMALL, bdf(fusion10, SMALL['baseline'], SMALL['rows']), bdf(fusion8, SMALL['baseline'], SMALL['rows']))


if __name__ == '__main__':
    main()
