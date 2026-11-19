#!/usr/bin/env python3
"""Capture l'écran du lecteur par le port série USB (version `etapes`) et l'enregistre en PNG.

L'écran ne se relit pas : le lecteur redessine l'écran en cours bande par bande dans un
tampon et l'envoie (`ui::render::capture`). Seuls les écrans passés sur le moteur de rendu
savent le faire ; les autres répondent qu'ils ne sont pas encore portés.

    tools/capture.py ecran.png [--port /dev/ttyACM0]
    tools/capture.py volume.png --avant "touche plus" --attente 0.8   # ouvre puis capture
"""
import argparse
import os
import select
import struct
import sys
import time
import tty
import zlib

TIMEOUT = 10.0


def png(path, width, height, pixels):
    """Écrit des pixels RGB565 petit-boutistes en PNG 8 bits par composante."""
    rows = bytearray()
    for y in range(height):
        rows.append(0)
        for x in range(width):
            value = pixels[y * width + x]
            r, g, b = value >> 11 & 0x1F, value >> 5 & 0x3F, value & 0x1F
            rows += bytes((r << 3 | r >> 2, g << 2 | g >> 4, b << 3 | b >> 2))

    def chunk(kind, data):
        return struct.pack('>I', len(data)) + kind + data + struct.pack('>I', zlib.crc32(kind + data))

    header = struct.pack('>IIBBBBB', width, height, 8, 2, 0, 0, 0)
    with open(path, 'wb') as out:
        out.write(b'\x89PNG\r\n\x1a\n' + chunk(b'IHDR', header) + chunk(b'IDAT', zlib.compress(bytes(rows))) + chunk(b'IEND', b''))


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument('out')
    parser.add_argument('--port', default='/dev/ttyACM0')
    parser.add_argument('--avant', action='append', default=[], help='commande envoyée avant la capture (répétable)')
    parser.add_argument('--attente', type=float, default=0.8, help='secondes après chaque commande --avant')
    args = parser.parse_args()
    fd = os.open(args.port, os.O_RDWR | os.O_NOCTTY)
    tty.setraw(fd)
    # Ce qui attendait déjà (relevés) part d'abord.
    end = time.time() + 0.5
    while time.time() < end:
        if select.select([fd], [], [], 0.1)[0]:
            os.read(fd, 4096)
    for command in args.avant:
        os.write(fd, command.encode() + b'\r\n')
        end = time.time() + args.attente
        while time.time() < end:
            if select.select([fd], [], [], 0.05)[0]:
                os.read(fd, 4096)
    os.write(fd, b'capture\r\n')
    buffer, end = b'', time.time() + TIMEOUT
    size = None
    while time.time() < end:
        if select.select([fd], [], [], 0.1)[0]:
            buffer += os.read(fd, 65536)
        if size is None:
            for marker in (b'= capture :', b'= capture '):
                at = buffer.find(marker)
                if at < 0:
                    continue
                line_end = buffer.find(b'\r\n', at)
                if line_end < 0:
                    break
                line = buffer[at:line_end].decode('utf-8', 'replace')
                if marker == b'= capture :':
                    sys.exit(line[2:])
                width, height = map(int, line.split()[2:4])
                size = (width, height)
                buffer = buffer[line_end + 2:]
                break
        elif len(buffer) >= size[0] * size[1] * 2:
            break
    if size is None or len(buffer) < size[0] * size[1] * 2:
        sys.exit(f'capture incomplète : {len(buffer)} octets reçus')
    width, height = size
    pixels = struct.unpack(f'<{width * height}H', buffer[:width * height * 2])
    png(args.out, width, height, pixels)
    print(f'{args.out} : {width}×{height}')


if __name__ == '__main__':
    main()
