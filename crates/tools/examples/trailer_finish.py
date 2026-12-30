"""Mix the game's sounds against motion logs, then finish the 60 fps trailer.

Run from the game root with Python, numpy, scipy, soundfile and FFmpeg (NVENC + libass).
    python crates/tools/examples/trailer_finish.py target/rushes trailer.mp4
    Add --short for a two-second lookout, no close-ups and an untitled sunset ending.
    Use --play instead for the five-second chase (render shot 9 first).
    Add --1080p for the smaller sharing copy.
"""
import subprocess
import sys
from pathlib import Path

import numpy as np
import soundfile as sf
from scipy.signal import find_peaks

RATE = 48000
ROOT = Path(sys.argv[1]).resolve()
OUTPUT = Path(sys.argv[2]).resolve()
LOGS = [np.genfromtxt(ROOT / f"motion{i}.csv", delimiter=",", skip_header=1) for i in range(9)]
START = np.cumsum([0] + [int(x[-1, 0]) + 1 for x in LOGS]) / 60
END = START[-1] + 3
PLAY = "--play" in sys.argv
SHORT = "--short" in sys.argv or PLAY
HD = "--1080p" in sys.argv
INTRO = 5 if PLAY else 2
SKIP = START[3] - INTRO if SHORT else 0
mix = np.zeros((round(END * RATE), 2))


def play(name, at, db, pan=0, rate=1, *, length=None, offset=0, attack=.015, release=.08):
    sound, sr = sf.read(Path("assets/sounds") / (name + ".flac"), always_2d=True)
    start = round(RATE * at)
    count = min(round((len(sound) / sr - offset) * RATE / rate), len(mix) - start)
    if length is not None:
        count = min(round(length * RATE), count)
    t = np.arange(count) / RATE
    gain = np.sin(np.minimum(1, np.minimum(t / attack, (count / RATE - t) / release)) * np.pi / 2) ** 2
    for channel, side in enumerate((-1, 1)):
        source = sound[:, channel % sound.shape[1]]
        x = np.interp((offset + t * rate) * sr, np.arange(len(source)), source)
        mix[start:start+count, channel] += x * gain * 10**(db/20) * np.sqrt(1 + side*pan)


# Keep the flight cues on their original timeline. Start the island ambience
# afresh so birds and wind continue seamlessly into the takeoff.
play("island/canopy", SKIP, -6, length=11.7-SKIP, release=2.8)
play("island/songbirds", SKIP, -4, length=10.6-SKIP, release=1.6)
play("island/thicket", SKIP, -11, length=10.9-SKIP, offset=4, release=2.3)
play("island/wind", SKIP, -11, length=13.8-SKIP, release=2.7)
play("dragon/breathe-1", SKIP, -10, .42, .91)
if PLAY:
    chase = np.genfromtxt(ROOT / "motion9.csv", delimiter=",", skip_header=1)
    assert chase[-1, 0] + 1 == INTRO * 60
    play("dragon/adjust-2", SKIP+.07, -14, .42, 1.16)
    for actor, gain, rate in [(3, -16, 1.22), (4, -19, 1.44)]:
        track = chase[chase[:, 1] == actor]
        last = -20
        for tick in np.flatnonzero(np.diff(track[:, 10]) > 0) + 1:
            if tick - last < 6 or track[tick, 7] < 1:
                continue
            last = tick
            pan = np.clip(track[tick, 9]*1.25, -.8, .8)
            level = gain + min(0, track[tick, 7]-7)
            play(f"feet/turf-{1+tick%5}", SKIP+tick/60-.04, level, pan, rate)
if SHORT:
    play("island/kite-1", SKIP+.47, -12, -.6)
