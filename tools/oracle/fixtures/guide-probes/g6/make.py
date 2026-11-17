"""Writes the builders of the G6 curve-timing probes (motion guides).

usage: python -I make.py [OUT_DIR]

Synthetic documents, our own geometry: quadratics, lines and cubics drawn
as motion guides, with a clip tweened along each (MANIFEST.md, "How Flash 8
publishes motion guides", the timing). Each builder is a modified copy of
../_helpers.jsfl (frame count per probe, per-case end keyframe `n`, custom
ease) plus its cases, written to OUT_DIR (default target/oracle/g6 in the
repository). build.ps1 runs them in Flash 8; the fixtures
tests/fixtures/guide-probes/g6a to g6g are copies of its outputs
(MANIFEST.md, "guide-probes").
"""
import math
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.abspath(os.path.join(HERE, "..", "..", "..", "..", ".."))
OUT = os.path.abspath(sys.argv[1]) if len(sys.argv) > 1 else os.path.join(REPO, "target", "oracle", "g6")
HELPERS = open(os.path.join(HERE, "..", "_helpers.jsfl"), encoding="ascii").read()


def helpers(frames):
    h = HELPERS.replace('var FRAMES = 41;', 'var FRAMES = %d;' % frames)
    old = [('key(name, LAST);', 'key(name, E);'), ('el = sel(name, LAST);\n    if (o.end) { o.end(el); el = sel(name, LAST); }',
                                                    'el = sel(name, E);\n    if (o.end) { o.end(el); el = sel(name, E); }'),
           ('desc(sel(name, LAST));', 'desc(sel(name, E));'), ('tween(name, 0, LAST, o.props || {});', 'tween(name, 0, E, o.props || {});'),
           ('trail("layer"); newLayer(name);', 'var E = o.n || LAST; trail("layer"); newLayer(name);'),
           ('trail("tween"); var tw = tween(name, 0, E, o.props || {});',
            'trail("tween"); var tw = tween(name, 0, E, o.props || {});\n    if (o.ease) { var ff = doc.getTimeline().layers[layerIndex(doc.getTimeline(), name)].frames[0]; '
            'ff.hasCustomEase = true; ff.useSingleEaseCurve = true; ff.setCustomEase("all", o.ease); tw += " custom=" + ff.getCustomEase("all").length; }')]
    for a, b in old:
        assert a in h, a
        h = h.replace(a, b, 1)
    return h


def fmt(v):
    return ('%.2f' % v).rstrip('0').rstrip('.')


class Probe:
    def __init__(self, name, w, h, frames):
        self.name, self.w, self.h, self.frames, self.cases = name, w, h, frames, []

    def add(self, nm, segs, p0, p1, n, ox=0, oy=0, rot=0, scale=1.0, centre=None, props='{}', extra=''):
        """segs in local coords; transform: scale and rotate about centre, then translate by (ox, oy)."""
        if centre is None:
            centre = (100, 75)
        c, s = math.cos(math.radians(rot)), math.sin(math.radians(rot))

        def xf(x, y):
            x, y = (x - centre[0]) * scale, (y - centre[1]) * scale
            return (centre[0] + c * x - s * y + ox, centre[1] + s * x + c * y + oy)
        ss = []
        for sg in segs:
            pts = [xf(sg[i], sg[i + 1]) for i in range(1, len(sg), 2)]
            vals = [fmt(v) for p in pts for v in p]
            ss.append('[' + ', '.join(['"%s"' % sg[0]] + vals) + ']')
        a, b = xf(*p0), xf(*p1)
        self.cases.append('  gcase("%s", {p0: [%s, %s], p1: [%s, %s], segs: [%s], n: %d, %sprops: %s});' % (
            nm, fmt(a[0]), fmt(a[1]), fmt(b[0]), fmt(b[1]), ', '.join(ss), n, extra, props))

    def write(self):
        hdr = '// G6 probe %s (curve timing along motion guides).\nvar NAME = "%s";\n' % (self.name, self.name)
        s = hdr + helpers(self.frames) + 'try {\n  setup(%d, %d);\n' % (self.w, self.h) + '\n'.join(self.cases) + \
            '\n  finish();\n} catch (e) { FAILS.push("top: " + e); log("ERROR: " + e); }\ndone();\n'
        s.encode('ascii')
        os.makedirs(OUT, exist_ok=True)
        with open(os.path.join(OUT, self.name + '.jsfl'), 'w', encoding='ascii', newline='\n') as fh:
            fh.write(s)
        print('wrote', self.name, len(self.cases), 'cases')


