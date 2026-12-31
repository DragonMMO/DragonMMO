"""Cut a 48 kHz Sound reel into the copperfin trout cues. Requires numpy, scipy and soundfile."""
from pathlib import Path
import sys

import numpy as np
import soundfile as sf
from scipy.signal import butter, resample_poly, sosfilt

RATE = 32000


def cut(start, end, low, high, speed=1., attack=.006, release=.07):
    samples = reel[round(start * 48000):round(end * 48000)]
    x = resample_poly(samples, RATE, round(48000 * speed))
    x = sosfilt(butter(3, [low, high], 'bandpass', fs=RATE, output='sos'), x)
    t = np.arange(len(x)) / RATE
    x *= np.sin(np.clip(np.minimum(t / attack, (t[-1] - t) / release), 0, 1) * np.pi / 2) ** 2
    return x / np.max(abs(x))


def save(name, *layers):
    samples = np.zeros(max(round(delay * RATE) + len(x) for delay, gain, x in layers))
    for delay, gain, x in layers:
        offset = round(delay * RATE)
        samples[offset:offset + len(x)] += gain * x
    samples = np.tanh(samples * 1.7)
    path = folder / (name + '.flac')
    with path.open('xb') as out:
        sf.write(out, samples * (.82 / np.max(abs(samples))), RATE, format='FLAC', subtype='PCM_16')


if __name__ == '__main__':
    if len(sys.argv) != 3:
        sys.exit('Run python trout.py trout.wav output-folder')
    reel, rate = sf.read(sys.argv[1], always_2d=True)
    if rate != 48000:
        sys.exit('Expected 48 kHz')
    reel = reel.mean(axis=1)
    folder = Path(sys.argv[2]) / 'trout'
    folder.mkdir(parents=True, exist_ok=True)

    # Let the soft pressure pulse lead each flick. Keep the bubbles far below it.
    wake, hz = sf.read(Path(__file__).resolve().parents[2] / 'assets/sounds/water/wake.flac', always_2d=True)
    wake = sosfilt(butter(3, [80, 1500], 'bandpass', fs=hz, output='sos'), wake.mean(axis=1))
    for i, (a, b) in enumerate([(.19, .68), (1.75, 2.2), (2.8, 3.38)], 1):
        rush = wake[i * RATE:i * RATE + 11000] * np.hanning(11000) ** 1.3
        save(f'swish-{i}', (0, .87, rush / np.max(abs(rush))), (0, .41, cut(a, b, 55, 310, 1.24, .09, .17)),
             (.026, .046, cut(a, b, 300, 1650, 1.36, .12, .12)))
    save('rise-1', (0, 1, cut(3.15, 3.8, 110, 8700, 1.12)))
    save('rise-2', (0, 1, cut(5.26, 5.63, 130, 7400)), (.08, .4, cut(.41, .88, 195, 8100, 1.3)))
    # A tail slap with a short fan of spray, then a deeper plunge with a longer trail of drops.
    save('launch-1', (0, .58, cut(7.37, 7.89, 85, 13000, .93)), (.016, .74, cut(11.73, 12.09, 55, 3400, .82)))
    save('launch-2', (0, .57, cut(9.28, 9.97, 95, 13000)), (.01, .75, cut(14.72, 15.03, 60, 3900, .9)))
    save('plunge-1', (0, .85, cut(11.72, 12.95, 52, 13000, 1.11)), (0, .8, cut(11.88, 12.28, 48, 1200, .95)))
    save('plunge-2', (0, .86, cut(14.70, 16.19, 52, 13000, 1.16)), (0, .8, cut(14.85, 15.26, 48, 1200, .92)))

    save('launch-3', (0, .62, cut(7.385, 7.88, 90, 12000, 1.14)), (.03, .82, cut(14.83, 15.36, 75, 4900, 1.19)))
    save('plunge-3', (0, 1, cut(11.91, 12.83, 52, 9800, .96)), (.025, .7, cut(14.83, 15.94, 80, 8200, 1.21)))
