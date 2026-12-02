#!/usr/bin/env python3
"""Packs a linked firmware ELF into an RKnano .IMG the emulator can boot.
usage: pack_firmware.py firmware.elf OUT.IMG [STOCK_DIR]

Without STOCK_DIR, the image holds only the code (diag/ uses this), still padded and CRC'd.

With STOCK_DIR, also writes MINIRUST.IMG next to OUT.IMG: the same image for the 512 MB model.

STOCK_DIR is what extract_stock.py produced: images, font, texts and audio decoders
are built from those files. The result contains FiiO content: fine for personal use,
not to redistribute.

Size, build date and CRC follow stock images, but it is NOT safe to flash on a player yet:
see "Avant tout essai sur un vrai lecteur" in docs/ROADMAP_FIRMWARE.md.
"""
import json, shutil, struct, subprocess, sys, tempfile, time, os, zlib
LOAD_BASE, CODE_EXEC, DATA_EXEC = 0x03050000, 0x03050000, 0x03004000
TABLE, MODULES = 0x208, 2
elf, out = sys.argv[1:3]
stock = sys.argv[3] if len(sys.argv) > 3 else None
PACK_OFFSET = 0x2A0000
# Décodeurs : les dix d'origine (621 Ko) et notre programme du cœur 1, jusqu'au paquet
# d'images. Hors de la section firmware déclarée par l'en-tête (0x200 à 0x185BBC), comme avant
# à 0x200000 ; descendus à 0x190000 le 23/11/2026 pour faire place au décodeur MP3 Helix.
CODEC_OFFSET = 0x190000
CODEC_MAGIC = b'ECOD'
SECTOR = 512
# Decoder number, as the stock firmware sends it, and its module in the stock image.
CODEC_NUMBERS = {0: 'mp3', 1: 'wma', 2: 'aac', 3: 'wav', 4: 'ogg', 6: 'flac', 7: 'alac', 8: 'ape', 9: 'dff', 10: 'dsf'}
# Notre programme du cœur 1 (firmware/core1), rangé comme un décodeur sous ce numéro, si
# build.sh l'a produit (dossier dans la variable MINIRUST_CORE1 : code.bin et data.bin).
CORE1_NUMBER = 11
CODEC_AREA_BYTES = PACK_OFFSET - CODEC_OFFSET
IMAGE_HEADER, IMAGE_ENTRY = 32, 16
FONT_OFFSET = 0x1880000
TEXT_OFFSET = 0x1AA0000
SMALL_FONT_OFFSET = 0x1D00000
REELS_OFFSET = 0x1F10000
# An update image is exactly this long, then a CRC. Stock images verify with this polynomial.
IMAGE_BYTES = 0x2000000
CRC_POLYNOMIAL = 0x04C10DB7
REELS_MAGIC = b'EREE'
# Reel animation: first image of the default theme, and how the themes follow each other.
REEL_FIRST, REEL_FRAMES, THEMES, IMAGES_PER_THEME, REFERENCE_THEME = 514, 12, 5, 313, 1
# What opening a drawing zone on the panel costs, counted in pixels.
ZONE_COST = 20
def codec_area(stock):
    directory = bytearray(SECTOR)
    directory[:4] = CODEC_MAGIC
    blobs = bytearray()
    def add(path):
        part = open(path, 'rb').read()
        at = SECTOR + len(blobs)
        blobs.extend(part)
        blobs.extend(bytes(-len(blobs) % SECTOR))
        return at, len(part)
    for number, name in CODEC_NUMBERS.items():
        code_at, code_len = add(f'{stock}/codecs/{name}.code.bin')
        data_at, data_len = add(f'{stock}/codecs/{name}.data.bin')
        struct.pack_into('<4I', directory, 16 + 16 * number, code_at, code_len, data_at, data_len)
    core1 = os.environ.get('MINIRUST_CORE1')
    if core1:
        code_at, code_len = add(f'{core1}/code.bin')
        data_at, data_len = add(f'{core1}/data.bin')
        struct.pack_into('<4I', directory, 16 + 16 * CORE1_NUMBER, code_at, code_len, data_at, data_len)
        print(f'programme du cœur 1 : {code_len // 1000} ko de code')
    print(f'décodeurs: {len(CODEC_NUMBERS)}, {len(blobs) // 1000} ko')
    assert SECTOR + len(blobs) <= CODEC_AREA_BYTES, 'décodeurs au-delà de leur zone'
    return bytes(directory + blobs)


