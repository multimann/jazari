"""Checks a model of motion-guide tweens against a published SWF.

usage: python guide-check.py XFL_DIR FILE.swf [--match name|position]
                             [--quiet] [--verbose] [--curve-steps N] [--arc]

Reads every classic motion tween on a guided layer of the XFL (a layer whose
parentLayerIndex leads, through folders, to a guide layer), computes where
the model puts the instance's transformation point on each in-between frame
and compares it with the matrices the SWF holds for that instance (root or
sprite timeline). The model is the one in tests/fixtures/MANIFEST.md, "How
Flash 8 publishes motion guides", and the Python twin of the publisher's
crates/jazari-publish/src/tween/guide.rs (same rules, same arithmetic):

- the guide is the stroked edges of the guide layer's keyframe at the
  tween's first frame, each DOMShape's matrix applied (style-less Animate
  `cubics` edges are skipped);
- the walk starts at the end point nearest the start keyframe and at each
  vertex takes the unused edge that turns least; a closed loop has no end
  point and is travelled the shorter way (by arc length);
- the guide is used only when both keyframes' transformation points are
  closer than 80 twips to it and the edges nearest to them are both on the
  walk; each then sits on the walk at its nearest point. Otherwise the
  tween ignores the guide (a straight tween, as without a guide);
- the way: the walk's edges from the start keyframe's point to the end
  keyframe's, turned to face the way of travel, the last one cut at the end
  keyframe's point (de Casteljau);
- the timing: what is left of the way is measured by a line's length and a
  quadratic's left Riemann sum of |B'(t)| over 16 equal cells of its
  parameter. In-between frame k aims at total * (1 - q) left (q: the
  tween's eased 16.16 progress, classic or custom ease) and a walker that
  keeps its place from frame to frame walks the difference off, cell by
  cell, cutting what is left of its edge afresh; it starts again from the
  start keyframe when it already has less left than the frame asks for.
  On lines this is arc length.

--arc uses plain arc length instead of the timing (the model before
2026-11-10, exact on lines only), for comparison. --match name pairs tweens
and SWF instances by instance name (the fixtures); --match position pairs
each symbol timeline with the sprite that has the same frame count and the
start keyframes' translations on its first frame (files without instance
names). --quiet prints counts and errors only, never names or coordinates
(for private samples). Errors are in twips; "exact" means equal after
rounding the model's point to twips, halves up, as the publisher does.
"""
import json
import math
import os
import re
import subprocess
import sys
import tempfile
import xml.etree.ElementTree as ET

NS = '{http://ns.adobe.com/xfl/2008/}'
ATTACH = 80.0            # twips: a keyframe this close to the guide is on it
HERE = os.path.dirname(os.path.abspath(__file__))

# ---------------------------------------------------------------- XFL


def num(tok):
    if tok.startswith('#'):
        ip, _, fp = tok[1:].partition('.')
        frac = int(fp, 16) << (4 * (2 - len(fp))) if fp else 0
        bits = ((int(ip, 16) if ip else 0) << 8) | frac
        if bits & 0x80000000:
            bits -= 1 << 32
        return bits / 256.0
    return float(tok)


TOK = re.compile(r'[!|/\[\]]|S\d*|#[0-9A-Fa-f]+(?:\.[0-9A-Fa-f]+)?|[-+]?(?:\d+\.?\d*|\.\d+)(?:[eE][-+]?\d+)?')


def parse_edges(s):
    """Segments ('L', p0, p1) or ('Q', p0, c, p1) in twips."""
    toks = TOK.findall(s)
    segs, pen, i = [], None, 0
    isnum = lambda t: t not in ('!', '|', '/', '[', ']') and not t.startswith('S')
    while i < len(toks):
        t = toks[i]
        if t == '!' and i + 2 < len(toks):
            pen = (num(toks[i + 1]), num(toks[i + 2]))
            i += 3
        elif t in ('|', '/') and i + 2 < len(toks) and isnum(toks[i + 1]):
            p = (num(toks[i + 1]), num(toks[i + 2]))
            if pen is not None and p != pen:
                segs.append(('L', pen, p))
            pen = p
            i += 3
        elif t in ('[', ']') and i + 4 < len(toks):
            c, p = (num(toks[i + 1]), num(toks[i + 2])), (num(toks[i + 3]), num(toks[i + 4]))
            if pen is not None:
                segs.append(('Q', pen, c, p))
            pen = p
            i += 5
        else:
            i += 1
    return segs


