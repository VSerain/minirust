#!/usr/bin/env python3
"""Lance un firmware compilé sur un lecteur qui tourne, par le port série USB, sans flasher.

Le lecteur doit faire tourner la version `etapes` (sa console sait `charger`). Le nouveau
code et ses données sont envoyés, vérifiés (CRC-32), puis remplacent ceux qui tournent ;
le nouveau firmware redémarre comme à l'allumage. Rien n'est écrit en flash : éteindre puis
rallumer le lecteur ramène le firmware flashé. Les images, polices et textes viennent
toujours de la flash : un changement de ressources demande un vrai flash.

    tools/usb_load.py                     # firmware/target/etapes/... par défaut
    tools/usb_load.py ELF --port /dev/ttyACM0
    tools/usb_load.py --payload FICHIER   # écrit la commande et les octets, sans envoyer
"""
import argparse
import os
import select
import subprocess
import sys
import tempfile
import termios
import time
import tty
import zlib

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
DEFAULT_ELF = os.path.join(ROOT, 'firmware/target/etapes/thumbv7m-none-eabi/release/minirust-firmware')
CODE_ADDRESS, DATA_ADDRESS = 0x03050000, 0x03004000
CHUNK = 512
REPLY_TIMEOUT = 5.0
RETURN_TIMEOUT = 20.0
SHOW_AFTER = 4.0
DRAIN = 1.0


def section(elf, name):
    """Adresse et contenu d'une section, complétés à un multiple de 4 octets."""
    out = subprocess.run(['arm-none-eabi-readelf', '-S', '-W', elf], capture_output=True, text=True, check=True).stdout
    for line in out.splitlines():
        fields = line.replace('[ ', '[').split()
        if len(fields) > 3 and fields[1] == name:
            address = int(fields[3], 16)
            break
    else:
        sys.exit(f'section {name} absente de {elf}')
    with tempfile.NamedTemporaryFile() as tmp:
        subprocess.run(['arm-none-eabi-objcopy', '-O', 'binary', '-j', name, elf, tmp.name], check=True)
        data = open(tmp.name, 'rb').read()
    return address, data + b'\0' * (-len(data) % 4)


def payload(elf):
    code_address, code = section(elf, '.text')
    data_address, data = section(elf, '.data')
    if (code_address, data_address) != (CODE_ADDRESS, DATA_ADDRESS):
        sys.exit(f'adresses inattendues : code {code_address:#x}, données {data_address:#x}')
    blob = code + data
    return f'charger {len(code)} {len(data)} {zlib.crc32(blob)}', blob


def open_port(path):
    fd = os.open(path, os.O_RDWR | os.O_NOCTTY)
    tty.setraw(fd)
    attrs = termios.tcgetattr(fd)
    attrs[3] &= ~termios.ECHO
    termios.tcsetattr(fd, termios.TCSANOW, attrs)
    return fd


def read_until(fd, wanted, timeout):
    """Lit des lignes jusqu'à en voir une qui commence par l'un des `wanted`."""
    buffer, end = b'', time.time() + timeout
    while time.time() < end:
        ready, _, _ = select.select([fd], [], [], 0.1)
        if not ready:
            continue
        buffer += os.read(fd, 4096)
        while b'\n' in buffer:
            line, buffer = buffer.split(b'\n', 1)
            text = line.decode('utf-8', 'replace').strip()
            if not text.startswith('= '):
                print('  ', text)
            else:
                print('  lecteur :', text[2:])
                if text[2:].startswith(wanted):
                    return text[2:]
    sys.exit(f'pas de réponse « {" / ".join(wanted)} »')


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument('elf', nargs='?', default=DEFAULT_ELF)
    parser.add_argument('--port', default='/dev/ttyACM0')
    parser.add_argument('--payload', help="écrit la commande dans FICHIER.txt et les octets dans FICHIER.bin")
    args = parser.parse_args()
    command, blob = payload(args.elf)
    print(f'{os.path.relpath(args.elf)} : {command}')
    if args.payload:
        open(args.payload + '.txt', 'w').write(command + '\n')
        open(args.payload + '.bin', 'wb').write(blob)
        return
    fd = open_port(args.port)
    # Ce qui attendait déjà (relevés) part d'abord : on le laisse passer avant la commande.
    end = time.time() + DRAIN
    while time.time() < end:
        if select.select([fd], [], [], 0.1)[0]:
            sys.stdout.write(os.read(fd, 4096).decode('utf-8', 'replace'))
            end = max(end, time.time() + 0.3)
    os.write(fd, command.encode() + b'\r\n')
    read_until(fd, ('pret', 'charger'), REPLY_TIMEOUT)
    started = time.time()
    for at in range(0, len(blob), CHUNK):
        os.write(fd, blob[at:at + CHUNK])
    print(f'  envoyé {len(blob)} octets en {time.time() - started:.1f} s')
    read_until(fd, ('crc ok', 'crc faux', 'recu'), REPLY_TIMEOUT)
    os.close(fd)
    # Le lecteur redémarre : le port disparaît puis revient.
    end = time.time() + RETURN_TIMEOUT
    time.sleep(1)
    while not os.path.exists(args.port):
        if time.time() > end:
            sys.exit('le port série n’est pas revenu')
        time.sleep(0.2)
    time.sleep(0.5)
    print('  nouveau firmware en route, premières lignes :')
    fd = open_port(args.port)
    end = time.time() + SHOW_AFTER
    while time.time() < end:
        ready, _, _ = select.select([fd], [], [], 0.2)
        if ready:
            sys.stdout.write(os.read(fd, 4096).decode('utf-8', 'replace'))
    os.close(fd)


if __name__ == '__main__':
    main()
