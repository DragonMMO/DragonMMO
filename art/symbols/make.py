"""Draws the symbols on the screen as outlines, and writes them to crates/client/src/symbols.rs, and to the data of creatures and
effects.

Run it from the project folder: python art/symbols/make.py [picture.png]
With a file name it also shows all symbols in three sizes, which needs FFmpeg.

A symbol is a list of pieces on a square of 100 units, with x to the right and y down. `solid` turns a piece the
right way round, or the other way for a hole. Pieces may overlap.
"""
import glob
import math
import os
import re
import subprocess
import sys

TARGET = "crates/client/src/symbols.rs"
DATA = "ontology/data"


def number(v):
    text = f"{v:.1f}"
    return text[:-2] if text.endswith(".0") else text


def flat(cmds, n=14):
    """The outlines as many short lines."""
    subs, cur, p = [], [], (0, 0)
    for c, *a in cmds:
        end = tuple(a[-2:])
        if c == "M":
            if cur:
                subs.append(cur)
            cur = [end]
        elif c == "L":
            cur.append(end)
        else:
            x1, y1, x2, y2 = a[:4] if c == "C" else (
                p[0] + (a[0] - p[0]) * 2 / 3, p[1] + (a[1] - p[1]) * 2 / 3,
                end[0] + (a[0] - end[0]) * 2 / 3, end[1] + (a[1] - end[1]) * 2 / 3)
            for i in range(1, n + 1):
                t, u = i / n, 1 - i / n
                cur.append(tuple(u**3 * p[k] + 3 * u * u * t * (x1, y1)[k] + 3 * u * t * t * (x2, y2)[k] + t**3 * end[k] for k in (0, 1)))
        p = end
    return subs + [cur]


def area(points):
    return sum(a[0] * b[1] - b[0] * a[1] for a, b in zip(points, points[1:] + points[:1])) / 2


def back(cmds):
    """The same outline the other way round."""
    ends = [c[-2:] for c in cmds]
    out = [("M", *ends[-1])]
    for i in range(len(cmds) - 1, 0, -1):
        c, *a = cmds[i]
        bends = {"L": [], "Q": a[:2], "C": a[2:4] + a[:2]}[c]
        out.append((c, *bends, *ends[i - 1]))
    return out


def solid(cmds, hole=False):
    return cmds if (area(flat(cmds)[0]) > 0) != hole else back(cmds)


def path(text):
    """Reads an outline as SVG pictures have it, with M, L, Q and C."""
    words, out, i, long = text.split(), [], 0, {"M": 2, "L": 2, "Q": 4, "C": 6}
    while i < len(words):
        c, i = words[i], i + 1
        while i < len(words) and words[i] not in long:
            out.append((c, *map(float, words[i:i + long[c]])))
            i += long[c]
    return out


def box(left, top, right, bottom, r, hole=False):
    """A rectangle with round corners."""
    k = r * 0.45
    return solid(path(f"M {left + r} {top} L {right - r} {top} C {right - k} {top} {right} {top + k} {right} {top + r} "
                      f"L {right} {bottom - r} C {right} {bottom - k} {right - k} {bottom} {right - r} {bottom} "
                      f"L {left + r} {bottom} C {left + k} {bottom} {left} {bottom - k} {left} {bottom - r} "
                      f"L {left} {top + r} C {left} {top + k} {left + k} {top} {left + r} {top}"), hole)


def circle(r, hole=False):
    k = r * 0.5523
    a, b = 50 - r, 50 + r
    return solid(path(f"M 50 {a} C {50 + k} {a} {b} {50 - k} {b} 50 C {b} {50 + k} {50 + k} {b} 50 {b} "
                      f"C {50 - k} {b} {a} {50 + k} {a} 50 C {a} {50 - k} {50 - k} {a} 50 {a}"), hole)


def arc(outer, inner, middle, wide):
    """A piece of a ring, from `middle` half of `wide` to both sides, in degrees."""
    k = 4 / 3 * math.tan(math.radians(wide) / 4)
    a, b = math.radians(middle - wide / 2), math.radians(middle + wide / 2)
    at = lambda r, t, off: (50 + r * (math.cos(t) - off * math.sin(t)), 50 + r * (math.sin(t) + off * math.cos(t)))
    return solid([("M", *at(outer, a, 0)), ("C", *at(outer, a, k), *at(outer, b, -k), *at(outer, b, 0)),
                  ("L", *at(inner, b, 0)), ("C", *at(inner, b, -k), *at(inner, a, k), *at(inner, a, 0))])


def puffs(x, y, wide, high, count, out):
    """Wool: soft bumps around an ellipse."""
    at = lambda i: (x + wide * math.cos(math.radians(360 * i / count + 200)), y + high * math.sin(math.radians(360 * i / count + 200)))
    points = [at(i) for i in range(count + 1)]
    cmds = [("M", *points[0])]
    for (ax, ay), (bx, by) in zip(points, points[1:]):
        dx, dy = (by - ay) * out, (ax - bx) * out
        cmds.append(("C", ax + dx, ay + dy, bx + dx, by + dy, bx, by))
    return solid(cmds)


