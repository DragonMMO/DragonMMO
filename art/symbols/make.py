"""Draws the symbols on the screen as outlines, and writes them to crates/client/src/symbols.rs.

Run it from the project folder: python art/symbols/make.py [picture.png]
With a file name it also shows all symbols in three sizes, which needs FFmpeg.

A symbol is a list of pieces on a square of 100 units, with x to the right and y down. `solid` turns a piece the
right way round, or the other way for a hole. Pieces may overlap.
"""
import math
import subprocess
import sys

TARGET = "crates/client/src/symbols.rs"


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


def move(cmds, f):
    return [(c, *[v for k in range(0, len(a), 2) for v in f(a[k], a[k + 1])]) for c, *a in cmds]


def turn(cmds, degrees, scale=1, dx=0, dy=0):
    co, si = (f(math.radians(degrees)) * scale for f in (math.cos, math.sin))
    return move(cmds, lambda x, y: (50 + dx + (x - 50) * co - (y - 50) * si, 50 + dy + (x - 50) * si + (y - 50) * co))


def smooth(points):
    """A soft line through all points."""
    out = [("M", *points[0])]
    for i in range(len(points) - 1):
        a, b, c, d = points[max(i - 1, 0)], points[i], points[i + 1], points[min(i + 2, len(points) - 1)]
        out.append(("C", b[0] + (c[0] - a[0]) / 6, b[1] + (c[1] - a[1]) / 6, c[0] - (d[0] - b[0]) / 6, c[1] - (d[1] - b[1]) / 6, *c))
    return out


def claw(p0, p1, p2, p3, thick, thin=1.2):
    """A bent stroke that gets thinner."""
    left, right = [], []
    for i in range(9):
        t, u = i / 8, 1 - i / 8
        x, y = (u**3 * p0[k] + 3 * u * u * t * p1[k] + 3 * u * t * t * p2[k] + t**3 * p3[k] for k in (0, 1))
        dx, dy = (3 * u * u * (p1[k] - p0[k]) + 6 * u * t * (p2[k] - p1[k]) + 3 * t * t * (p3[k] - p2[k]) for k in (0, 1))
        w = (thick + (thin - thick) * t**1.3) / 2 / math.hypot(dx, dy)
        left.append((x - dy * w, y + dx * w))
        right.append((x + dy * w, y - dx * w))
    return solid(smooth(left) + [("L", *right[-1])] + smooth(right[::-1])[1:])


def arc(cx, cy, r, start, end, w, hole=False):
    """A piece of a ring with round ends. Angles in degrees."""
    at = lambda r, a: (cx + r * math.cos(math.radians(a)), cy + r * math.sin(math.radians(a)))
    out = [at(r + w / 2, start + (end - start) * i / 6) for i in range(7)]
    inner = [at(r - w / 2, end + (start - end) * i / 6) for i in range(7)]

    def cap(a, b, angle, way):
        x, y = -math.sin(math.radians(angle)) * w * 0.62 * way, math.cos(math.radians(angle)) * w * 0.62 * way
        return ("C", a[0] + x, a[1] + y, b[0] + x, b[1] + y, *b)

    return solid(smooth(out) + [cap(out[-1], inner[0], end, 1)] + smooth(inner)[1:] + [cap(inner[-1], out[0], start, -1)], hole)


def box(left, top, right, bottom, r, hole=False):
    """A rectangle with round corners."""
    k = r * 0.45
    return solid(path(f"M {left + r} {top} L {right - r} {top} C {right - k} {top} {right} {top + k} {right} {top + r} "
                      f"L {right} {bottom - r} C {right} {bottom - k} {right - k} {bottom} {right - r} {bottom} "
                      f"L {left + r} {bottom} C {left + k} {bottom} {left} {bottom - k} {left} {bottom - r} "
                      f"L {left} {top + r} C {left} {top + k} {left + k} {top} {left + r} {top}"), hole)


def jaws():
    out = []
    upper = [(14, 33, 11, 17), (28, 26.5, 12, 20), (42.5, 23, 11, 15), (57.5, 23, 11, 15), (72, 26.5, 12, 20), (86, 33, 11, 17)]
    lower = [(21, 29, 11, 15), (35.5, 24.5, 11, 15), (50, 23, 12, 18), (64.5, 24.5, 11, 15), (79, 29, 11, 15)]
    for teeth, f in ((upper, lambda x, y: (x, y)), (lower, lambda x, y: (x, 100 - y))):
        gum = path("M 6 44 C 8 20 30 8 50 8 C 70 8 92 20 94 44 C 84 31 68 25 50 25 C 32 25 16 31 6 44")
        out.append(solid(move(gum, f)))
        for x, y, w, h in teeth:
            tip = x + (50 - x) * 0.10
            tooth = [("M", x - w / 2, y), ("Q", x - w * 0.32, y + h * 0.6, tip, y + h), ("Q", x + w * 0.32, y + h * 0.6, x + w / 2, y), ("L", x, y - 5)]
            out.append(solid(move(tooth, f)))
    return out


def dodge():
    """A dragon from above that throws itself aside."""
    half = path("M 50 2 C 52.5 3 54 7 54.5 11 L 58 15 L 55 16.5 C 54 20 54 24 55.5 29 C 63 29 69 25 74 17 L 76 14 L 78 18 "
                "C 88 25 95 37 99 54 C 93 49 87 48 82 51 C 81 57 79 60 77 64 C 73 57 69 54 65 54 C 62 57 60 60 59 64 "
                "C 56 60 55.5 60 55 62 C 54 72 53 80 52 86 L 55 91 L 50 98")
    whole = solid(half + back(move(half, lambda x, y: (100 - x, y)))[1:])
    return [turn(whole, 32, 0.86, 9, -3), claw((21, 44), (16, 52), (15, 62), (18, 73), 7, 3), claw((6, 50), (1.5, 58), (1.5, 67), (4.5, 76), 6.5, 3)]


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


SYMBOLS = [
    ("PLATE", "Behind a key.", [box(0, 0, 100, 100, 20)]),
    ("RING", "The edge of that.", [box(0, 0, 100, 100, 20), box(5, 5, 95, 95, 15.5, hole=True)]),
    ("SHEEP", "", sheep()),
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
    ("DIAMOND", "", [solid(path("M 50 0 L 100 50 50 100 0 50"))]),
    ("SHIELD", "Frame for the heart.", [solid(path("M 50 0 L 96 18 88 63 50 100 12 63 4 18"))]),
    ("HEART", "Health.", [solid(path(
        "M 50 94 C 36 80 0 56 0 31 C 0 4 32 -5 50 17 C 68 -5 100 4 100 31 C 100 56 64 80 50 94"))]),
    ("GLINT", "Light on the heart.", [solid(path("M 12 35 Q 15 9 37 18 Q 22 18 12 35"))]),
    ("BITE", "", jaws()),
    ("DODGE", "", dodge()),
    ("ARROW", "Points up.", [solid([("M", 50, 5), ("L", 83, 83), ("Q", 50, 62, 17, 83)])]),
]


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
    wide, high = len(SYMBOLS) * 180 + 20, sum(sizes) + 14 * (len(sizes) + 1)
    picture = [[behind] * wide for _ in range(high)]
    for i, (_, _, pieces) in enumerate(SYMBOLS):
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
if len(sys.argv) > 1:
    show(sys.argv[1])