SYM = [('M', 20, 130), ('Q', 100, 10, 180, 130)]
FLAT = [('M', 20, 75), ('Q', 60, 70, 180, 75)]
HAIR = [('M', 20, 140), ('Q', 100, 0, 45, 140)]
LEFT = [('M', 20, 130), ('Q', 25, 20, 180, 130)]
DEG4 = [('M', 20, 75), ('Q', 60, 75, 180, 75)]       # collinear, control at 1/4
DEG8 = [('M', 20, 75), ('Q', 40, 75, 180, 75)]       # collinear, control at 1/8

# ---- g6a: frame count and dense sampling (161 frames)
P = Probe('g6a', 1000, 600, 161)
cells = [(x * 200, y * 150) for y in range(4) for x in range(5)]
ci = iter(cells)
for n in (10, 20, 40, 80, 160):
    ox, oy = next(ci)
    P.add('sym_n%d' % n, SYM, (20, 130), (180, 130), n, ox, oy)
for n in (20, 160):
    ox, oy = next(ci)
    P.add('flat_n%d' % n, FLAT, (20, 75), (180, 75), n, ox, oy)
for n in (40, 160):
    ox, oy = next(ci)
    P.add('hair_n%d' % n, HAIR, (20, 140), (45, 140), n, ox, oy)
for n in (40, 160):
    ox, oy = next(ci)
    P.add('left_n%d' % n, LEFT, (20, 130), (180, 130), n, ox, oy)
for n in (40, 160):
    ox, oy = next(ci)
    P.add('deg4_n%d' % n, DEG4, (20, 75), (180, 75), n, ox, oy)
ox, oy = next(ci)
P.add('deg8_n160', DEG8, (20, 75), (180, 75), 160, ox, oy)
P.write()

