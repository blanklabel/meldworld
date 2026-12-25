#!/usr/bin/env python3
"""Write the menus' lettering as a TrueType file: `assets/fonts/MeldPixel.ttf`.

    python3 client/scripts/make_menu_font.py

Each glyph is nine rows, seven above the line and two below. Ten pixels to the em, so text is
crisp at sizes 10, 15, 20 and 30 (`glass::pixel_size`).
"""
import pathlib
import struct

OUT = pathlib.Path(__file__).resolve().parents[1] / "crates/meld-client/assets/fonts/MeldPixel.ttf"
PX = 100

ART = r"""
A .###. #...# #...# ##### #...# #...# #...#
B ####. #...# #...# ####. #...# #...# ####.
C .###. #...# #.... #.... #.... #...# .###.
D ####. #...# #...# #...# #...# #...# ####.
E ##### #.... #.... ####. #.... #.... #####
F ##### #.... #.... ####. #.... #.... #....
G .###. #...# #.... #.### #...# #...# .###.
H #...# #...# #...# ##### #...# #...# #...#
I ### .#. .#. .#. .#. .#. ###
J ..### ...#. ...#. ...#. ...#. #..#. .##..
K #...# #..#. #.#.. ##... #.#.. #..#. #...#
L #... #... #... #... #... #... ####
M #...# ##.## #.#.# #.#.# #...# #...# #...#
N #...# ##..# #.#.# #..## #...# #...# #...#
O .###. #...# #...# #...# #...# #...# .###.
P ####. #...# #...# ####. #.... #.... #....
Q .###. #...# #...# #...# #.#.# #..#. .##.#
R ####. #...# #...# ####. #.#.. #..#. #...#
S .#### #.... #.... .###. ....# ....# ####.
T ##### ..#.. ..#.. ..#.. ..#.. ..#.. ..#..
U #...# #...# #...# #...# #...# #...# .###.
V #...# #...# #...# #...# #...# .#.#. ..#..
W #...# #...# #...# #.#.# #.#.# ##.## #...#
X #...# #...# .#.#. ..#.. .#.#. #...# #...#
Y #...# #...# .#.#. ..#.. ..#.. ..#.. ..#..
Z ##### ....# ...#. ..#.. .#... #.... #####
a .... .... .##. ...# .### #..# .###
b #... #... ###. #..# #..# #..# ###.
c ... ... .## #.. #.. #.. .##
d ...# ...# .### #..# #..# #..# .###
e .... .... .##. #..# #### #... .###
f .## #.. ##. #.. #.. #.. #..
g .... .... .### #..# #..# #..# .### ...# .##.
h #... #... ###. #..# #..# #..# #..#
i # . # # # # #
j .# .. .# .# .# .# .# .# #.
k #... #... #..# #.#. ##.. #.#. #..#
l #. #. #. #. #. #. .#
m ..... ..... ####. #.#.# #.#.# #.#.# #.#.#
n .... .... ###. #..# #..# #..# #..#
o .... .... .##. #..# #..# #..# .##.
p .... .... ###. #..# #..# #..# ###. #... #...
q .... .... .### #..# #..# #..# .### ...# ...#
r ... ... #.# ##. #.. #.. #..
s .... .... .### #... .##. ...# ###.
t .#. .#. ### .#. .#. .#. .##
u .... .... #..# #..# #..# #..# .###
v ..... ..... #...# #...# #...# .#.#. ..#..
w ..... ..... #.#.# #.#.# #.#.# #.#.# .#.#.
x .... .... #..# #..# .##. #..# #..#
y .... .... #..# #..# #..# #..# .### ...# .##.
z .... .... #### ...# .##. #... ####
0 .###. #...# #..## #.#.# ##..# #...# .###.
1 .#. ##. .#. .#. .#. .#. ###
2 .###. #...# ....# ..##. .#... #.... #####
3 .###. #...# ....# ..##. ....# #...# .###.
4 ...#. ..##. .#.#. #..#. ##### ...#. ...#.
5 ##### #.... ####. ....# ....# #...# .###.
6 .###. #.... #.... ####. #...# #...# .###.
7 ##### ....# ...#. ...#. ..#.. ..#.. ..#..
8 .###. #...# #...# .###. #...# #...# .###.
9 .###. #...# #...# .#### ....# ....# .###.
. . . . . . . #
, .. .. .. .. .. .# .# #.
: . . # . . . #
; .. .. .# .. .. .# .# #.
! # # # # # . #
? .###. #...# ....# ..##. ..#.. ..... ..#..
' # # . . . . .
" #.# #.# ... ... ... ... ...
- ... ... ... ### ... ... ...
+ ..... ..... ..#.. ..#.. ##### ..#.. ..#..
= .... .... #### .... #### .... ....
_ ..... ..... ..... ..... ..... ..... ..... #####
/ ...# ...# ..#. ..#. .#.. .#.. #... #...
\ #... #... .#.. .#.. ..#. ..#. ...# ...#
( .# #. #. #. #. #. .#
) #. .# .# .# .# .# #.
[ ## #. #. #. #. #. ##
] ## .# .# .# .# .# ##
{ .## .#. .#. #.. .#. .#. .##
} ##. .#. .#. ..# .#. .#. ##.
< ...# ..#. .#.. #... .#.. ..#. ...#
> #... .#.. ..#. ...# ..#. .#.. #...
* ... ... #.# .#. #.# ... ...
% ##..# ##.#. ...#. ..#.. .#... .#.## #..##
& .##.. #..#. #.#.. .#... #.#.# #..#. .##.#
# .#.#. .#.#. ##### .#.#. ##### .#.#. .#.#.
$ ..#.. .#### #.#.. .###. ..#.# ####. ..#..
@ .###. #...# #.### #.#.# #.### #.... .###.
| # # # # # # # # #
~ ..... ..... ..... .#..# #.#.# #..#. .....
^ ..#.. .#.#. #...# ..... ..... ..... .....
` #. .# .. .. .. .. ..
— ....... ....... ....... ####### ....... ....... .......
– ..... ..... ..... ##### ..... ..... .....
· . . . # . . .
• .. .. ## ## ## .. ..
… ..... ..... ..... ..... ..... ..... #.#.#
’ .# .# #. .. .. .. ..
× ..... ..... #...# .#.#. ..#.. .#.#. #...#
→ ...... ...... ...#.. ###### ...#.. ...... ......
"""


