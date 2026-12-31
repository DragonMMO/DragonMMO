"""Run python art/sounds/meal.py <source-folder> <output-folder> with meal.wav and gulp.wav."""

import math
import sys
from pathlib import Path

import edit
from edit import RATE, save, source


def cut(samples, start, end):
    clip = samples[round(start * RATE):round(end * RATE)]
    for j in range(round(0.06 * RATE)):
        clip[j] *= min(1, j / 200)
        clip[-1 - j] *= math.sin(j * math.pi / (0.12 * RATE)) ** 2
    peak = max(map(abs, clip))
    return [s / peak for s in clip]


def layer(clip, sound, delay, gain):
    offset = round(delay * RATE)
    for j, sample in enumerate(sound[:len(clip) - offset]):
        clip[offset + j] += gain * sample


def bites():
    full = source("meal", 42)
    # Follow the jaw impact with the slower, high-passed crunch of a different bite.
    crack = source("meal", 600, 0.76)
    starts = [0.220, 1.856, 3.390]
    for i, start in enumerate(starts):
        clip = cut(full, start, start + 0.43)
        other = starts[i - 1]
        layer(clip, cut(crack, (other + 0.03) / 0.76, (other + 0.28) / 0.76), 0.081, 0.44)
        save(f"dragon/chomp-{i + 1}", clip, 0.108)


def swallows():
    # Let a little breath escape after the throat closes.
    air = cut(source("meal", 95), 6.76, 7.18)
    for i, (start, end, speed) in enumerate([(0.53, 1.20, 0.78), (3.91, 4.51, 0.82)], 1):
        throat = cut(source("gulp", 42, speed), start / speed, end / speed)
        layer(throat, air, 0.32, 0.22)
        save(f"dragon/swallow-{i}", throat, 0.09)


if __name__ == "__main__":
    edit.folder, edit.output = map(Path, sys.argv[1:])
    bites()
    swallows()
