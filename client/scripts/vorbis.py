"""A small Ogg Vorbis I encoder: mono or stereo, one block size, codebooks fitted to each file.

The game decodes mp3 and vorbis and neither this repo nor a stock Python can write either, so
`make_sfx.py` brings its own. It aims at short effects: correct and small, not transparent.
Spec: https://xiph.org/vorbis/doc/Vorbis_I_spec.html
"""
import heapq
import struct

import numpy as np

RANGE = 128  # floor1 multiplier 2
MULT = 2
DB = np.exp(np.log(1.0649863e-07) * (255 - np.arange(256)) / 255)
PART = 16
# (dimensions, largest magnitude) of each residue class after the all-zero one.
CLASSES = [(4, 1), (2, 3), (2, 7), (1, 31), (1, 255)]


class Bits:
    def __init__(self):
        self.acc, self.n, self.out = 0, 0, bytearray()

    def put(self, v, n):
        self.acc |= (int(v) & ((1 << n) - 1)) << self.n
        self.n += n
        while self.n >= 8:
            self.out.append(self.acc & 255)
            self.acc >>= 8
            self.n -= 8

    def done(self):
        if self.n:
            self.put(0, 8 - self.n)
        return bytes(self.out)


class Book:
    """A complete Huffman book, optionally the lattice of every vector in [-top, top]^dims."""

    def __init__(self, counts, dims=1, top=None):
        self.dims, self.top, self.size = dims, top, len(counts)
        heap = [(int(c) * 64 + 1, i, (i,)) for i, c in enumerate(counts)]
        lengths = [0] * len(counts)
        heapq.heapify(heap)
        tie = len(counts)
        while len(heap) > 1:
            a, b = heapq.heappop(heap), heapq.heappop(heap)
            for i in a[2] + b[2]:
                lengths[i] += 1
            heapq.heappush(heap, (a[0] + b[0], tie, a[2] + b[2]))
            tie += 1
        self.lengths = lengths
        assert max(lengths) <= 32
        # Each entry takes the lowest free codeword of its length, as the decoder will.
        free, self.codes = {0: 0}, []
        for n in lengths:
            at = max(k for k in free if k <= n)
            code = free.pop(at)
            while at < n:
                at += 1
                code <<= 1
                free[at] = code | 1
            self.codes.append(int(format(code, f"0{n}b")[::-1], 2))

    def write(self, b, entry):
        b.put(self.codes[entry], self.lengths[entry])

    def header(self, b):
        b.put(0x564342, 24)
        b.put(self.dims, 16)
        b.put(self.size, 24)
        b.put(0, 2)
        for n in self.lengths:
            b.put(n - 1, 5)
        if self.top is None:
            b.put(0, 4)
            return
        b.put(1, 4)
        b.put(self.top | (788 << 21) | (1 << 31), 32)
        b.put(1 | (788 << 21), 32)
        bits = (2 * self.top).bit_length()
        b.put(bits - 1, 4)
        b.put(0, 1)
        for v in range(2 * self.top + 1):
            b.put(v, bits)


def neighbours(xs, i):
    lo = max((j for j in range(i) if xs[j] < xs[i]), key=lambda j: xs[j])
    hi = min((j for j in range(i) if xs[j] > xs[i]), key=lambda j: xs[j])
    return lo, hi


def point(x0, y0, x1, y1, x):
    dy = y1 - y0
    off = abs(dy) * (x - x0) // (x1 - x0)
    return y0 - off if dy < 0 else y0 + off