def glyphs():
    out = {" ": (3, [])}
    for line in ART.strip().splitlines():
        ch, *rows = line.split(" ")
        out[ch] = (len(rows[0]), rows)
    return out


def outline(rows):
    """One rectangle for each run of ink, runs that repeat on the next row joined into one."""
    done, boxes = set(), []
    for y, row in enumerate(rows):
        x = 0
        while x < len(row):
            if row[x] != "#":
                x += 1
                continue
            x1 = x
            while x1 < len(row) and row[x1] == "#":
                x1 += 1
            if (x, x1, y) not in done:
                y1 = y
                while y1 < len(rows) and rows[y1][x:x1] == "#" * (x1 - x) and rows[y1][x - 1:x] != "#" and rows[y1][x1:x1 + 1] != "#":
                    done.add((x, x1, y1))
                    y1 += 1
                boxes.append((x * PX, (7 - y1) * PX, x1 * PX, (7 - y) * PX))
            x = x1
    return boxes


def simple(boxes):
    if not boxes:
        return b""
    pts = [p for x0, y0, x1, y1 in boxes for p in [(x0, y0), (x0, y1), (x1, y1), (x1, y0)]]
    xs, ys = [p[0] for p in pts], [p[1] for p in pts]
    b = struct.pack(">hhhhh", len(boxes), min(xs), min(ys), max(xs), max(ys))
    b += b"".join(struct.pack(">H", i * 4 + 3) for i in range(len(boxes))) + struct.pack(">H", 0) + b"\x01" * len(pts)
    for axis in (xs, ys):
        at = 0
        for v in axis:
            b += struct.pack(">h", v - at)
            at = v
    return b + b"\0" * (-len(b) % 4)