def matrix(el):
    m = el.find(NS + 'matrix/' + NS + 'Matrix')
    g = lambda k, d: float(m.get(k, d)) if m is not None else d
    return [g('a', 1.0), g('b', 0.0), g('c', 0.0), g('d', 1.0), g('tx', 0.0), g('ty', 0.0)]


def tpoint(el):
    p = el.find(NS + 'transformationPoint/' + NS + 'Point')
    return (0.0, 0.0) if p is None else (float(p.get('x', 0)), float(p.get('y', 0)))


def custom_ease_of(frame):
    """The custom ease points of a DOMFrame (the 'all' curve, then
    'position', then the first, as the reader picks it), or None."""
    if frame.get('hasCustomEase') != 'true':
        return None
    curves = frame.findall(NS + 'tweens/' + NS + 'CustomEase')
    by_target = [c for t in ('all', 'position') for c in curves if c.get('target', 'all') == t]
    pick = (by_target + curves)[:1]
    if not pick:
        return None
    return [(float(p.get('x', 0)), float(p.get('y', 0))) for p in pick[0].findall(NS + 'Point')] or None


def frames_of(layer):
    out = []
    for f in layer.findall(NS + 'frames/' + NS + 'DOMFrame'):
        els = f.find(NS + 'elements')
        out.append({'index': int(f.get('index')), 'duration': int(f.get('duration', 1)),
                    'attrs': dict(f.attrib), 'elements': list(els) if els is not None else [],
                    'ease': custom_ease_of(f)})
    return out


def shape_segs(el, out):
    """Stroked edges of a DOMShape (its matrix applied) or of a group's members."""
    if el.tag == NS + 'DOMShape':
        a, b, c, d, tx, ty = matrix(el)
        xf = lambda p: (a * p[0] + c * p[1] + tx * 20, b * p[0] + d * p[1] + ty * 20)
        for e in el.iter(NS + 'Edge'):
            if e.get('edges') and e.get('strokeStyle', '0') not in ('0', ''):
                out += [tuple([s[0]] + [xf(p) for p in s[1:]]) for s in parse_edges(e.get('edges'))]
    elif el.tag == NS + 'DOMGroup':
        for m in el.findall(NS + 'members/*'):
            shape_segs(m, out)


def timelines(folder):
    doc = ET.parse(os.path.join(folder, 'DOMDocument.xml')).getroot()
    for tl in doc.iter(NS + 'DOMTimeline'):
        yield None, tl
    for root, _, files in os.walk(os.path.join(folder, 'LIBRARY')):
        for fn in sorted(files):
            if fn.endswith('.xml'):
                try:
                    r = ET.parse(os.path.join(root, fn)).getroot()
                except ET.ParseError:
                    continue
                for tl in r.iter(NS + 'DOMTimeline'):
                    yield r.get('name'), tl


def guide_of(layers, li):
    L = layers[li]
    if L.get('layerType', 'normal') not in ('normal', 'guided'):
        return None
    p = L.get('parentLayerIndex')
    for _ in range(len(layers)):
        if p is None or not 0 <= int(p) < len(layers):
            return None
        up = layers[int(p)]
        if up.get('layerType') == 'guide':
            return up
        if up.get('layerType') != 'folder':
            return None
        p = up.get('parentLayerIndex')
    return None