else:
    play("island/kite-1", 1.46, -12, -.6)
    play("dragon/adjust-1", 2.72, -11, .51, 1.12)
    play("dragon/inhale-2", 3.75, -12, -.08, 1.23)
    play("dragon/young-1", 4.66, -3, -.12, 1.31)
    play("dragon/inhale-1", 5.89, -8, -.21, .92)
    play("dragon/roar-2", 6.85, 1, -.24, .98)
    # Distant reflections from the rocks.
    play("dragon/roar-2", 7.14, -15, .57, .98)
    play("dragon/roar-2", 7.51, -21, -.8, .98)

# Takeoff. Time the paw impacts to planted feet.
run = LOGS[3]
for n, tick in enumerate(np.flatnonzero(np.diff(run[:, 10]) > 0) + 1):
    play(f"feet/turf-{1+n%5}", START[3]+tick/60-.048, -8, (-1)**n*.23, 1.13)
play("feet/leap-2", 10.13, -3, rate=1.08)
play("air/open-2", 9.99, -4, rate=1.08)
play("dragon/effort-2", 10.29, -7, rate=1.14)
play("air/glide", 10.25, -4, length=4.4, offset=2, attack=1.5, release=1.7)
play("air/edge", 12.33, -5, length=6.5, attack=1.3, release=1.5)
play("air/dive", 13.14, 0, length=4.86, offset=3.5, attack=2.1, release=1.12)
play("air/strain-2", 15.48, -4, .24, .91)
play("air/pass-2", 17.13, -4, -.51, .89)
play("island/wind", 16.78, -5, length=7, offset=6, attack=1.1, release=2.1)
play("island/kite-2", 19.92, -14, .58)
play("air/glide", 21.38, -2, offset=1, length=5.1, attack=1, release=1.9)
play("water/lake", 21.47, -6, length=4.82, attack=1.2, release=1.32)
play("air/pass-1", 23.03, -8, .45)
play("air/strain-1", 23.6, -9, -.21, 1.12)
play("air/edge", 24.68, -7, length=6.7, offset=3, attack=1.1, release=2.8)
play("water/surf", 25.17, -10, length=11.7, offset=1, attack=2, release=3.2)
play("island/wind", 27.6, -6, length=9.3, offset=9, attack=1.7, release=3.6)
play("island/gull-3", 29.55, -16, -.72)
play("dragon/young-2", 32.18, -11, .32, 1.07)
play("dragon/young-2", 32.69, -20, -.52, 1.07)

# Peak angular speed places each rush of air. Keep lighter recoveries and
# attenuate the distant family, including as the final camera falls behind.
for shot, data in enumerate(LOGS[3:], 3):
    for actor in np.unique(data[:, 1]).astype(int):
        track = data[data[:, 1] == actor]
        speed = np.gradient(track[:, 5]) * 60
        for kind, direction, level, peak in [("stroke", -1, -4, .33), ("recover", 1, -13, .28)]:
            beats, _ = find_peaks(direction*speed, height=.85, distance=23, prominence=.6)
            for n, tick in enumerate(beats):
                if shot == 3 and tick < 73:
                    continue
                distance, pan = track[tick, 8:10]
                rate = [.91, .94, 1.08, 1.12, 1.18][actor]
                volume = level - 18*np.log10(max(1, distance/16)) + min(0, abs(speed[tick])-4)
                at = START[shot]+tick/60-peak/rate + max(0, distance-15)/343
                play(f"air/{kind}-{1+(n+actor+shot)%4}", at, volume, np.clip(pan*1.7,-.85,.85), rate)

# Leave transient headroom for AAC.
mix = mix[round(SKIP * RATE):]
if SHORT:
    mix = mix[:round((START[-1] - SKIP) * RATE)]
    fade = np.linspace(1, 0, round(1.8 * RATE))
    mix[-len(fade):] *= np.sin(fade[:, None] * np.pi / 2) ** 2
mix *= .84 / np.max(np.abs(mix))
audio = "play.wav" if PLAY else "short.wav" if SHORT else "mix.wav"
sf.write(ROOT/audio, mix, RATE, subtype="PCM_24")