def sheep():
    head = path("M 27 27 C 33 33 32 45 26 52 C 21 58 11 63 6 59 C 1 55 4 47 8 41 C 12 34 19 23 27 27")
    legs = [box(x, 55, x + 8.5, y, 3.5) for x, y in ((39, 92), (51, 88), (66, 88), (77.5, 92))]
    return [puffs(60, 42, 29, 20, 9, 0.62), *legs, solid(head)]


def stroke(points, wide):
    """A line that gets thinner from `wide[0]` to `wide[1]`, with a round start and end."""
    left, right = [], []
    for i, (x, y) in enumerate(points):
        (ax, ay), (bx, by) = points[max(i - 1, 0)], points[min(i + 1, len(points) - 1)]
        long = math.hypot(bx - ax, by - ay)
        half = (wide[0] + (wide[1] - wide[0]) * i / (len(points) - 1)) / 2
        dx, dy = -(by - ay) / long * half, (bx - ax) / long * half
        left.append((x + dx, y + dy))
        right.append((x - dx, y - dy))
    around = left + right[::-1]
    middle = lambda a, b: ((a[0] + b[0]) / 2, (a[1] + b[1]) / 2)
    cmds = [("M", *middle(around[-1], around[0]))]
    for a, b in zip(around, around[1:] + around[:1]):
        cmds.append(("Q", *a, *middle(a, b)))
    return solid(cmds)


def deer():
    """Its head from the front, because the horns that bend down and ahead tell it from a sheep."""
    face = path("M 50 97 C 43 97 40 92 39.5 86 C 38 74 33 66 33 55 C 33 46 40 42 50 42 C 60 42 67 46 67 55 C 67 66 62 74 60.5 86 C 60 92 57 97 50 97")
    ear = path("M 35 52 C 27 54 17 51 13 41 C 23 38 33 41 37 47")
    horn = [(44, 45), (41, 32), (33, 20), (20, 16), (9, 24), (5, 38), (8, 52), (16, 60)]
    tips = [[(30, 19), (30, 10), (34, 2)], [(16, 18), (12, 10), (12, 3)]]
    half = [solid(ear), stroke(horn, (10, 5)), *(stroke(tip, (7, 3)) for tip in tips)]
    other = [solid([(c, *(100 - v if i % 2 == 0 else v for i, v in enumerate(a))) for c, *a in cmds]) for cmds in half]
    return [solid(face), *half, *other]


def blood():
    """Two drops, so that nobody takes it for water."""
    drop = lambda x, y, size: solid([(c, *(v * size + (x, y)[i % 2] for i, v in enumerate(a))) for c, *a in path(
        "M 50 0 C 42 26 12 46 12 70 C 12 88 30 100 50 100 C 70 100 88 88 88 70 C 88 46 58 26 50 0")])
    return [drop(2, 22, 0.76), drop(58, 0, 0.42)]


SYMBOLS = [
    ("PLATE", "Behind a key.", [box(0, 0, 100, 100, 20)]),
    ("RING", "The edge of that.", [box(0, 0, 100, 100, 20), box(5, 5, 95, 95, 15.5, hole=True)]),
    ("FLAME", "Element charge.", [solid(path(
        "M 41 95 C 10 84 8 55 25 36 Q 23 52 35 55 C 24 33 56 23 44 1 "
        "C 68 15 69 32 62 48 Q 77 41 76 24 C 102 58 84 89 58 95 "
        "Q 71 81 55 56 Q 54 66 48 69 L 42 58 Q 27 80 41 95"))]),
    ("BOLT", "Stamina.", [solid(path("M 52 4 L 12 58 42 56 31 98 88 35 57 38 76 4"))]),
    ("MEAT", "Food.", [
        solid(path("M 32 61 Q 13 42 43 15 C 75 -9 106 34 78 62 Q 61 78 41 70 L 31 82 "
                   "Q 36 97 20 96 Q 12 95 13 87 Q -1 87 4 74 Q 8 66 19 71")),
        solid(path("M 39 41 Q 53 15 75 28 Q 53 6 39 41"), hole=True)]),
    ("DROP", "Water.", [
        solid(path("M 50 2 C 44 21 14 43 16 66 C 21 107 84 105 84 63 Q 84 45 50 2")),
        solid(path("M 30 53 Q 26 72 47 84 Q 22 72 30 53"), hole=True)]),
    ("DOT", "", [circle(50)]),
    ("AIM", "Where a ball of fire goes.", [arc(50, 42.5, 45 + 90 * i, 56) for i in range(4)]),
    ("LEAD", "Where to aim at something that moves. It fits into that.", [circle(50), circle(34, hole=True)]),
    ("DIAMOND", "", [solid(path("M 50 0 L 100 50 50 100 0 50"))]),
    ("SHIELD", "Frame for the heart.", [solid(path("M 50 0 L 96 18 88 63 50 100 12 63 4 18"))]),
    ("HEART", "Health.", [solid(path(
        "M 50 94 C 36 80 0 56 0 31 C 0 4 32 -5 50 17 C 68 -5 100 4 100 31 C 100 56 64 80 50 94"))]),
    ("GLINT", "Light on the heart.", [solid(path("M 12 35 Q 15 9 37 18 Q 22 18 12 35"))]),
    ("ARROW", "Points up.", [solid([("M", 50, 5), ("L", 83, 83), ("Q", 50, 62, 17, 83)])]),
]


