"""Writes the guide probe builders NAME.jsfl in this folder.

usage: python make-builders.py

Each builder is a standalone JSFL file (build.ps1 prepends only the path
prelude): its header comment from this script, the helpers in
_helpers.jsfl, then its cases. Edit this script or _helpers.jsfl and rerun
it rather than editing the generated builders. Writes ASCII with LF.
"""
import os
OUT = os.path.dirname(os.path.abspath(__file__))
HELPERS = open(os.path.join(OUT, '_helpers.jsfl'), encoding='ascii').read()


def write(name, header, body, w, h):
    s = (header.strip() + '\nvar NAME = "%s";\n' % name + HELPERS + 'try {\n  setup(%d, %d);\n' % (w, h) + body +
         '  finish();\n} catch (e) { FAILS.push("top: " + e); log("ERROR: " + e); }\ndone();\n')
    s.encode('ascii')
    open(os.path.join(OUT, name + '.jsfl'), 'w', encoding='ascii', newline='\n').write(s)


def fmt(v):
    return ('%.2f' % v).rstrip('0').rstrip('.')


class Probe:
    def __init__(self, cw, ch, cols):
        self.cw, self.ch, self.cols, self.cases = cw, ch, cols, []

    def add(self, nm, segs, p0, p1, props='{}', extra='', item=None):
        i = len(self.cases)
        x, y = (i % self.cols) * self.cw, (i // self.cols) * self.ch
        ss = []
        for s in segs:
            vals = [fmt(v + (x if k % 2 == 0 else y)) for k, v in enumerate(s[1:])]
            ss.append('[' + ', '.join(['"%s"' % s[0]] + vals) + ']')
        it = 'item: "%s", ' % item if item else ''
        self.cases.append('  gcase("%s", {%sp0: [%s, %s], p1: [%s, %s], segs: [%s], %sprops: %s});' % (
            nm, it, fmt(p0[0] + x), fmt(p0[1] + y), fmt(p1[0] + x), fmt(p1[1] + y), ', '.join(ss), extra, props))

    def body(self):
        return '\n'.join(self.cases) + '\n'


# ---------------- offpath
hdr = """// Guide probe: offpath (run with tools/oracle/fixtures/guide-probes/build.ps1 -Names offpath)
// Keyframes off the guide path: how far off a keyframe may be and still sit
// on the guide, whether "snap" matters, keyframes before or beyond the
// path's ends, keyframes in the middle of the path, a backwards tween, a
// diagonal path and the Corner symbol. Each case: an 80 px guide line in a
// 100x50 cell, one Dot tweened over frames 0-40 (helpers: _helpers.jsfl).
// snapdist refines the distances."""
P = Probe(100, 50, 8)


def line_case(nm, dp0, dp1, props='{}', diag=False, item=None, length=80):
    if diag:
        a, b = (10, 40), (90, 10)
    else:
        a, b = (10, 25), (10 + length, 25)
    P.add(nm, [('M',) + a, ('L',) + b], (a[0] + dp0[0], a[1] + dp0[1]), (b[0] + dp1[0], b[1] + dp1[1]), props, item=item)


for d in (0.5, 1, 1.5, 2, 2.5, 3, 4, 5, 6, 8, 10, 15):
    line_case('s_on_%s' % str(d).replace('.', '_'), (0, d), (0, 0))
for d in (1, 2, 3, 5, 10):
    line_case('s_off_%s' % d, (0, d), (0, 0), '{motionTweenSnap: false}')
for d in (1, 2, 3, 5, 10):
    line_case('e_on_%s' % d, (0, 0), (0, -d))
line_case('both_3', (0, 3), (0, -3))
line_case('both_6', (0, 6), (0, -6))
line_case('before_2', (-2, 0), (0, 0))
line_case('before_6', (-6, 0), (0, 0))
line_case('beyond_2', (0, 0), (2, 0))
line_case('beyond_6', (0, 0), (6, 0))
line_case('mid_start', (32, 0), (0, 0))
line_case('mid_start_off', (32, 10), (0, 0))
line_case('backwards', (56, 0), (-64, 0))
line_case('diag_2', (1.2, 1.6), (0, 0), diag=True)
line_case('diag_8', (4.8, 6.4), (0, 0), diag=True)
line_case('corner_on', (0, 0), (0, 0), item='Corner')
write('offpath', hdr, P.body(), 900, 300)

# ---------------- snapdist
hdr = """// Guide probe: snapdist (run with tools/oracle/fixtures/guide-probes/build.ps1 -Names snapdist)
// Refines offpath: start offsets between 3 and 4 px and diagonal ones, how
// far off the end keyframe may be before Flash 8 stops using the guide
// (perpendicular and beyond the end, on an 80 px and a 300 px line), large
// start offsets, and an eased tween with an offset. One Dot per 100x80 cell,
// frames 0-40 (helpers: _helpers.jsfl)."""
P = Probe(100, 80, 8)
for d in (3.25, 3.5, 3.75):
    line_case('s_on_%s' % str(d).replace('.', '_'), (0, d), (0, 0))
line_case('diag45_3_5', (2.5, 2.5), (0, 0))
line_case('diag45_2_6', (2.6, 2.6), (0, 0))
for d in (4, 20, 30, 40, 50):
    line_case('e_on_%s' % d, (0, 0), (0, -d))
line_case('s_on_20', (0, 20), (0, 0))
line_case('s_on_40', (0, 40), (0, 0))
line_case('before_20', (-20, 0), (0, 0))
line_case('beyond_20', (0, 0), (20, 0))
line_case('beyond_40', (0, 0), (40, 0))
line_case('ease_off', (0, 10), (0, 0), '{tweenEasing: -100}')
line_case('long_e40', (0, 0), (0, -40), length=300)
write('snapdist', hdr, P.body(), 900, 240)

# ---------------- graph
hdr = '''// Guide probe: graph (run with tools/oracle/fixtures/guide-probes/build.ps1 -Names graph)
// Guide paths that are not one simple open stroke: a self-crossing polyline
// (Flash splits the crossing edges), two crossings, a T junction (to the far
// end and into the branch), two separate strokes, closed squares (drawn
// both ways round, short way clockwise and anticlockwise, starting mid-side),
// circles (short way both ways and past the half), a loop with a tail, two
// separate crossing strokes, a fork and the crossing drawn the other way.
// One Dot per case, frames 0-40, in 200x150 cells (helpers: _helpers.jsfl).'''
P = Probe(200, 150, 4)
SQ = [('M', 50, 25), ('L', 150, 25), ('L', 150, 125), ('L', 50, 125), ('L', 50, 25)]
P.add('cross', [('M', 20, 20), ('L', 180, 130), ('L', 172, 18), ('L', 26, 136)], (20, 20), (26, 136))
P.add('cross2', [('M', 20, 130), ('L', 20, 20), ('L', 130, 130), ('L', 185, 60), ('L', 120, 15), ('L', 45, 120)], (20, 130), (45, 120))
P.add('tee_end', [('M', 20, 75), ('L', 180, 75), ('M', 110, 75), ('L', 110, 140)], (20, 75), (180, 75))
P.add('tee_branch', [('M', 20, 75), ('L', 180, 75), ('M', 110, 75), ('L', 110, 140)], (20, 75), (110, 140))
P.add('disjoint', [('M', 20, 40), ('L', 180, 40), ('M', 20, 110), ('L', 180, 110)], (20, 40), (180, 110))
P.add('square_cw', SQ, (50, 25), (150, 50))
P.add('square_ccw', SQ, (50, 25), (50, 100))
P.add('square_rev', [('M', 50, 25), ('L', 50, 125), ('L', 150, 125), ('L', 150, 25), ('L', 50, 25)], (50, 25), (150, 50))
P.add('circle_cw', [('O', 50, 25, 150, 125)], (100, 25), (150, 75))
P.add('circle_ccw', [('O', 50, 25, 150, 125)], (100, 25), (50, 75))
P.add('circle_far', [('O', 50, 25, 150, 125)], (100, 25), (82.9, 121.98))
P.add('lasso', [('M', 20, 140), ('L', 100, 100), ('L', 160, 40), ('L', 60, 20), ('L', 100, 100)], (20, 140), (160, 40))
P.add('x_two', [('M', 20, 20), ('L', 180, 130), ('M', 25, 135), ('L', 175, 15)], (20, 20), (25, 135))
P.add('fork', [('M', 100, 140), ('L', 100, 80), ('L', 40, 20), ('M', 100, 80), ('L', 160, 20)], (100, 140), (160, 20))
P.add('square_mid', SQ, (100, 25), (150, 100))
P.add('cross_rev', [('M', 26, 136), ('L', 172, 18), ('L', 180, 130), ('L', 20, 20)], (20, 20), (26, 136))
write('graph', hdr, P.body(), 800, 600)

# ---------------- orient
hdr = '''// Guide probe: orient (run with tools/oracle/fixtures/guide-probes/build.ps1 -Names orient)
// Orient to path on polyline guides (exact tangents): keyframes unrotated,
// rotated (30 -> -20 degrees), rotate clockwise x1 and none, the reverse
// direction, a spiral that turns more than 360 degrees, a scaled end, ease
// -100, the Corner symbol, a straight line with rotated keyframes, the same
// without orient, a line drawn right to left, keyframes rotated 170 and
// -170 degrees, and a curve. One case per 200x150 cell, frames 0-40
// (helpers: _helpers.jsfl).'''
P = Probe(200, 150, 4)
PL = [('M', 20, 120), ('L', 60, 30), ('L', 140, 30), ('L', 185, 120)]
O = '{motionTweenOrientToPath: true}'
P.add('poly', PL, (20, 120), (185, 120), O)
P.add('poly_rot', PL, (20, 120), (185, 120), O,
      'start: function (el) { doc.rotateSelection(30); }, end: function (el) { doc.rotateSelection(-20); }, ')
P.add('poly_cw', PL, (20, 120), (185, 120), '{motionTweenOrientToPath: true, motionTweenRotate: "clockwise", motionTweenRotateTimes: 1}')
P.add('poly_none', PL, (20, 120), (185, 120), '{motionTweenOrientToPath: true, motionTweenRotate: "none"}')
P.add('poly_rev', PL, (185, 120), (20, 120), O)
P.add('spiral', [('M', 100, 75), ('L', 130, 75), ('L', 130, 105), ('L', 70, 105), ('L', 70, 45), ('L', 160, 45), ('L', 160, 135),
                 ('L', 40, 135), ('L', 40, 15)], (100, 75), (40, 15), O)
P.add('poly_scale', PL, (20, 120), (185, 120), O, 'end: function (el) { doc.scaleSelection(2, 2); }, ')
P.add('poly_ease', PL, (20, 120), (185, 120), '{motionTweenOrientToPath: true, tweenEasing: -100}')
P.add('poly_corner', PL, (20, 120), (185, 120), O, item='Corner')
P.add('line_rot', [('M', 20, 75), ('L', 180, 75)], (20, 75), (180, 75), O,
      'start: function (el) { doc.rotateSelection(10); }, end: function (el) { doc.rotateSelection(100); }, ')
P.add('line_rot_plain', [('M', 20, 75), ('L', 180, 75)], (20, 75), (180, 75), '{}',
      'start: function (el) { doc.rotateSelection(10); }, end: function (el) { doc.rotateSelection(100); }, ')
P.add('line_flip', [('M', 180, 75), ('L', 20, 75)], (20, 75), (180, 75), O)
P.add('poly_rot_big', PL, (20, 120), (185, 120), O,
      'start: function (el) { doc.rotateSelection(170); }, end: function (el) { doc.rotateSelection(-170); }, ')
P.add('curve_orient', [('M', 20, 130), ('Q', 40, 10, 185, 120)], (20, 130), (185, 120), O)
write('orient', hdr, P.body(), 800, 600)

# ---------------- curves
hdr = '''// Guide probe: curves (run with tools/oracle/fixtures/guide-probes/build.ps1 -Names curves)
// How the tween moves along curved guides: single quadratics of several
// shapes (symmetric, shallow, control near either end, almost straight, a
// hairpin), a cubic (Flash splits it into quadratics), an S of two
// quadratics, a quadratic drawn the other way, the same tweened backwards,
// a line followed by a quadratic, and keyframes off the curve. One Dot per
// 200x150 cell, frames 0-40 (helpers: _helpers.jsfl).'''
P = Probe(200, 150, 4)
P.add('q_sym', [('M', 20, 130), ('Q', 100, 10, 180, 130)], (20, 130), (180, 130))
P.add('q_shallow', [('M', 20, 100), ('Q', 100, 60, 180, 100)], (20, 100), (180, 100))
P.add('q_left', [('M', 20, 130), ('Q', 25, 20, 180, 130)], (20, 130), (180, 130))
P.add('q_right', [('M', 20, 130), ('Q', 175, 20, 180, 130)], (20, 130), (180, 130))
P.add('q_flat', [('M', 20, 75), ('Q', 60, 70, 180, 75)], (20, 75), (180, 75))
P.add('q_hairpin', [('M', 20, 140), ('Q', 100, 0, 45, 140)], (20, 140), (45, 140))
P.add('cubic', [('M', 20, 130), ('C', 60, 20, 140, 20, 180, 130)], (20, 130), (180, 130))
P.add('s_curve', [('M', 20, 120), ('Q', 50, 20, 90, 70), ('Q', 150, 140, 185, 30)], (20, 120), (185, 30))
P.add('q_left_drawn_rev', [('M', 180, 130), ('Q', 25, 20, 20, 130)], (20, 130), (180, 130))
P.add('q_left_back', [('M', 20, 130), ('Q', 25, 20, 180, 130)], (180, 130), (20, 130))
P.add('line_then_q', [('M', 20, 130), ('L', 60, 130), ('Q', 120, 20, 180, 130)], (20, 130), (180, 130))
P.add('q_left_off', [('M', 20, 130), ('Q', 25, 20, 180, 130)], (20, 136), (180, 124))
write('curves', hdr, P.body(), 800, 450)
# ---------------- attach
hdr = """// Guide probe: attach (run with tools/oracle/fixtures/guide-probes/build.ps1 -Names attach)
// When Flash 8 uses a guide at all: a T entered from its slanted branch (to
// the end the walk reaches, and to the other end), both keyframes 4 px and
// 10 px off a line, two strokes that share an end point, two strokes with
// a 2 px gap, a fork entered from a branch, and keyframes diagonally before
// the start (2.5, 2.75 and 3 px each way: is the distance Euclidean?). One
// Dot per 200x150 cell, frames 0-40 (helpers: _helpers.jsfl)."""
P = Probe(200, 150, 4)
TEE = [('M', 20, 75), ('L', 180, 75), ('M', 110, 75), ('L', 140, 140)]
P.add('tee_in_reach', TEE, (140, 140), (20, 75))
P.add('tee_in_other', TEE, (140, 140), (180, 75))
P.add('both_off_4', [('M', 20, 75), ('L', 180, 75)], (20, 79), (180, 71))
P.add('both_off_10', [('M', 20, 75), ('L', 180, 75)], (20, 85), (180, 65))
P.add('touching', [('M', 20, 75), ('L', 100, 75), ('M', 100, 75), ('L', 180, 40)], (20, 75), (180, 40))
P.add('gap_2', [('M', 20, 75), ('L', 98, 75), ('M', 100, 75), ('L', 180, 40)], (20, 75), (180, 40))
P.add('fork_branch', [('M', 100, 140), ('L', 100, 80), ('L', 40, 20), ('M', 100, 80), ('L', 175, 30)], (40, 20), (100, 140))
P.add('fork_across', [('M', 100, 140), ('L', 100, 80), ('L', 40, 20), ('M', 100, 80), ('L', 175, 30)], (40, 20), (175, 30))
P.add('before_d2_5', [('M', 20, 75), ('L', 180, 75)], (17.5, 72.5), (180, 75))
P.add('before_d2_75', [('M', 20, 75), ('L', 180, 75)], (17.25, 72.25), (180, 75))
P.add('before_d3', [('M', 20, 75), ('L', 180, 75)], (17, 72), (180, 75))
P.add('start_off_end_branch', TEE, (20, 85), (140, 140))
write('attach', hdr, P.body(), 800, 450)
# ---------------- offset
hdr = """// Guide probe: offset (run with tools/oracle/fixtures/guide-probes/build.ps1 -Names offset)
// On a straight guide, a keyframe that kept its offset from the path could
// not be told from a guide that is not used (both are a straight tween).
// Here the guides bend: one keyframe 5, 10 or 40 px off an L-shaped
// polyline or a curve while the other is on it, both off, and an offset
// start in the middle of the path.
// One Dot per 200x150 cell, frames 0-40 (helpers: _helpers.jsfl)."""
P = Probe(200, 150, 4)
ELL = [('M', 20, 130), ('L', 20, 30), ('L', 180, 30)]
P.add('ell_s5', ELL, (15, 130), (180, 30))
P.add('ell_s10', ELL, (10, 130), (180, 30))
P.add('ell_s40', ELL, (20, 170), (180, 30))
P.add('ell_e5', ELL, (20, 130), (180, 25))
P.add('ell_e10', ELL, (20, 130), (180, 20))
P.add('ell_both10', ELL, (10, 130), (180, 20))
P.add('ell_mid10', ELL, (30, 90), (180, 30))
P.add('quad_e10', [('M', 20, 130), ('Q', 40, 20, 180, 120)], (20, 130), (180, 110))
write('offset', hdr, P.body(), 800, 300)
print('wrote', ', '.join(n + '.jsfl' for n in ('offpath', 'snapdist', 'graph', 'orient', 'curves', 'attach', 'offset')))
