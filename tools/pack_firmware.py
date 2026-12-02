#!/usr/bin/env python3
"""Packs a linked firmware ELF into an RKnano .IMG the emulator can boot.
usage: pack_firmware.py firmware.elf OUT.IMG

With the MINIRUST_CORE1 variable (the folder of our core 1 program, see firmware/build.sh),
this is the firmware: the image also holds that program and our fonts (firmware/fonts), and
MINIRUST.IMG is written next to OUT.IMG, the same image for the 512 MB model. Without it,
the image holds only the code (diag/ uses this), still padded and CRC'd.

Nothing in the image comes from the stock firmware: images are drawn by the code, texts
are in the code, fonts are free.

Size, build date and CRC follow stock images, but it is NOT safe to flash on a player yet:
see "Avant tout essai sur un vrai lecteur" in docs/ROADMAP_FIRMWARE.md.
"""
import gzip, shutil, struct, subprocess, sys, tempfile, time, os
LOAD_BASE, CODE_EXEC, DATA_EXEC = 0x03050000, 0x03050000, 0x03004000
TABLE, MODULES = 0x208, 2
elf, out = sys.argv[1:3]
# Notre programme du cœur 1 (firmware/core1), jusqu'à 0x2A0000, hors de la section
# firmware déclarée par l'en-tête (0x200 à 0x185BBC). Un secteur d'annuaire à la façon de
# l'origine, qui y rangeait ses décodeurs (retirés depuis), un par numéro.
CODEC_OFFSET = 0x190000
CODEC_MAGIC = b'ECOD'
SECTOR = 512
# Numéro du programme dans l'annuaire, dossier dans la variable MINIRUST_CORE1 (code.bin et
# data.bin), produit par build.sh.
CORE1_NUMBER = 11
CODEC_AREA_BYTES = 0x2A0000 - CODEC_OFFSET
FONT_OFFSET = 0x1880000
SMALL_FONT_OFFSET = 0x1D00000
# An update image is exactly this long, then a CRC. Stock images verify with this polynomial.
IMAGE_BYTES = 0x2000000
CRC_POLYNOMIAL = 0x04C10DB7
def codec_area(core1):
    directory = bytearray(SECTOR)
    directory[:4] = CODEC_MAGIC
    blobs = bytearray()
    def add(path):
        part = open(path, 'rb').read()
        at = SECTOR + len(blobs)
        blobs.extend(part)
        blobs.extend(bytes(-len(blobs) % SECTOR))
        return at, len(part)
    code_at, code_len = add(f'{core1}/code.bin')
    data_at, data_len = add(f'{core1}/data.bin')
    struct.pack_into('<4I', directory, 16 + 16 * CORE1_NUMBER, code_at, code_len, data_at, data_len)
    print(f'programme du cœur 1 : {code_len // 1000} ko de code, {data_len // 1000} ko de données')
    assert SECTOR + len(blobs) <= CODEC_AREA_BYTES, 'programme du cœur 1 au-delà de sa zone'
    return bytes(directory + blobs)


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
# Zones après le code, chacune à son adresse fixe, dans l'ordre : chacune doit finir avant la
# suivante. Le firmware (MINIRUST_CORE1 donné) a notre programme du cœur 1 et nos polices.
# Les zones des images (0x2A0000), des textes (0x1AA0000) et des bobines (0x1F10000) de
# l'origine restent vides.
FONTS = os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', 'firmware', 'fonts')
core1 = os.environ.get('MINIRUST_CORE1')
zones = []
if core1:
    zones = [
        (CODEC_OFFSET, 'programme du cœur 1', codec_area(core1)),
        (FONT_OFFSET, 'police', gzip.open(os.path.join(FONTS, 'ui.bin.gz')).read()),
        (SMALL_FONT_OFFSET, 'petite police', gzip.open(os.path.join(FONTS, 'small.bin.gz')).read()),
    ]
for (offset, name, blob), next_offset in zip(zones, [z[0] for z in zones[1:]] + [IMAGE_BYTES]):
    if len(img) > offset:
        sys.exit(f'{name} : la zone précédente déborde')
    img = img.ljust(offset, b'\0') + blob
    assert len(img) <= next_offset, f'{name} trop gros'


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


assert len(img) <= IMAGE_BYTES, 'image trop grosse'
finish(out)
if core1:
    # The same image serves both models: this name makes the web page pick the 512 MB one.
    shutil.copyfile(out, os.path.join(os.path.dirname(out), 'MINIRUST.IMG'))
print(f'{out}: code {len(code)} octets, data {len(data)}, bss {bss}, contenu {len(img) // 1000} ko')
