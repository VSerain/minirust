#!/usr/bin/env python3
"""Generates the custom equalizer tables from the model measured on the stock firmware.

usage: custom_eq.py > firmware/src/engine/effects/custom_eq_tables.rs

Measured with white noise, one band at a time at +10 dB, then -10, +5 and a mix: each band is
an Audio EQ Cookbook peaking filter with Q = 1/sqrt(2), the bands add up, and the output is
always scaled by 3/8 (-8.52 dB), even when every band is at 0. The fit leaves 0.15 dB rms,
the noise of the measurement. The 300 and 3K bands are centred near 314 and 3148 Hz.
"""
import math

RATES = (44100, 48000, 96000)
CENTERS = (100, 314, 1000, 3148, 10000)
Q = 1 / math.sqrt(2)
MAX_DB = 10
FRACTION = 24


def peaking(f0, gain_db, rate):
    a = 10 ** (gain_db / 40)
    w = 2 * math.pi * f0 / rate
    alpha = math.sin(w) / (2 * Q)
    a0 = 1 + alpha / a
    return [(1 + alpha * a) / a0, -2 * math.cos(w) / a0, (1 - alpha * a) / a0, -2 * math.cos(w) / a0, (1 - alpha / a) / a0]


def main():
    one = 1 << FRACTION
    print('//! Égaliseur personnalisé : coefficients générés par tools/custom_eq.py, ne pas modifier à la main.')
    print('//! Une bande par ligne, un filtre par pas de 1 dB, de -10 à +10 dB.')
    print('use super::eq_tables::Section;')
    print()
    print(f'pub const STEPS: usize = {2 * MAX_DB + 1};')
    print(f'pub const MAX_DB: i8 = {MAX_DB};')
    print('pub const BANDS: usize = 5;')
    print('/// Gain de sortie, en 1/256 : 3/8, mesuré sur le firmware d\'origine.')
    print('pub const GAIN: i32 = 96;')
    print('pub type Table = [[Section; STEPS]; BANDS];')
    for rate in RATES:
        print()
        print(f'pub const CUSTOM_{rate}: Table = [')
        for f0 in CENTERS:
            print('    [')
            for db in range(-MAX_DB, MAX_DB + 1):
                c = [round(v * one) for v in peaking(f0, db, rate)]
                print(f'        [{", ".join(str(v) for v in c)}],')
            print('    ],')
        print('];')


main()
