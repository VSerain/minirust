#!/usr/bin/env python3
"""Image d'origine dont le module 0 est remplacé par le clignotement : cherche ce qui, dans
notre format, empêche la vraie boot ROM de lancer le code.

usage: transplant.py STOCK.IMG OUT.IMG [--two-modules]

Avec --two-modules, la table ne garde que deux modules, comme nos images : le module 1
devient 16 octets nuls de code et de données, les entrées 2 à 90 sont effacées. L'en-tête et
le reste du contenu restent ceux de l'origine.

Avec --our-header en plus, la table des sections de l'en-tête (0x50 à 0x1F8) devient celle
que pack_firmware.py écrit pour une image sans contenu de l'origine : longueur du firmware
égale à la fin des deux modules, autres sections vides, taille arrondie à 4 Ko.
Avec --our-length, seule la longueur du firmware (0x70) prend cette valeur.
Avec --chain, cette longueur, et les sections suivantes recalées juste derrière avec leurs
longueurs d'origine (leur contenu n'est pas déplacé : seul l'en-tête change).
Avec --zero=DEBUT:FIN (hexadécimal, répétable), cette zone du fichier est mise à zéro.

L'en-tête, la table des 91 modules et leurs contenus restent ceux de l'origine. Seul le
module 0 change : à sa place dans le fichier, notre code (paire pile/entrée au début, puis
light.S), et à la place de ses données, notre paire pile/entrée ; longueurs ajustées.
Il clignote : notre code et nos longueurs vont, c'est la disposition de notre image qui
gêne. Rien : la cause est dans le module 0 lui-même (longueurs, pile, entrée).
"""
import os, struct, subprocess, sys, tempfile
BASE, CODE_EXEC, STACK_TOP, DELAY = 0x03050000, 0x03050000, 0x0307A000, 2_000_000
here = os.path.dirname(os.path.abspath(__file__))
src, out = sys.argv[1:3]
two = '--two-modules' in sys.argv
our_header = '--our-header' in sys.argv
our_length = '--our-length' in sys.argv
chain = '--chain' in sys.argv
zero = [a.split('=')[1] for a in sys.argv if a.startswith('--zero=')]
img = bytearray(open(src, 'rb').read())
code_load, code_exec, code_len, data_load, data_exec, data_len, bss_exec, bss_len = struct.unpack_from('<8I', img, 0x208)
file_of = lambda load: 0x200 + load - BASE
with tempfile.TemporaryDirectory() as d:
    subprocess.run(['arm-none-eabi-as', f'--defsym=DELAY={DELAY}', '-o', f'{d}/l.o', f'{here}/light.S'], check=True)
    subprocess.run(['arm-none-eabi-ld', f'-Ttext=0x{CODE_EXEC + 8:08X}', '-e', 'light', '-o', f'{d}/l.elf', f'{d}/l.o'], check=True)
    subprocess.run(['arm-none-eabi-objcopy', '-O', 'binary', '-j', '.text', f'{d}/l.elf', f'{d}/l.bin'], check=True)
    body = open(f'{d}/l.bin', 'rb').read()
entry = struct.pack('<II', STACK_TOP, CODE_EXEC + 8 + 1)
code = entry + body
code += bytes(-len(code) % 16)
data = entry + bytes(8)
assert len(code) <= code_len and len(data) <= data_len
img[file_of(code_load):file_of(code_load) + len(code)] = code
img[file_of(data_load):file_of(data_load) + len(data)] = data
struct.pack_into('<8I', img, 0x208, code_load, code_exec, len(code), data_load, data_exec, len(data), data_exec + len(data), 16)
if two:
    filler = data_load + len(data)
    img[file_of(filler):file_of(filler) + 32] = bytes(32)
    struct.pack_into('<I', img, 0x204, 2)
    struct.pack_into('<8I', img, 0x228, filler, 0x0307A000, 16, filler + 16, 0x0301E000, 16, 0x0301E010, 0)
    img[0x248:0x208 + 91 * 32] = bytes(89 * 32)
if our_header:
    firmware = data_load + len(data) + 32 - BASE
    after = 0x200 + firmware
    img[0x50:0x1F8] = bytes(0x1F8 - 0x50)
    struct.pack_into('<9I', img, 0x50, 4, 0x200, 0, 0x200, 0, 0x200, 0, 0x200, firmware)
    struct.pack_into('<5I', img, 0x74, 2, after, 0, after, 0)
    struct.pack_into('<3I', img, 0xC8, 1, after, 0)
    struct.pack_into('<3I', img, 0xF4, 1, after, 0)
    struct.pack_into('<3I', img, 0x148, 1, after, 0)
    struct.pack_into('<I', img, 0x19C, 1)
    struct.pack_into('<I', img, 0x1F4, (after + 0xFFF) // 0x1000 * 0x1000)
if our_length:
    # Seule la longueur du firmware (0x70) prend notre valeur ; les sections suivantes gardent
    # leurs offsets et longueurs d'origine.
    struct.pack_into('<I', img, 0x70, data_load + len(data) + 32 - BASE)
if chain:
    # Notre longueur, et les sections suivantes recalées juste derrière, chacune avec sa
    # longueur d'origine : la chaîne offset + longueur = offset suivant reste vraie.
    at = 0x200 + data_load + len(data) + 32 - BASE
    struct.pack_into('<I', img, 0x70, at - 0x200)
    for slot in (0x78, 0x80, 0xCC, 0xF8, 0x14C):
        length = struct.unpack_from('<I', img, slot + 4)[0]
        struct.pack_into('<I', img, slot, at)
        at += length
    struct.pack_into('<I', img, 0x1F4, (at + 0xFFF) // 0x1000 * 0x1000)
for span in zero:
    # --zero=DEBUT:FIN (offsets du fichier, en hexadécimal) : contenu de l'origine effacé.
    start, end = (int(x, 16) for x in span.split(':'))
    img[start:end] = bytes(end - start)
P = 0x04C10DB7
table = []
for byte in range(256):
    v = byte << 24
    for _ in range(8):
        v = ((v << 1) ^ P if v & 0x80000000 else v << 1) & 0xFFFFFFFF
    table.append(v)
crc = 0
for b in img[:0x2000000]:
    crc = ((crc << 8) & 0xFFFFFFFF) ^ table[((crc >> 24) ^ b) & 255]
struct.pack_into('<I', img, 0x2000000, crc)
open(out, 'wb').write(img)
print(f'{out} : module 0 = code {len(code)} octets, données {len(data)}')