def guided_tweens(folder):
    for sym, tl in timelines(folder):
        layers = tl.findall(NS + 'layers/' + NS + 'DOMLayer')
        nframes = max((f['index'] + f['duration'] for L in layers for f in frames_of(L)), default=0)
        for li in range(len(layers)):
            G = guide_of(layers, li)
            if G is None:
                continue
            gframes = frames_of(G)
            fr = frames_of(layers[li])
            for k, f in enumerate(fr):
                if f['attrs'].get('tweenType') != 'motion' or k + 1 >= len(fr) or f['duration'] < 2:
                    continue
                nxt = fr[k + 1]
                if nxt['index'] != f['index'] + f['duration']:
                    continue
                a = [e for e in f['elements'] if e.tag == NS + 'DOMSymbolInstance']
                b = [e for e in nxt['elements'] if e.tag == NS + 'DOMSymbolInstance']
                if not a or not b or a[0].get('libraryItemName') != b[0].get('libraryItemName'):
                    continue
                segs = []
                for g in gframes:
                    if g['index'] <= f['index'] < g['index'] + g['duration']:
                        for el in g['elements']:
                            shape_segs(el, segs)
                yield {'symbol': sym, 'timeline_frames': nframes, 'layer': li, 'start': f['index'],
                       'duration': f['duration'], 'attrs': f['attrs'], 'ease': f['ease'], 'segs': segs,
                       'from': (matrix(a[0]), tpoint(a[0])), 'to': (matrix(b[0]), tpoint(b[0])),
                       'name': a[0].get('name')}

# ---------------------------------------------------------------- model


def dist(a, b):
    return math.hypot(a[0] - b[0], a[1] - b[1])


def qpt(s, t):
    if s[0] == 'L':
        return (s[1][0] + (s[2][0] - s[1][0]) * t, s[1][1] + (s[2][1] - s[1][1]) * t)
    u = 1 - t
    p0, c, p1 = s[1], s[2], s[3]
    return (u * u * p0[0] + 2 * u * t * c[0] + t * t * p1[0], u * u * p0[1] + 2 * u * t * c[1] + t * t * p1[1])


def reverse(s):
    return ('L', s[2], s[1]) if s[0] == 'L' else ('Q', s[3], s[2], s[1])


def tangent_out(s):
    a, b = s[1], s[2]
    if dist(a, b) < 1e-9:
        b = s[-1]
    return (b[0] - a[0], b[1] - a[1])


def tangent_in(s):
    a, b = s[-2], s[-1]
    if dist(a, b) < 1e-9:
        a = s[1]
    return (b[0] - a[0], b[1] - a[1])


def vkey(p):
    return (round(p[0] * 2), round(p[1] * 2))       # vertices equal within 1/2 twip


def turn(d0, d1):
    a, b = math.atan2(d0[1], d0[0]), math.atan2(d1[1], d1[0])
    return abs((b - a + math.pi) % (2 * math.pi) - math.pi)


def walk(segs, start):
    """The chain from vertex `start`: at each vertex the unused edge that turns least."""
    used = [False] * len(segs)
    cur, din, out, idx = start, None, [], []
    while True:
        opts = []
        for i, s in enumerate(segs):
            if used[i]:
                continue
            if vkey(s[1]) == vkey(cur):
                opts.append((i, s))
            elif vkey(s[-1]) == vkey(cur):
                opts.append((i, reverse(s)))
        if not opts:
            return out, idx
        i, s = opts[0] if din is None else min(opts, key=lambda o: turn(din, tangent_out(o[1])))
        used[i] = True
        out.append(s)
        idx.append(i)
        din, cur = tangent_in(s), s[-1]


def odd_vertices(segs):
    deg, rep = {}, {}
    for s in segs:
        for p in (s[1], s[-1]):
            deg[vkey(p)] = deg.get(vkey(p), 0) + 1
            rep[vkey(p)] = p
    return [rep[k] for k, c in deg.items() if c % 2]


CELLS = 16               # Riemann cells per quadratic
RESTART = 1e-6           # twips: a walker this little short of a frame's target is at rest
REFINE = 60              # rounds of the search by thirds for a keyframe's point on a curve
CHORD_BUDGET = 1 << 17   # chords all the curves of one guide are flattened into


def direction(s, t):
    """The direction of travel at parameter t (never zero for a real edge)."""
    if s[0] == 'L':
        return (s[2][0] - s[1][0], s[2][1] - s[1][1])
    a, c, b = s[1], s[2], s[3]
    u = 1.0 - t
    d = (2.0 * (u * (c[0] - a[0]) + t * (b[0] - c[0])), 2.0 * (u * (c[1] - a[1]) + t * (b[1] - c[1])))
    for v in (d, (b[0] - a[0], b[1] - a[1]), (c[0] - a[0], c[1] - a[1])):
        if math.hypot(v[0], v[1]) > 1e-9:
            return v
    return d


