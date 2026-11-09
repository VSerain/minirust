#!/usr/bin/env python3
"""Fits peaking filters to the measured response of the stock equalizer.

usage: fit_eq.py BASE.raw EQ1.raw ... > firmware/src/engine/effects/eq_tables.rs
Each file is raw 16-bit stereo: the same white noise played with one preset, BASE having
the equalizer off. Needs numpy and scipy.
"""
import sys
import numpy as np
from scipy.optimize import least_squares

MEASURED_RATE = 44100
RATES = (44100, 48000, 96000)
FILTERS = 5
FRACTION = 24
FFT = 4096
SKIP = 4000
LENGTH = 98304
LOW, HIGH = 30, 20000
STARTS = (60, 250, 1000, 4000, 12000)


def spectrum(path):
    x = np.frombuffer(open(path, 'rb').read(), '<i2').reshape(-1, 2).astype(float)
    first = np.nonzero(x.any(axis=1))[0][0]
    x = x[first + SKIP:first + SKIP + LENGTH, 0]
    window = np.hanning(FFT)
    power = np.zeros(FFT // 2 + 1)
    for at in range(0, len(x) - FFT, FFT // 2):
        power += np.abs(np.fft.rfft(x[at:at + FFT] * window)) ** 2
    return power


def peaking(f0, q, gain_db, rate):
    """Audio EQ Cookbook peaking filter, normalised so that a0 = 1."""
    a = 10 ** (gain_db / 40)
    w = 2 * np.pi * f0 / rate
    alpha = np.sin(w) / (2 * q)
    a0 = 1 + alpha / a
    return np.array([(1 + alpha * a) / a0, -2 * np.cos(w) / a0, (1 - alpha * a) / a0, -2 * np.cos(w) / a0, (1 - alpha / a) / a0])


def response_db(sections, freq, rate):
    z = np.exp(-2j * np.pi * freq / rate)
    total = np.zeros_like(freq)
    for b0, b1, b2, a1, a2 in sections:
        total = total + 20 * np.log10(np.abs((b0 + b1 * z + b2 * z * z) / (1 + a1 * z + a2 * z * z)))
    return total


def fit(freq, target):
    def model(p):
        sections = [peaking(p[3 * i], p[3 * i + 1], p[3 * i + 2], MEASURED_RATE) for i in range(FILTERS)]
        return response_db(sections, freq, MEASURED_RATE) + p[-1]
    start = [v for f in STARTS for v in (f, 1.0, 0.0)] + [float(np.median(target))]
    lower = [v for _ in STARTS for v in (20, 0.2, -18)] + [-20]
    upper = [v for _ in STARTS for v in (21000, 8, 18)] + [6]
    result = least_squares(lambda p: model(p) - target, start, bounds=(lower, upper))
    return result.x, float(np.sqrt(np.mean(result.fun ** 2)))


def main():
    base = spectrum(sys.argv[1])
    bins = np.fft.rfftfreq(FFT, 1 / MEASURED_RATE)
    edges = np.geomspace(LOW, HIGH, 60)
    print('//! Égaliseur : coefficients générés par tools/fit_eq.py, ne pas modifier à la main.')
    print('//! Ils reproduisent la réponse mesurée sur le firmware d\'origine.')
    print(f'pub const FRACTION: u32 = {FRACTION};')
    print(f'pub const SECTIONS: usize = {FILTERS};')
    print('pub type Section = [i32; 5];')
    print('/// Un préréglage : gain de sortie, en 1/256, puis ses filtres.')
    print('pub type Preset = (i32, [Section; SECTIONS]);')
    print()
    tables = {rate: [] for rate in RATES}
    for path in sys.argv[2:]:
        power = spectrum(path)
        freq, target = [], []
        for lo, hi in zip(edges, edges[1:]):
            m = (bins >= lo) & (bins < hi)
            if m.any():
                freq.append(np.sqrt(lo * hi))
                target.append(10 * np.log10(power[m].sum() / base[m].sum()))
        p, error = fit(np.array(freq), np.array(target))
        print(f'{path}: erreur {error:.2f} dB, gain {p[-1]:.1f} dB', file=sys.stderr)
        for rate in RATES:
            sections = []
            for i in range(FILTERS):
                f0 = min(p[3 * i], rate * 0.45)
                c = peaking(f0, p[3 * i + 1], p[3 * i + 2], rate)
                sections.append([int(round(v * (1 << FRACTION))) for v in c])
            tables[rate].append((int(round(10 ** (p[-1] / 20) * 256)), sections))
    for rate in RATES:
        print(f'pub const PRESETS_{rate}: [Preset; {len(tables[rate])}] = [')
        for gain, sections in tables[rate]:
            print(f'    ({gain}, [')
            for s in sections:
                print(f'        {s},')
            print('    ]),')
        print('];')
        print()


main()