def read_png(path):
    """Decodes an 8-bit RGB or RGBA PNG; returns width, height and RGB565 big-endian pixels."""
    data = open(path, 'rb').read()
    at, idat = 8, bytearray()
    while at < len(data):
        length, kind = struct.unpack_from('>I4s', data, at)
        body = data[at + 8:at + 8 + length]
        if kind == b'IHDR':
            width, height, depth, color = struct.unpack_from('>IIBB', body)
            if depth != 8 or color not in (2, 6):
                sys.exit(f'{path}: seul le PNG RVB 8 bits est pris en charge')
        elif kind == b'IDAT':
            idat += body
        at += 12 + length
    channels = 3 if color == 2 else 4
    stride = width * channels
    raw = zlib.decompress(bytes(idat))
    previous = bytes(stride)
    out = bytearray(width * height * 2)
    for y in range(height):
        kind = raw[y * (stride + 1)]
        line = bytearray(raw[y * (stride + 1) + 1:(y + 1) * (stride + 1)])
        if kind == 1:
            for i in range(channels, stride):
                line[i] = (line[i] + line[i - channels]) & 255
        elif kind == 2:
            line = bytearray((a + b) & 255 for a, b in zip(line, previous))
        elif kind == 3:
            for i in range(stride):
                left = line[i - channels] if i >= channels else 0
                line[i] = (line[i] + (left + previous[i]) // 2) & 255
        elif kind == 4:
            for i in range(stride):
                a = line[i - channels] if i >= channels else 0
                b, c = previous[i], previous[i - channels] if i >= channels else 0
                p = a + b - c
                pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
                line[i] = (line[i] + (a if pa <= pb and pa <= pc else b if pb <= pc else c)) & 255
        previous = bytes(line)
        for x in range(width):
            r, g, b = line[x * channels:x * channels + 3]
            v = (r >> 3) << 11 | (g >> 2) << 5 | b >> 3
            out[(y * width + x) * 2] = v >> 8
            out[(y * width + x) * 2 + 1] = v & 255
    return width, height, bytes(out)


def image_pack(stock):
    """Rebuilds the image pack from the PNG files, and caches it until one of them changes."""
    folder = f'{stock}/images'
    cache = 'target/images.pack'
    index = json.load(open(f'{folder}/index.json'))
    newest = max(os.path.getmtime(f'{folder}/{e["file"]}') for e in index['images'])
    if os.path.exists(cache) and os.path.getmtime(cache) >= newest:
        return open(cache, 'rb').read()
    print('images: reconstruction du pack...')
    header = bytes.fromhex(index['header'])
    table = bytearray(IMAGE_ENTRY * len(index['images']))
    body = bytearray()
    start = IMAGE_HEADER + len(table)
    for n, entry in enumerate(index['images']):
        width, height, pixels = read_png(f'{folder}/{entry["file"]}')
        struct.pack_into('<HHHHII', table, n * IMAGE_ENTRY, width, height, entry['a'], entry['b'], len(pixels), start + len(body))
        body += pixels
    pack = header + table + body
    open(cache, 'wb').write(pack)
    return pack


def changed_zones(a, b, width, height):
    """Rectangles covering the pixels that differ, cut to send as little as possible."""
    changed = [[a[(y * width + x) * 2:(y * width + x) * 2 + 2] != b[(y * width + x) * 2:(y * width + x) * 2 + 2]
                for x in range(width)] for y in range(height)]
    best, best_cost = [], None
    for band in (1, 2, 3, 4, 5, 6, 10, 12, 15, 20, 30, 60):
        columns = []
        for top in range(0, height, band):
            rows = changed[top:top + band]
            columns.append((top, len(rows), [any(r[x] for r in rows) for x in range(width)]))
        for gap in (2, 4, 8, 16, 32, 64):
            zones = []
            for top, rows, used in columns:
                start = last = None
                for x in range(width):
                    if not used[x]:
                        continue
                    if start is not None and x - last > gap:
                        zones.append((start, top, last - start + 1, rows))
                        start = None
                    if start is None:
                        start = x
                    last = x
                if start is not None:
                    zones.append((start, top, last - start + 1, rows))
            cost = sum(w * h for _, _, w, h in zones) + ZONE_COST * len(zones)
            if best_cost is None or cost < best_cost:
                best, best_cost = zones, cost
    return best


def reel_patches(stock):
    """For each theme, what changes from one reel image to the next: the panel only needs that.

    A first sector gives where each step starts. A step is a zone count, then for each zone
    its x, y, width and height, followed by its pixels.
    """
    folder = f'{stock}/images'
    cache = 'target/reels.pack'
    index = json.load(open(f'{folder}/index.json'))
    if os.path.exists(cache) and os.path.getmtime(cache) >= max(os.path.getmtime(__file__), os.path.getmtime(f'{folder}/index.json')):
        return open(cache, 'rb').read()
    print('bobines: calcul des différences...')
    head = bytearray(SECTOR)
    head[:4] = REELS_MAGIC
    body = bytearray()
    for theme in range(THEMES):
        first = REEL_FIRST + (theme - REFERENCE_THEME) * IMAGES_PER_THEME
        frames = [read_png(f'{folder}/{index["images"][first + n]["file"]}') for n in range(REEL_FRAMES)]
        for n in range(REEL_FRAMES):
            width, height, a = frames[n]
            b = frames[(n + 1) % REEL_FRAMES][2]
            zones = changed_zones(a, b, width, height)
            struct.pack_into('<I', head, 4 + 4 * (theme * REEL_FRAMES + n), SECTOR + len(body))
            body += struct.pack('<H', len(zones))
            for x, y, w, h in zones:
                body += struct.pack('<4H', x, y, w, h)
                for row in range(y, y + h):
                    body += b[(row * width + x) * 2:(row * width + x + w) * 2]
    pack = bytes(head + body)
    open(cache, 'wb').write(pack)
    print(f'bobines: {len(pack) // 1000} ko')
    return pack


def section(name):
    with tempfile.TemporaryDirectory() as d:
        p = os.path.join(d, 's.bin')
        subprocess.run(['arm-none-eabi-objcopy', '-O', 'binary', '-j', name, elf, p], check=True)
        return open(p, 'rb').read()
sizes = subprocess.run(['arm-none-eabi-size', '-A', elf], capture_output=True, text=True).stdout
bss = next(int(l.split()[1]) for l in sizes.splitlines() if l.startswith('.bss'))
code, data = section('.text'), section('.data')
# Data stored word-aligned, as in stock images: a boot ROM copying by words may require it.
code += bytes(-len(code) % 16)
# Essai de la limite sur un vrai lecteur : PACK_PAD_CODE=N complète le code par des zéros
# jusqu'à N octets (jamais exécutés), pour vérifier que la boot ROM démarre un code de cette
# taille avant que le firmware l'atteigne vraiment.
code += bytes(max(0, int(os.environ.get('PACK_PAD_CODE', '0')) - len(code)))
# File offset of the first byte of code: exactly where stock images keep module 0
# (0x030795CC). The real boot ROM did not start our code stored at 0x1200, and started it
# in a stock image at this place.
first = 0x297CC
assert first >= 0x200 + len(code), 'code trop gros pour sa place'
# La boot ROM ne range pas l'image en SRAM avant de copier les modules : elle les lit dans
# la flash. Preuve : les données du module 0 de MINIV400 se chargent jusqu'à 0x030A5F6C et
# son module 1 à 0x030A6B30, au-delà de la fin de la SRAM (0x030A0000). Seule compte la
# limite ci-dessus, qui garde le code avant l'endroit où il est rangé.
data += bytes(-len(data) % 16)
bss += -bss % 16
code_load = LOAD_BASE + first - 0x200
data_load = code_load + len(code)
# Module 1 : la boot ROM le copie aussi. L'origine y met l'overlay d'initialisation ; nous
# n'en avons pas besoin, mais une longueur nulle a laissé le vrai lecteur figé, alors il reçoit
# 16 octets nuls de code et de données. Ses données tombent dans notre BSS : des zéros, sans
# effet. Pas de BSS, comme le module 1 de l'origine.
FILLER = 16
filler_load = data_load + len(data)
end_load = filler_load + 2 * FILLER
img = bytearray(first + len(code) + len(data) + 2 * FILLER + 4096)
img[0x1F8:0x200] = b'RKnanoFW'
struct.pack_into('<II', img, 0x200, LOAD_BASE, MODULES)
struct.pack_into('<8I', img, TABLE, code_load, CODE_EXEC, len(code), data_load, DATA_EXEC, len(data), DATA_EXEC + len(data), bss)
struct.pack_into('<8I', img, TABLE + 32, filler_load, 0x0307A000, FILLER, filler_load + FILLER, 0x0301E000, FILLER, 0x0301E000 + FILLER, 0)
img[first:first + len(code)] = code
img[first + len(code):first + len(code) + len(data)] = data
if stock:
    img = img.ljust(CODEC_OFFSET, b'\0')[:CODEC_OFFSET] if len(img) <= CODEC_OFFSET else sys.exit('code trop gros')
    img += codec_area(stock)
    img = img.ljust(PACK_OFFSET, b'\0') + image_pack(stock)
    assert len(img) <= FONT_OFFSET, 'pack images trop gros'
    img = img.ljust(FONT_OFFSET, b'\0') + open(f'{stock}/fonts/font_ui.bin', 'rb').read()
    assert len(img) <= TEXT_OFFSET, 'police trop grosse'
    img = img.ljust(TEXT_OFFSET, b'\0') + open(f'{stock}/text/menus.bin', 'rb').read()
    assert len(img) <= SMALL_FONT_OFFSET, 'textes trop gros'
    img = img.ljust(SMALL_FONT_OFFSET, b'\0') + open(f'{stock}/fonts/font_small.bin', 'rb').read()
    assert len(img) <= REELS_OFFSET, 'petite police trop grosse'
    img = img.ljust(REELS_OFFSET, b'\0') + reel_patches(stock)
def crc(data):
    table = []
    for byte in range(256):
        value = byte << 24
        for _ in range(8):
            value = (value << 1 ^ CRC_POLYNOMIAL if value & 0x80000000 else value << 1) & 0xFFFFFFFF
        table.append(value)
    value = 0
    for byte in data:
        value = (value << 8 & 0xFFFFFFFF) ^ table[(value >> 24 ^ byte) & 255]
    return value


# Section table of MINIV400.IMG (0x50 to 0x1F8), written as is into our images. Groups of
# (count, then count pairs of file offset and length): firmware (four entries, the first
# three empty at 0x200), the two fonts, the encoding tables, the texts, the images, and an
# empty last group; 0x1F4 is the end of the content rounded to 4 KB.
#
# Kept identical to stock: these values are the only ones seen starting on a real player
# (diag/blink). Every other try also broke the header copy (see finish), so whether other
# values would do is unknown; our firmware never reads the table, so this costs nothing.
STOCK_SECTIONS = [
    (0x50, 4), (0x54, 0x200), (0x5C, 0x200), (0x64, 0x200), (0x6C, 0x200), (0x70, 0x1859BC),
    (0x74, 2), (0x78, 0x185BBC), (0x7C, 0x201C06), (0x80, 0x3877C2), (0x84, 0x211C06),
    (0xC8, 1), (0xCC, 0x5993C8), (0xD0, 0x1CA34A),
    (0xF4, 1), (0xF8, 0x763712), (0xFC, 0x25DD7A),
    (0x148, 1), (0x14C, 0x9C148C), (0x150, 0x160A02A),
    (0x19C, 1), (0x1F4, 0x1FCC000),
]


def sections(final):
    assert end_load - LOAD_BASE <= 0x1859BC, 'modules au-delà de la longueur du firmware'
    for offset, value in STOCK_SECTIONS:
        struct.pack_into('<I', final, offset, value)


def finish(path):
    final = bytearray(img.ljust(IMAGE_BYTES, b'\0'))
    assert len(final) == IMAGE_BYTES, 'image trop grosse'
    sections(final)
    # Build date, in BCD: year (low byte first), day, month.
    today = time.localtime()
    bcd = lambda value: value // 10 << 4 | value % 10
    final[:4] = bytes([bcd(today.tm_year % 100), bcd(today.tm_year // 100), bcd(today.tm_mday), bcd(today.tm_mon)])
    final[0x0C:0x10] = bytes.fromhex('10325476')
    final[0x10:0x18] = b'Rockchip'
    final[0x30:0x3E] = b'RKnano SDK 1.0'
    # Copie de l'en-tête (0x000 à 0x1FF) à l'offset écrit en 0x1F4, comme toutes les images
    # d'origine. Le vrai lecteur ne démarre pas sans elle, ni si elle diffère de l'en-tête
    # (essais de diag/blink sur un 512 Mo) : c'est la cause de l'écran noir.
    copy = struct.unpack_from('<I', final, 0x1F4)[0]
    assert len(img) <= copy and not any(final[copy:copy + 0x200]), 'contenu sur la copie de l\'en-tête'
    final[copy:copy + 0x200] = final[:0x200]
    open(path, 'wb').write(final + struct.pack('<I', crc(final)))


if stock:
    assert len(img) <= IMAGE_BYTES, 'image trop grosse'
    finish(out)
    # The same image serves both models: this name makes the web page pick the 512 MB one.
    shutil.copyfile(out, os.path.join(os.path.dirname(out), 'MINIRUST.IMG'))
else:
    # Sans contenu de l'origine, par exemple le firmware de diagnostic : image complète quand même.
    finish(out)
print(f'{out}: code {len(code)} octets, data {len(data)}, bss {bss}, contenu {len(img) // 1000} ko')