def nearest_on_chord(a, b, p):
    dx, dy = b[0] - a[0], b[1] - a[1]
    L2 = dx * dx + dy * dy
    u = 0.0 if L2 == 0 else max(0.0, min(1.0, ((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / L2))
    return dist(p, (a[0] + u * dx, a[1] + u * dy)), u


def refine(s, p, t, width):
    """The parameter of the point of curve s nearest p, searched by thirds
    within width of t; an end of the curve that is as near wins."""
    lo, hi = max(t - width, 0.0), min(t + width, 1.0)
    for _ in range(REFINE):
        m1, m2 = lo + (hi - lo) / 3.0, hi - (hi - lo) / 3.0
        if dist(qpt(s, m1), p) < dist(qpt(s, m2), p):
            hi = m2
        else:
            lo = m1
    t = best = (lo + hi) / 2.0
    for e in (0.0, 1.0):
        if abs(e - t) <= width and dist(qpt(s, e), p) <= dist(qpt(s, best), p):
            best = e
    return best


class Path:
    """A chain flattened into chords with cumulative arc length."""

    def __init__(self, chain, steps):
        self.chain, self.pts, self.chords = chain, [], []
        for si, s in enumerate(chain):
            n = 1 if s[0] == 'L' else steps
            prev = 0.0
            for i in range(n + 1):
                t = i / n
                if i == 0:
                    if not self.pts:
                        self.pts.append(qpt(s, t))
                    prev = t
                    continue
                self.chords.append((si, prev, t))
                self.pts.append(qpt(s, t))
                prev = t
        self.cum = [0.0]
        for a, b in zip(self.pts, self.pts[1:]):
            self.cum.append(self.cum[-1] + dist(a, b))
        self.length = self.cum[-1]
        self.closed = len(self.pts) > 2 and dist(self.pts[0], self.pts[-1]) < 0.5

    def at(self, s):
        """The point and chord direction at arc length s (the --arc model)."""
        if self.closed:
            s %= self.length
        s = min(max(s, 0.0), self.length)
        lo, hi = 0, len(self.cum) - 1
        while hi - lo > 1:
            m = (lo + hi) // 2
            if self.cum[m] <= s:
                lo = m
            else:
                hi = m
        a, b = self.pts[lo], self.pts[hi]
        L = self.cum[hi] - self.cum[lo]
        u = 0.0 if L == 0 else (s - self.cum[lo]) / L
        return (a[0] + (b[0] - a[0]) * u, a[1] + (b[1] - a[1]) * u), math.atan2(b[1] - a[1], b[0] - a[0])

    def spot(self, p):
        """(arc length, edge of the chain, parameter) of the point nearest p:
        the first along the chain unless a later one is closer by more than
        1e-9 twip, refined on the curve itself."""
        best = (float('inf'), 0, 0.0)
        for i, (a, b) in enumerate(zip(self.pts, self.pts[1:])):
            d, u = nearest_on_chord(a, b, p)
            if d < best[0] - 1e-9:
                best = (d, i, u)
        _, i, u = best
        if i >= len(self.chords):
            return 0.0, 0, 0.0
        si, ta, tb = self.chords[i]
        t = ta + (tb - ta) * u
        if self.chain[si][0] == 'Q':
            t = refine(self.chain[si], p, t, tb - ta)
        return self.cum[i] + u * (self.cum[i + 1] - self.cum[i]), si, t


def nearest_edge(segs, p, steps):
    best = (float('inf'), None)
    for i, s in enumerate(segs):
        n = 1 if s[0] == 'L' else steps
        pts = [qpt(s, k / n) for k in range(n + 1)]
        for a, b in zip(pts, pts[1:]):
            d, _ = nearest_on_chord(a, b, p)
            if d < best[0]:
                best = (d, i)
    return best


def cells(s, t):
    """(start, width, measure) of the cells of edge s from parameter t: a line
    is one cell worth its remaining length, a quadratic CELLS equal cells
    each worth its speed at its start times its width."""
    n = 1 if s[0] == 'L' else CELLS
    h = (1.0 - t) / n
    out = []
    for i in range(n):
        start = t + i * h
        if s[0] == 'L':
            speed = dist(s[1], s[2])
        else:
            a, c, b = s[1], s[2], s[3]
            u = 1.0 - start
            speed = math.hypot(2.0 * (u * (c[0] - a[0]) + start * (b[0] - c[0])),
                               2.0 * (u * (c[1] - a[1]) + start * (b[1] - c[1])))
        out.append((start, h, speed * h))
    return out


def measure(s, t):
    total = 0.0
    for _, _, mu in cells(s, t):
        total += mu
    return total


def advance(s, t, need):
    """The parameter where need (measured from t) runs out on edge s."""
    for start, width, mu in cells(s, t):
        if need <= mu:
            u = need / mu if mu > 0.0 else 0.0
            return min(max(start + u * width, 0.0), 1.0)
        need -= mu
    return 1.0


def cut(s, t):
    """The part of edge s from its start to parameter t, as an edge (de Casteljau)."""
    if t >= 1.0:
        return s
    if s[0] == 'L':
        return ('L', s[1], qpt(s, t))
    a, c = s[1], s[2]
    return ('Q', a, (a[0] + (c[0] - a[0]) * t, a[1] + (c[1] - a[1]) * t), qpt(s, t))


class Way:
    """The edges a tween travels, measured, and where its walker stops."""

    def __init__(self, path, frm, to):
        (s0, i0, t0), (s1, i1, t1) = frm, to
        chain, n = path.chain, len(path.chain)
        if path.closed:
            fwd = (s1 - s0) % path.length
            if fwd <= path.length - fwd:
                m = (i1 - i0) % n
                if m == 0 and t1 < t0:
                    m = n
                order, back = [(i0 + k) % n for k in range(m + 1)], False
            else:
                m = (i0 - i1) % n
                if m == 0 and t1 > t0:
                    m = n
                order, back = [(i0 - k) % n for k in range(m + 1)], True
        elif (i1, t1) < (i0, t0):
            order, back = list(range(i1, i0 + 1))[::-1], True
        else:
            order, back = list(range(i0, i1 + 1)), False
        segs = [reverse(chain[i]) if back else chain[i] for i in order]
        if back:
            t0, t1 = 1.0 - t0, 1.0 - t1
        segs[-1] = cut(segs[-1], t1)
        if len(segs) == 1:
            t0 = t0 / t1 if t1 > 0.0 else 0.0
        # exactly on a vertex: the start is on the edge it leaves by, the end
        # on the edge it arrives by
        if len(segs) > 1 and t0 >= 1.0:
            segs, t0 = segs[1:], 0.0
        if len(segs) > 1 and t1 <= 0.0:
            segs = segs[:-1]
        self.segs, self.t0 = segs, t0
        self.rest = [0.0] * (len(segs) + 1)
        for m in range(len(segs) - 1, -1, -1):
            self.rest[m] = measure(segs[m], 0.0) + self.rest[m + 1]
        self.total = self.left((0, t0))

    def left(self, at):
        j, t = at
        return measure(self.segs[j], t) + self.rest[j + 1]

    def step(self, at, q):
        """Where a walker at `at` stops for a frame of progress 0 < q < 1."""
        target = self.total * (1.0 - q)
        if self.left(at) < target - RESTART:
            at = (0, self.t0)
        j, t = at
        m = j
        while m + 1 < len(self.segs) and self.rest[m + 1] > target:
            m += 1
        if m == j:
            frm, need = t, self.left(at) - target
        else:
            frm, need = 0.0, self.rest[m] - target
        return m, advance(self.segs[m], frm, need)

    def pose(self, at):
        """The point and travel direction (radians) of a walker at `at`."""
        j, t = at
        s = self.segs[j]
        d = direction(self.segs[j + 1], 0.0) if t >= 1.0 and j + 1 < len(self.segs) else direction(s, t)
        return qpt(s, t), math.atan2(d[1], d[0])


def custom_ease(points, x):
    """A custom ease curve (piecewise cubic Bezier, 3n+1 points) at x."""
    if len(points) < 4 or (len(points) - 1) % 3:
        return None
    for i in range(0, len(points) - 3, 3):
        seg = points[i:i + 4]
        x0, x3 = seg[0][0], seg[3][0]
        if x < min(x0, x3) or x > max(x0, x3):
            continue

        def bez(u, j):
            v = 1.0 - u
            return v * v * v * seg[0][j] + 3.0 * v * v * u * seg[1][j] + 3.0 * v * u * u * seg[2][j] + u * u * u * seg[3][j]
        inc, lo, hi = x3 >= x0, 0.0, 1.0
        for _ in range(64):
            m = (lo + hi) / 2.0
            if (bez(m, 0) < x) == inc:
                lo = m
            else:
                hi = m
        return bez((lo + hi) / 2.0, 1)
    return None


def progress(k, n, attrs, ease=None):
    """Flash 8's eased 16.16 progress: a custom ease curve at the exact k/n,
    truncated (a value within 1e-7 of a step under a whole step is that
    step), or the classic ease (XFL sign as JPEXS writes it)."""
    if ease:
        y = custom_ease(ease, k / n)
        if y is not None:
            return math.floor(y * 65536 + 1e-7) / 65536
    t = math.floor(k * 65536 / n + 0.5)
    e = -float(attrs.get('acceleration', 0))
    s = math.floor(e * 65536 / 100 + 0.5)
    t2 = math.floor(t * t / 65536 + 0.5)
    return math.floor(t + math.floor(s * t / 65536 + 0.5) - s * t2 / 65536 + 0.5) / 65536


def apply(m, p):
    return ((m[0] * p[0] + m[2] * p[1] + m[4]) * 20, (m[1] * p[0] + m[3] * p[1] + m[5]) * 20)


def steps_for(segs):
    """Chords per curve, as the publisher flattens them."""
    curves = max(sum(1 for s in segs if s[0] == 'Q'), 1)
    return min(max(CHORD_BUDGET // curves, 8), 256)


def model(tw, steps=None, arc=False):
    """Per in-between frame k: the transformation point (twips) and the path
    tangent there (radians), or None when the tween ignores the guide."""
    segs = tw['segs']
    (m0, tp0), (m1, tp1) = tw['from'], tw['to']
    p0, p1 = apply(m0, tp0), apply(m1, tp1)
    if not segs:
        return None, 'no guide'
    steps = steps or steps_for(segs)
    ends = odd_vertices(segs)
    d0, e0 = nearest_edge(segs, p0, steps)
    if ends:
        start = min(ends, key=lambda e: dist(e, p0))
    else:
        start = segs[e0][1]
    chain, idx = walk(segs, start)
    path = Path(chain, steps)
    d1, e1 = nearest_edge(segs, p1, steps)
    if not (d0 < ATTACH and d1 < ATTACH):
        return None, 'a keyframe is 80 twips or more off the guide'
    if e0 not in idx or e1 not in idx:
        return None, 'a keyframe is on an edge the walk does not reach'
    if not 0.0 < path.length < float('inf'):
        return None, 'the walk has no length'
    out, n = {}, tw['duration']
    frm, to = path.spot(p0), path.spot(p1)
    if arc:
        span = to[0] - frm[0]
        if path.closed:
            fwd = span % path.length
            span = fwd if fwd <= path.length - fwd else fwd - path.length
        for k in range(1, n):
            p, ang = path.at(frm[0] + span * progress(k, n, tw['attrs'], tw['ease']))
            out[k] = (p, ang + math.pi if span < 0 else ang)
        return out, 'guided'
    way = Way(path, frm, to)
    if not math.isfinite(way.total):
        return None, 'the way cannot be measured'
    at = (0, way.t0)
    for k in range(1, n):
        q = progress(k, n, tw['attrs'], tw['ease'])
        if q <= 0.0:
            out[k] = way.pose((0, way.t0))
        elif q >= 1.0:
            out[k] = way.pose((len(way.segs) - 1, 1.0))
        else:
            at = way.step(at, q)
            out[k] = way.pose(at)
    return out, 'guided'

# ---------------------------------------------------------------- SWF


def swf_tracks(swf):
    fd, tmp = tempfile.mkstemp(suffix='.json')
    os.close(fd)
    try:
        subprocess.run([sys.executable, '-I', os.path.join(HERE, 'swftrack.py'), swf, '--json', tmp],
                       check=True, stdout=subprocess.DEVNULL)
        with open(tmp, encoding='utf-8') as fh:
            return json.load(fh)
    finally:
        os.remove(tmp)


def tp_of(e, tp):
    a, b, c, d, tx, ty = e['m']
    return (a / 65536 * tp[0] * 20 + c / 65536 * tp[1] * 20 + tx, b / 65536 * tp[0] * 20 + d / 65536 * tp[1] * 20 + ty)


def find_by_name(j, tw):
    tls = [j['root']['frames']] + [v['frames'] for v in j['sprites'].values()]
    for fr in tls:
        if tw['start'] < len(fr):
            es = [e for e in fr[tw['start']] if e.get('name') == tw['name']]
            if len(es) == 1:
                return fr, es[0]['depth']
    return None, None


def find_by_position(j, tw, tweens):
    same = [t for t in tweens if t['symbol'] == tw['symbol']]
    cands = []
    for fr in [j['root']['frames']] + [v['frames'] for v in j['sprites'].values()]:
        if len(fr) != tw['timeline_frames']:
            continue
        ok = True
        for t in same:
            if t['start'] < len(fr):
                key = (round(t['from'][0][4] * 20), round(t['from'][0][5] * 20))
                if not any((e['m'][4], e['m'][5]) == key for e in fr[t['start']]):
                    ok = False
        if ok:
            cands.append(fr)
    if len(cands) != 1:
        return None, None
    fr = cands[0]
    key = (round(tw['from'][0][4] * 20), round(tw['from'][0][5] * 20))
    ds = [e['depth'] for e in fr[tw['start']] if (e['m'][4], e['m'][5]) == key]
    return (fr, ds[0]) if len(ds) == 1 else (None, None)

# ---------------------------------------------------------------- main


def main():
    args = sys.argv[1:]
    if len(args) < 2:
        raise SystemExit(__doc__)
    folder, swf = args[0], args[1]
    match, quiet, verbose, steps = 'name', '--quiet' in args, '--verbose' in args, None
    if '--match' in args:
        match = args[args.index('--match') + 1]
    if '--curve-steps' in args:
        steps = int(args[args.index('--curve-steps') + 1])
    j = swf_tracks(swf)
    tweens = list(guided_tweens(folder))
    rows, unmatched, frames, exact = [], 0, 0, 0
    for tw in tweens:
        fr, depth = find_by_name(j, tw) if match == 'name' else find_by_position(j, tw, tweens)
        if fr is None:
            unmatched += 1
            continue
        pts, kind = model(tw, steps, '--arc' in args)
        (m0, tp0), (m1, tp1) = tw['from'], tw['to']
        worst, n = 0.0, tw['duration']
        for k in range(1, n):
            e = next((x for x in fr[tw['start'] + k] if x['depth'] == depth), None)
            if e is None:
                continue
            got = tp_of(e, tp0)
            if pts is None:      # a straight tween of the transformation point
                q = progress(k, n, tw['attrs'], tw['ease'])
                a, b = apply(m0, tp0), apply(m1, tp1)
                want = (a[0] + (b[0] - a[0]) * q, a[1] + (b[1] - a[1]) * q)
            else:
                want = pts[k][0]
            err = dist(want, got)
            frames += 1
            exact += (math.floor(want[0] + 0.5) == got[0] and math.floor(want[1] + 0.5) == got[1])
            worst = max(worst, err)
        curved = kind == 'guided' and any(s[0] == 'Q' for s in tw['segs'])
        rows.append((tw, kind + (' (curved guide)' if curved else ''), worst))
    print('%d guided tweens, %d matched, %d not matched; %d in-between frames, %d exact after rounding to twips (%.1f%%)' % (
        len(tweens), len(rows), unmatched, frames, exact, 100.0 * exact / max(frames, 1)))
    kinds = {}
    for tw, kind, worst in rows:
        kinds.setdefault(kind, []).append(worst)
    for kind, ws in sorted(kinds.items()):
        ws.sort()
        print('  %-50s %3d tweens, max error %.2f twips, median %.2f' % (kind, len(ws), ws[-1], ws[len(ws) // 2]))
    if not quiet:
        for tw, kind, worst in rows:
            if verbose or worst > 1.0:
                print('  %-16s %-8s start=%-3d n=%-3d %-48s max error %8.2f' % (
                    tw['name'] or '-', (tw['symbol'] or 'scene')[:8], tw['start'], tw['duration'], kind, worst))


if __name__ == '__main__':
    main()