def pages(packets, granules, serial=1):
    table = []
    for i in range(256):
        r = i << 24
        for _ in range(8):
            r = ((r << 1) ^ 0x04C11DB7 if r & 0x80000000 else r << 1) & 0xFFFFFFFF
        table.append(r)
    out, seq = bytearray(), 0

    def flush(lace, body, granule, flags):
        nonlocal seq
        head = struct.pack("<4sBBqIII", b"OggS", 0, flags, granule, serial, seq, 0)
        page = bytearray(head + bytes([len(lace)]) + bytes(lace) + body)
        crc = 0
        for v in page:
            crc = ((crc << 8) & 0xFFFFFFFF) ^ table[(crc >> 24) ^ v]
        page[22:26] = struct.pack("<I", crc)
        out.extend(page)
        seq += 1

    lace, body, granule, cont = [], b"", 0, False
    for i, p in enumerate(packets):
        sizes = [255] * (len(p) // 255) + [len(p) % 255]
        at = 0
        for k, s in enumerate(sizes):
            if len(lace) == 255:
                flush(lace, body, granule if granule else -1, 1 if cont else 0)
                lace, body, cont = [], b"", k > 0
            lace.append(s)
            body += p[at : at + s]
            at += s
        granule = granules[i]
        last = i == len(packets) - 1
        # The identification header rides alone; the other two end their own page.
        if i in (0, 2) or last:
            flush(lace, body, granule, (2 if i == 0 else 0) | (4 if last else 0) | (1 if cont else 0))
            lace, body, cont = [], b"", False
    return bytes(out)


def encode(x, rate, block=1024, quality=0.5, loop=False, note=""):
    """`x` in [-1, 1], one row per channel. Higher `quality` spends more bits. A `loop` decodes to
    exactly the samples it was given, so its end meets its start; `note` is a comment in the file."""
    n, m = block, block // 2
    rangebits = m.bit_length() - 1
    x = np.atleast_2d(np.asarray(x, float))
    length = x.shape[1]
    x = np.pad(x, ((0, 0), (m, 2 * m)), mode="wrap" if loop else "constant")
    channels = len(x)
    frames = -(-length // m) + 1 if loop else (x.shape[1] - n) // m + 1
    s = np.sin(np.pi / n * (np.arange(n) + 0.5))
    window = np.sin(np.pi / 2 * s * s)
    basis = np.cos(np.pi / m * np.outer(np.arange(n) + 0.5 + m / 2, np.arange(m) + 0.5))
    cut = np.stack([side[i * m : i * m + n] for i in range(frames) for side in x])
    spec = (cut * window) @ basis * (2.0 / m)

    # Floor posts, closer together where hearing resolves more.
    posts = []
    for v in np.unique(np.round(np.geomspace(2, m - 6, 40)).astype(int)):
        if not posts or v - posts[-1] >= 2:
            posts.append(int(v))
    posts = posts[: len(posts) // 8 * 8]
    # Coarse to fine, so each post is predicted from close ones.
    order, gap = [], len(posts)
    while gap >= 1:
        for k in range(gap // 2, len(posts), gap):
            if posts[k] not in order:
                order.append(posts[k])
        gap //= 2
    order += [p for p in posts if p not in order]
    xs = [0, m] + order
    near = [None, None] + [neighbours(xs, i) for i in range(2, len(xs))]
    ranked = sorted(range(len(xs)), key=lambda i: xs[i])

    hz = (np.array(xs) + 0.5) * rate / n
    ear = 10 ** ((3.64 * (np.maximum(hz, 40) / 1000) ** -0.8 - 92) / 20)
    step = (0.62 - 0.45 * quality) * (1 + np.clip(hz / 9000, 0, 1.2))
    floors, quants = [], []
    for f in spec:
        power = np.concatenate([[0], np.cumsum(f * f)])
        if power[-1] < 1e-9:
            floors.append(None)
            quants.append(None)
            continue
        want = []
        for i, c in enumerate(xs):
            w = max(3, int(c * 0.16))
            a, b = max(0, min(c, m - 1) - w), min(m, c + w + 1)
            level = np.sqrt((power[b] - power[a]) / (b - a)) * step[i]
            want.append(int(np.clip(np.round(np.searchsorted(DB, max(level, ear[i])) / MULT), 1, RANGE - 1)))
        ys = np.zeros(m, int)
        for a, b in zip(ranked[:-1], ranked[1:]):
            for c in range(xs[a], min(xs[b], m)):
                ys[c] = point(xs[a], want[a] * MULT, xs[b], want[b] * MULT, c)
        floors.append(want)
        quants.append(np.clip(np.round(f / DB[ys]), -255, 255).astype(int))

    def codes(want):
        out = []
        for i in range(2, len(xs)):
            lo, hi = near[i]
            guess = point(xs[lo], want[lo], xs[hi], want[hi], xs[i])
            d, up, down = want[i] - guess, RANGE - guess, guess
            room = 2 * min(up, down)
            v = 2 * d if d >= 0 else -2 * d - 1
            if v >= room:
                v = d + down if up > down else up - d - 1
            # Zero means "as predicted", which is what d == 0 says.
            out.append(v)
        return out

    parts = m // PART
    zero, plans = len(CLASSES), []
    floor_counts, class_counts = np.zeros(RANGE), np.zeros(zero + 1)
    book_counts = [np.zeros((2 * t + 1) ** d) for d, t in CLASSES]
    for want, q in zip(floors, quants):
        if want is None:
            plans.append(None)
            continue
        post = codes(want)
        for v in post:
            floor_counts[v] += 1
        plan = []
        for p in range(parts):
            v = q[p * PART : (p + 1) * PART]
            top = np.abs(v).max()
            if top == 0:
                plan.append((0, []))
                class_counts[0] += 1
                continue
            c = next(i for i, (_, t) in enumerate(CLASSES) if top <= t)
            d, t = CLASSES[c]
            e = ((v.reshape(-1, d) + t) * (2 * t + 1) ** np.arange(d)).sum(1)
            np.add.at(book_counts[c], e, 1)
            class_counts[c + 1] += 1
            plan.append((c + 1, e.tolist()))
        plans.append((want, post, plan))

    books = [Book(floor_counts), Book(class_counts)]
    books += [Book(c, d, t) for c, (d, t) in zip(book_counts, CLASSES)]

    ident = b"\x01vorbis" + struct.pack("<IBIiii", 0, channels, rate, 0, 0, 0)
    ident += bytes([(n.bit_length() - 1) * 17, 1])
    vendor = b"meldworld make_sfx.py"
    said = [b"DESCRIPTION=" + note.encode()] if note else []
    comment = b"\x03vorbis" + struct.pack("<I", len(vendor)) + vendor + struct.pack("<I", len(said))
    comment += b"".join(struct.pack("<I", len(s)) + s for s in said) + b"\x01"
    b = Bits()
    for v in b"\x05vorbis":
        b.put(v, 8)
    b.put(len(books) - 1, 8)
    for k in books:
        k.header(b)
    b.put(0, 6)
    b.put(0, 16)
    b.put(0, 6)
    b.put(1, 16)
    b.put(len(order) // 8, 5)
    for _ in range(len(order) // 8):
        b.put(0, 4)
    b.put(7, 3)
    b.put(0, 2)
    b.put(1, 8)
    b.put(MULT - 1, 2)
    b.put(rangebits, 4)
    for v in order:
        b.put(v, rangebits)
    b.put(0, 6)
    b.put(1, 16)
    b.put(0, 24)
    b.put(m, 24)
    b.put(PART - 1, 24)
    b.put(zero, 6)
    b.put(1, 8)
    for c in range(zero + 1):
        b.put(1 if c else 0, 3)
        b.put(0, 1)
    for c in range(zero):
        b.put(2 + c, 8)
    b.put(0, 6)
    b.put(0, 16)
    b.put(0, 4)
    b.put(0, 24)
    b.put(0, 6)
    b.put(0, 1 + 16 + 16 + 8)
    b.put(1, 1)
    packets, granules = [ident, comment, b.done()], [0, 0, 0]

    for i in range(frames):
        b = Bits()
        b.put(0, 1)
        both = plans[i * channels : (i + 1) * channels]
        for plan in both:
            if plan is None:
                b.put(0, 1)
                continue
            want, post, _ = plan
            b.put(1, 1)
            b.put(want[0], 7)
            b.put(want[1], 7)
            for v in post:
                books[0].write(b, v)
        heard = [plan[2] for plan in both if plan]
        for part in zip(*heard):
            for c, _ in part:
                books[1].write(b, c)
            for c, entries in part:
                for e in entries:
                    books[1 + c].write(b, e)
        packets.append(b.done())
        granules.append(min(i * m, length) if loop else i * m)
    return pages(packets, granules)