def main():
    art = glyphs()
    chars = sorted(art)
    shapes = [(5, outline(["#####"] + ["#...#"] * 5 + ["#####"]))] + [(art[c][0], outline(art[c][1])) for c in chars]
    glyf, loca = b"", [0]
    for _, boxes in shapes:
        glyf += simple(boxes)
        loca.append(len(glyf))
    n = len(shapes)
    adv = [(w + 1) * PX for w, _ in shapes]
    segs = [(ord(c), ord(c), (i + 1 - ord(c)) & 0xFFFF) for i, c in enumerate(chars)] + [(0xFFFF, 0xFFFF, 1)]
    k = len(segs)
    p2 = 1 << (k.bit_length() - 1)
    sub = struct.pack(">HHHH", k * 2, p2 * 2, p2.bit_length() - 1, (k - p2) * 2)
    sub += b"".join(struct.pack(">H", s[1]) for s in segs) + b"\0\0" + b"".join(struct.pack(">H", s[0]) for s in segs)
    sub += b"".join(struct.pack(">H", s[2]) for s in segs) + b"\0\0" * k
    cmap = struct.pack(">HHHHI", 0, 1, 3, 1, 12) + struct.pack(">HHH", 4, len(sub) + 6, 0) + sub
    names, text, recs = {1: "Meld Pixel", 2: "Regular", 3: "Meld Pixel 1", 4: "Meld Pixel", 5: "Version 1.0", 6: "MeldPixel"}, b"", b""
    for i, s in names.items():
        e = s.encode("utf-16-be")
        recs += struct.pack(">HHHHHH", 3, 1, 0x409, i, len(e), len(text))
        text += e
    wide, up, down = max(adv), 900, -300
    tables = {
        b"OS/2": struct.pack(">HhHHHhhhhhhhhhhh10sIIII4sHHHhhhHHIIhhHHH", 4, sum(adv) // n, 400, 5, 0, 300, 300, 0, 0, 300, 300, 0, 300, 50, 250, 0, b"\0" * 10, 1, 0, 0, 0, b"MELD", 0x40, 32, 0xFFFF & ord(chars[-1]), up, down, 0, up, -down, 1, 0, 500, 700, 0, 32, 1),
        b"cmap": cmap,
        b"glyf": glyf,
        b"head": struct.pack(">IIIIHHQQhhhhHHhhh", 0x10000, 0x10000, 0, 0x5F0F3CF5, 3, 10 * PX, 0, 0, 0, -200, wide, 700, 0, 8, 2, 1, 0),
        b"hhea": struct.pack(">IhhhHhhhhhhhhhhhH", 0x10000, up, down, 0, wide, 0, 0, wide, 1, 0, 0, 0, 0, 0, 0, 0, n),
        b"hmtx": b"".join(struct.pack(">Hh", a, 0) for a in adv),
        b"loca": b"".join(struct.pack(">I", v) for v in loca),
        b"maxp": struct.pack(">IHHHHHHHHHHHHHH", 0x10000, n, 4 * max(len(s[1]) for s in shapes), max(len(s[1]) for s in shapes), 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0),
        b"name": struct.pack(">HHH", 0, len(names), 6 + len(recs)) + recs + text,
        b"post": struct.pack(">IIhhIIIII", 0x30000, 0, -100, 50, 0, 0, 0, 0, 0),
    }
    t = len(tables)
    p2 = 1 << (t.bit_length() - 1)
    head = struct.pack(">IHHHH", 0x10000, t, p2 * 16, p2.bit_length() - 1, (t - p2) * 16)
    at, body = 12 + 16 * t, b""
    for tag, data in sorted(tables.items()):
        pad = data + b"\0" * (-len(data) % 4)
        total = sum(struct.unpack(f">{len(pad) // 4}I", pad)) & 0xFFFFFFFF
        head += tag + struct.pack(">III", total, at + len(body), len(data))
        body += pad
    OUT.write_bytes(head + body)


if __name__ == "__main__":
    main()