# A winged crest and tracked lettering, laid out at half UHD resolution.
TITLE = r"""[Script Info]
ScriptType: v4.00+
PlayResX: 1920
PlayResY: 1080
YCbCr Matrix: TV.709
ScaledBorderAndShadow: yes

[V4+ Styles]
Format: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding
Style: Name,Palatino Linotype,164,&H00DDF2FF,&H000000FF,&H00000000,&H00000000,0,0,0,0,100,100,27,0,1,0,0,5,0,0,0,1
Style: Small,Century Gothic,42,&H0089C9EA,&H000000FF,&H00000000,&H00000000,0,0,0,0,100,100,21,0,1,0,0,5,0,0,0,1
Style: Gold,Arial,40,&H0089C9EA,&H000000FF,&H00000000,&H00000000,0,0,0,0,100,100,0,0,1,0,0,7,0,0,0,1

[Events]
Format: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text
Dialogue: 0,0:00:33.25,0:00:36.96,Name,,0,0,0,,{\pos(973,548)\fad(850,700)}DRAGON
Dialogue: 0,0:00:33.56,0:00:36.96,Small,,0,0,0,,{\pos(970,659)\fad(720,700)}MMO
Dialogue: 0,0:00:33.56,0:00:36.96,Gold,,0,0,0,,{\pos(0,0)\fad(720,700)\p1}m 615 659 l 839 657 845 659 839 661 615 659 m 1305 659 l 1081 657 1075 659 1081 661 1305 659
Dialogue: 0,0:00:33.10,0:00:36.96,Gold,,0,0,0,,{\pos(0,0)\fad(820,700)\p1}m 960 369 l 968 398 960 441 952 398 960 369 m 949 398 b 913 356 869 356 790 338 b 821 352 846 362 864 385 b 862 369 887 367 905 392 b 901 378 926 386 942 414 l 918 383 949 408 m 971 398 b 1007 356 1051 356 1130 338 b 1099 352 1074 362 1056 385 b 1058 369 1033 367 1015 392 b 1019 378 994 386 978 414 l 1002 383 971 408
"""
(ROOT/"title.ass").write_text(TITLE, encoding="utf-8")
shots = [9, *range(3, 9)] if PLAY else range(9)
playlist = "play.txt" if PLAY else "shots.txt"
(ROOT/playlist).write_text("".join(f"file 'shot{i}.mp4'\n" for i in shots))
if "--mix-only" not in sys.argv:
    OUTPUT.parent.mkdir(parents=True, exist_ok=True)
    filters = ""
    if SHORT and not PLAY:
        filters += f"select='lt(n,{INTRO*60})+gte(n,{round(START[3]*60)})',setpts=N/(60*TB),"
    if HD:
        filters += "scale=1920:1080:flags=lanczos,"
    filters += f"eq=saturation=0.96:gamma=1.025,fade=out:st={START[-1]-SKIP-1.37:.2f}:d=1.35"
    if not SHORT:
        filters += ",tpad=stop_duration=3,ass=title.ass"
    subprocess.run([
        "ffmpeg", "-y", "-v", "warning", "-f", "concat", "-safe", "0", "-i", playlist, "-i", audio,
        "-vf", filters,
        "-c:v", "h264_nvenc", "-preset", "p6", "-tune", "hq", "-rc", "vbr", "-cq", "18" if HD else "17", "-b:v", "0",
        "-maxrate", "19M" if HD else "110M", "-bufsize", "24M" if HD else "220M", "-g", "120", "-spatial-aq", "1",
        "-pix_fmt", "yuv420p", "-color_primaries", "bt709", "-color_trc", "bt709", "-colorspace", "bt709",
        "-c:a", "aac", "-b:a", "320k", "-movflags", "+faststart", "-metadata", "title=DragonMMO | First Flight",
        str(OUTPUT)
    ], cwd=ROOT, check=True)