# A herd shows what it is. These go into the files of the creatures, `ontology/data/creatures`, and one without any has a dot.
CREATURES = {"sheep": sheep(), "deer": deer()}
# What is on a dragon and can't be seen there. A meal shows who it was.
EFFECTS = {"Bleeding": blood(), "Mutton": sheep(), "Venison": deer()}


def written(pieces):
    out = ""
    for cmds in pieces:
        last = None
        for c, *a in cmds:
            out += (c if c != last else " ") + " ".join(map(number, a))
            last = c
        out += "Z"
    return out


def cover(pieces, size, fine=6):
    """How much of each pixel is covered."""
    n = size * fine
    edges = [(a[0] * n / 100, a[1] * n / 100, b[0] * n / 100, b[1] * n / 100)
             for cmds in pieces for sub in flat(cmds) for a, b in zip(sub, sub[1:] + sub[:1]) if a[1] != b[1]]
    out = [[0.0] * size for _ in range(size)]
    for row in range(n):
        y, winds = row + 0.5, 0
        hits = sorted((x0 + (x1 - x0) * (y - y0) / (y1 - y0), 1 if y1 > y0 else -1) for x0, y0, x1, y1 in edges if min(y0, y1) <= y < max(y0, y1))
        for (x, way), (after, _) in zip(hits, hits[1:]):
            winds += way
            if winds:
                left, right = max(x, 0) / fine, min(after, n) / fine
                for at in range(int(left), min(int(right) + 1, size)):
                    out[row // fine][at] += max(0, min(right, at + 1) - max(left, at)) / fine
    return out


def show(file, sizes=(160, 48, 30)):
    behind, front = (66, 84, 72), (247, 244, 235)
    everything = [pieces for _, _, pieces in SYMBOLS] + list(CREATURES.values()) + [EFFECTS["Bleeding"]]
    wide, high = len(everything) * 180 + 20, sum(sizes) + 14 * (len(sizes) + 1)
    picture = [[behind] * wide for _ in range(high)]
    for i, pieces in enumerate(everything):
        top = 14
        for size in sizes:
            for y, line in enumerate(cover(pieces, size)):
                for x, share in enumerate(line):
                    picture[top + y][20 + i * 180 + (160 - size) // 2 + x] = tuple(round(b + (f - b) * min(share, 1)) for b, f in zip(behind, front))
            top += size + 14
    raw = bytes(v for line in picture for pixel in line for v in pixel)
    subprocess.run(["ffmpeg", "-loglevel", "error", "-y", "-f", "rawvideo", "-pix_fmt", "rgb24", "-s", f"{wide}x{high}", "-i", "-", "-frames:v", "1", file],
                   input=raw, check=True)


text = "//! The symbols on the screen. `python art/symbols/make.py` writes this file, so change them there.\n\n"
for name, about, pieces in SYMBOLS:
    text += (f"/// {about}\n" if about else "") + f'pub const {name}: &str = "{written(pieces)}";\n'
with open(TARGET, "w", encoding="utf8", newline="\n") as file:
    file.write(text)
subprocess.run(["rustfmt", TARGET], check=True)


def put(path, name, pieces):
    """Writes a symbol into the entry of a data file that begins with `name`."""
    with open(path, encoding="utf8") as file:
        text = file.read()
    text, found = re.subn(rf'("@id": "dragon:{name}"(?:(?!"@id").)*?"symbol": ")[^"]*"', lambda match: f'{match[1]}{written(pieces)}"', text, flags=re.S)
    if found != 1:
        sys.exit(f'{path} needs one line with "symbol": "" in {name}')
    with open(path, "w", encoding="utf8", newline="\n") as file:
        file.write(text)


for name, pieces in CREATURES.items():
    put(os.path.join(DATA, "creatures", f"{name}.jsonld"), f"Creature_{name.capitalize()}", pieces)
for name, pieces in EFFECTS.items():
    files = glob.glob(os.path.join(DATA, "effects", "*.jsonld"))
    put(next(path for path in files if f'"dragon:EffectLook_{name}"' in open(path, encoding="utf8").read()), f"EffectLook_{name}", pieces)
if len(sys.argv) > 1:
    show(sys.argv[1])
