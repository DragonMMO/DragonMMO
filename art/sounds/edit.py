"""Cut the original 48 kHz Sound takes into the game's 32 kHz mono FLACs."""

import array
import math
import subprocess
import sys
from pathlib import Path

RATE = 32000


def source(name, highpass, speed=1):
    filters = f"asetrate={round(48000 * speed)},highpass=f={highpass}"
    args = ["ffmpeg", "-v", "error", "-i", folder / (name + ".wav"), "-af", filters,
            "-ac", "1", "-ar", str(RATE), "-f", "f32le", "-"]
    samples = array.array("f", subprocess.check_output(args))
    if sys.byteorder == "big":
        samples.byteswap()
    return samples


def save(name, samples, target):
    """Match RMS levels while leaving enough headroom for sharp impacts."""
    rms = math.sqrt(sum(x * x for x in samples) / len(samples))
    gain = min(target / rms, 0.84 / max(map(abs, samples)))
    pcm = array.array("h", (round(x * gain * 32767) for x in samples))
    if sys.byteorder == "big":
        pcm.byteswap()
    path = output / (name + ".flac")
    path.parent.mkdir(parents=True, exist_ok=True)
    args = ["ffmpeg", "-v", "error", "-n", "-f", "s16le", "-ar", str(RATE),
            "-ac", "1", "-i", "-", "-compression_level", "10", path]
    subprocess.run(args, input=pcm.tobytes(), check=True)


def shots(take, name, ranges, target, highpass, fade=0.05):
    full = source(take, highpass)
    for i, (start, end) in enumerate(ranges, 1):
        clip = full[round(start * RATE):round(end * RATE)]
        for j in range(round(fade * RATE)):
            clip[j] *= min(1, j / 160)
            clip[-1 - j] *= math.sin(j * math.pi / 2 / (fade * RATE)) ** 2
        save(f"{name}-{i}" if len(ranges) > 1 else name, clip, target)


def cross(a, b, n):
    """Equal power crossfade from the tail of a to the head of b."""
    return [x * math.cos(j * math.pi / 2 / n) + y * math.sin(j * math.pi / 2 / n)
            for j, (x, y) in enumerate(zip(a[-n:], b[:n]))]


def loop(name, samples, n, target):
    save(name, list(samples[n:-n]) + cross(samples, samples, n), target)


if __name__ == "__main__":
    if len(sys.argv) != 3:
        sys.exit("Run python edit.py <source-folder> <output-folder>")
    folder, output = map(Path, sys.argv[1:])
    # The calls of an animal belong into its own folder, assets/creatures/<name>, and all others into assets/sounds.
    shots("sheep", "sheep/bleat", [(0.254, 1.06), (3.45, 4.32), (6.05, 6.76), (7.78, 8.9)], 0.075, 145)
    shots("lamb", "sheep/lamb", [(1.24, 2.53), (4.48, 5.63)], 0.065, 230)
    steps = [(0.22, 0.53), (1.69, 1.99), (3.66, 3.98), (4.36, 4.67), (5.11, 5.43)]
    shots("hooves", "hoofed/hoof", steps, 0.070, 85)
    shots("graze", "hoofed/graze", [(0.24, 0.63), (3.27, 3.77)], 0.065, 120)
    shots("ignite", "dragon/ignite-1", [(0.375, 1.42)], 0.104, 38, 0.48)
    shots("flame", "dragon/ignite-2", [(0.401, 1.28)], 0.104, 38, 0.49)
    a = source("flame", 38)[RATE:7 * RATE]
    b = source("flame", 38, 0.913)[round(RATE * 1.65):round(RATE * 7.6)]
    n = round(RATE * 0.69)
    loop("dragon/jet", list(a[:-n]) + cross(a, b, n) + list(b[n:]), n, 0.089)
    loop("dragon/embers", source("embers", 80)[RATE // 5:-RATE // 4], RATE, 0.061)