# ---- g6b: scale and rotation (41 frames)
P = Probe('g6b', 1600, 1200, 41)
P.add('sym_s05', SYM, (20, 130), (180, 130), 40, 0, 0, scale=0.5)
P.add('sym_s2', SYM, (20, 130), (180, 130), 40, 200, 75, scale=2.0)
P.add('sym_s3', SYM, (20, 130), (180, 130), 40, 700, 150, scale=3.0)
x0 = 0
for i, r in enumerate((0, 30, 45, 90, 135, 180, 225, 270, 315)):
    ox, oy = (i % 5) * 220, 520 + (i // 5) * 220
    P.add('left_r%d' % r, LEFT, (20, 130), (180, 130), 40, ox, oy, rot=r)
P.add('sym_r90', SYM, (20, 130), (180, 130), 40, 1100, 740, rot=90)
P.add('sym_r45', SYM, (20, 130), (180, 130), 40, 1300, 740, rot=45)
P.add('flat_r90', FLAT, (20, 75), (180, 75), 40, 1100, 960, rot=90)
P.add('hair_r90', HAIR, (20, 140), (45, 140), 40, 1300, 960, rot=90)
P.write()

# ---- g6c: collinear quads (1-D parameterisation effect), 161 frames
P = Probe('g6c', 1000, 800, 161)
row = 0
def lin(nm, c, n=160, length=160, p_rev=False, vertical=False, slot=None):
    global row
    ox, oy = (slot[0], slot[1]) if slot else (0, row * 40)
    if slot is None:
        row += 1
    x0, x1 = 20, 20 + length
    cx = x0 + c * length
    segs = [('M', x0, 30), ('Q', cx, 30, x1, 30)]
    p0, p1 = ((x1, 30), (x0, 30)) if p_rev else ((x0, 30), (x1, 30))
    if vertical:
        segs = [('M', 30, x0), ('Q', 30, cx, 30, x1)]
        p0, p1 = ((30, p0[0]), (30, p1[0]))
    P.add(nm, segs, p0, p1, n, ox, oy, centre=(0, 0))
for c in (0.0625, 0.125, 0.25, 0.375, 0.625, 0.75, 0.875, 0.9375):
    lin('c%04d' % int(c * 10000), c)
lin('c2500_back', 0.25, p_rev=True)
lin('c7500_back', 0.75, p_rev=True)
lin('c2500_L320', 0.25, length=320)
lin('c2500_L640', 0.25, length=640)
for n in (10, 20, 80):
    lin('c2500_n%d' % n, 0.25, n=n)
lin('c1250_n40', 0.125, n=40)
lin('c2500_vert', 0.25, vertical=True, slot=(900, 0))
P.write()

# ---- g6d: ease, mid-path and backward keyframes, off-path start, quad then line, short tweens,
#      scaled and rotated instances, dense multi-quad paths (161 frames)
P = Probe('g6d', 1000, 750, 161)
cells = iter([(x * 200, y * 150) for y in range(5) for x in range(5)])
def B(seg, t):
    (x0, y0), (cx, cy), (x1, y1) = (seg[0][1], seg[0][2]), (seg[1][1], seg[1][2]), (seg[1][3], seg[1][4])
    u = 1 - t
    return (round(u * u * x0 + 2 * u * t * cx + t * t * x1, 2), round(u * u * y0 + 2 * u * t * cy + t * t * y1, 2))
for e in (-100, -50, 50, 100):
    ox, oy = next(cells)
    P.add('sym_ease%+d' % e, SYM, (20, 130), (180, 130), 40, ox, oy, props='{tweenEasing: %d}' % e)
for e in (-100, 100):
    ox, oy = next(cells)
    P.add('left_ease%+d' % e, LEFT, (20, 130), (180, 130), 40, ox, oy, props='{tweenEasing: %d}' % e)
ox, oy = next(cells); P.add('left_mid_start', LEFT, B(LEFT, 0.3), (180, 130), 40, ox, oy)
ox, oy = next(cells); P.add('left_mid_end', LEFT, (20, 130), B(LEFT, 0.7), 40, ox, oy)
ox, oy = next(cells); P.add('left_mid_both', LEFT, B(LEFT, 0.2), B(LEFT, 0.8), 40, ox, oy)
ox, oy = next(cells); P.add('left_back', LEFT, B(LEFT, 0.5), B(LEFT, 0.1), 40, ox, oy)
ox, oy = next(cells); P.add('sym_back', SYM, B(SYM, 0.4), B(SYM, 0.08), 40, ox, oy)
ox, oy = next(cells); P.add('sym_off_start', SYM, (17, 132), (180, 130), 40, ox, oy)
ox, oy = next(cells); P.add('q_then_line', [('M', 20, 130), ('Q', 60, 20, 120, 60), ('L', 180, 60)], (20, 130), (180, 60), 40, ox, oy)
ox, oy = next(cells); P.add('left_n3', LEFT, (20, 130), (180, 130), 3, ox, oy)
ox, oy = next(cells); P.add('left_n5', LEFT, (20, 130), (180, 130), 5, ox, oy)
END = 'end: function (el) { doc.scaleSelection(2, 2); doc.rotateSelection(90); }, '
ox, oy = next(cells); P.add('combo_line', [('M', 20, 75), ('L', 180, 75)], (20, 75), (180, 75), 40, ox, oy, extra=END)
ox, oy = next(cells); P.add('combo_sym160', SYM, (20, 130), (180, 130), 160, ox, oy, extra=END)
ox, oy = next(cells); P.add('cubic_n160', [('M', 20, 130), ('C', 60, 20, 140, 20, 180, 130)], (20, 130), (180, 130), 160, ox, oy)
ox, oy = next(cells); P.add('s_n160', [('M', 20, 120), ('Q', 50, 20, 90, 70), ('Q', 150, 140, 185, 30)], (20, 120), (185, 30), 160, ox, oy)
ox, oy = next(cells); P.add('hair_ease100', HAIR, (20, 140), (45, 140), 40, ox, oy, props='{tweenEasing: 100}')
P.write()

# ---- g6f: custom eases (q going back), backward travel across segments, end mid-path on an
#      earlier segment (41 frames)
P = Probe('g6f', 1000, 450, 41)
cells = iter([(x * 200, y * 150) for y in range(3) for x in range(5)])
def EZ(pts):
    return 'ease: [' + ', '.join('{x: %s, y: %s}' % (fmt(a), fmt(b)) for a, b in pts) + '], '
DIP = [(0, 0), (0.1, 0.4), (0.2, 0.6), (0.5, 0.5), (0.7, 0.4), (0.9, 0.9), (1, 1)]
BIGDIP = [(0, 0), (0.1, 0.9), (0.2, 0.9), (0.35, 0.8), (0.5, 0.1), (0.7, 0.1), (1, 1)]
STEEP = [(0, 0), (0, 1), (0.2, 1), (1, 1)]
ox, oy = next(cells); P.add('sym_dip', SYM, (20, 130), (180, 130), 40, ox, oy, extra=EZ(DIP))
ox, oy = next(cells); P.add('left_dip', LEFT, (20, 130), (180, 130), 40, ox, oy, extra=EZ(DIP))
ox, oy = next(cells); P.add('left_bigdip', LEFT, (20, 130), (180, 130), 40, ox, oy, extra=EZ(BIGDIP))
ox, oy = next(cells); P.add('hair_bigdip', HAIR, (20, 140), (45, 140), 40, ox, oy, extra=EZ(BIGDIP))
ox, oy = next(cells); P.add('left_steep', LEFT, (20, 130), (180, 130), 40, ox, oy, extra=EZ(STEEP))
S2 = [('M', 20, 120), ('Q', 50, 20, 90, 70), ('Q', 150, 140, 185, 30)]
def Bq(p0, c, p1, t):
    u = 1 - t
    return (round(u * u * p0[0] + 2 * u * t * c[0] + t * t * p1[0], 2), round(u * u * p0[1] + 2 * u * t * c[1] + t * t * p1[1], 2))
ox, oy = next(cells); P.add('s_back_cross', S2, Bq((90, 70), (150, 140), (185, 30), 0.05), Bq((20, 120), (50, 20), (90, 70), 0.4), 40, ox, oy)
CUB = [('M', 20, 130), ('C', 60, 20, 140, 20, 180, 130)]
ox, oy = next(cells); P.add('cubic_to_mid', CUB, (20, 130), (82.08, 50.8), 40, ox, oy)
ox, oy = next(cells); P.add('s_mid_mid', S2, Bq((20, 120), (50, 20), (90, 70), 0.3), Bq((90, 70), (150, 140), (185, 30), 0.6), 40, ox, oy)
P.write()

# ---- g6g: plateaus in the progress (does the walker creep or restart?), a dip with a mid-path
#      start (where does a restart go?) (41 frames)
P = Probe('g6g', 1000, 300, 41)
cells = iter([(x * 200, y * 150) for y in range(2) for x in range(5)])
PLAT = [(0, 0), (0.1, 0.17), (0.2, 0.33), (0.3, 0.5), (0.4, 0.5), (0.5, 0.5), (0.6, 0.5), (0.7, 0.67), (0.8, 0.83), (1, 1)]
RIGHT = [('M', 20, 130), ('Q', 175, 20, 180, 130)]
D75 = [('M', 20, 75), ('Q', 140, 75, 180, 75)]
D25 = [('M', 20, 75), ('Q', 60, 75, 180, 75)]
ox, oy = next(cells); P.add('c2500_plateau', D25, (20, 75), (180, 75), 40, ox, oy, extra=EZ(PLAT))
ox, oy = next(cells); P.add('c7500_plateau', D75, (20, 75), (180, 75), 40, ox, oy, extra=EZ(PLAT))
ox, oy = next(cells); P.add('right_plateau', RIGHT, (20, 130), (180, 130), 40, ox, oy, extra=EZ(PLAT))
ox, oy = next(cells); P.add('left_plateau', LEFT, (20, 130), (180, 130), 40, ox, oy, extra=EZ(PLAT))
ox, oy = next(cells); P.add('hair_plateau', HAIR, (20, 140), (45, 140), 40, ox, oy, extra=EZ(PLAT))
ox, oy = next(cells); P.add('left_mid_dip', LEFT, B(LEFT, 0.3), (180, 130), 40, ox, oy, extra=EZ(BIGDIP))
ox, oy = next(cells); P.add('right_mid_dip', RIGHT, B(RIGHT, 0.4), (180, 130), 40, ox, oy, extra=EZ(BIGDIP))
P.write()
