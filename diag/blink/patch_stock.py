#!/usr/bin/env python3
"""Image d'origine patchée : dit par où la vraie boot ROM entre dans le firmware.

usage: patch_stock.py STOCK.IMG OUT.IMG

Remplace les deux points d'entrée possibles de l'origine par le clignotement de light.S :
- celui des données (le chemin que suit l'émulateur), rythme RAPIDE ;
- celui du début du code, rythme LENT.
Tout le reste est l'origine, intacte. Le CRC est recalculé, comme pour nos images.
Clignotement rapide : la puce entre par les données ; lent : par le code ; rien : ni l'un ni
l'autre, ou la broche ne s'allume pas ainsi.
"""
import os, struct, subprocess, sys, tempfile
FAST, SLOW = 2_000_000, 12_000_000
BASE = 0x03050000
here = os.path.dirname(os.path.abspath(__file__))
src, out = sys.argv[1:3]
img = bytearray(open(src, 'rb').read())
code_load, code_exec, code_len, data_load = struct.unpack_from('<4I', img, 0x208)
file_of = lambda load: 0x200 + load - BASE
exec_to_file = lambda address: file_of(code_load) + address - code_exec
data_entry = struct.unpack_from('<I', img, file_of(data_load) + 4)[0] & ~1
code_entry = struct.unpack_from('<I', img, file_of(code_load) + 4)[0] & ~1


def routine(address, delay):
    """light.S assemblé et lié à l'adresse où il va s'exécuter."""
    with tempfile.TemporaryDirectory() as d:
        subprocess.run(['arm-none-eabi-as', f'--defsym=DELAY={delay}', '-o', f'{d}/l.o', f'{here}/light.S'], check=True)
        subprocess.run(['arm-none-eabi-ld', f'-Ttext=0x{address:08X}', '-e', 'light', '-o', f'{d}/l.elf', f'{d}/l.o'], check=True)
        subprocess.run(['arm-none-eabi-objcopy', '-O', 'binary', '-j', '.text', f'{d}/l.elf', f'{d}/l.bin'], check=True)
        return open(f'{d}/l.bin', 'rb').read()


for address, delay in ((data_entry, FAST), (code_entry, SLOW)):
    body = routine(address, delay)
    at = exec_to_file(address)
    img[at:at + len(body)] = body
    print(f'0x{address:08X} (fichier 0x{at:X}) : {len(body)} octets, délai {delay}')
sys.path.insert(0, os.path.join(here, '..', '..', 'tools'))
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
print(out)
