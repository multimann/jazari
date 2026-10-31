"""Checks a model of motion-guide tweens against a published SWF.

usage: python guide-check.py XFL_DIR FILE.swf [--match name|position]
                             [--quiet] [--verbose] [--curve-steps N]

Reads every classic motion tween on a guided layer of the XFL (a layer whose
parentLayerIndex leads, through folders, to a guide layer), computes where
the model puts the instance's transformation point on each in-between frame
and compares it with the matrices the SWF holds for that instance (root or
sprite timeline). The model is the one in tests/fixtures/MANIFEST.md, "How
Flash 8 publishes motion guides":

- the guide is the stroked edges of the guide layer's keyframe at the
  tween's first frame, each DOMShape's matrix applied (style-less Animate
  `cubics` edges are skipped);
- the walk starts at the end point nearest the start keyframe and at each
  vertex takes the unused edge that turns least; a closed loop has no end
  point and is travelled the shorter way;
- the guide is used only when both keyframes' transformation points are
  closer than 80 twips to it and the edges nearest to them are both on the
  walk; each then sits on the walk at its nearest point. Otherwise the
  tween ignores the guide (a straight tween, as without a guide);
- the tween's eased 16.16 progress q moves the point from the start's arc
  length to the end's: s = s0 + (s1 - s0) * q (curves are flattened finely
  and measured by arc length, which Flash 8 does not quite do).

--match name pairs tweens and SWF instances by instance name (the fixtures);
--match position pairs each symbol timeline with the sprite that has the
same frame count and the start keyframes' translations on its first frame
(files without instance names). --quiet prints counts and errors only, never
names or coordinates (for private samples). Errors are in twips.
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


def frames_of(layer):
    out = []
    for f in layer.findall(NS + 'frames/' + NS + 'DOMFrame'):
        els = f.find(NS + 'elements')
        out.append({'index': int(f.get('index')), 'duration': int(f.get('duration', 1)),
                    'attrs': dict(f.attrib), 'elements': list(els) if els is not None else []})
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
                       'duration': f['duration'], 'attrs': f['attrs'], 'segs': segs,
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


class Path:
    """A chain flattened into points with cumulative arc length."""

    def __init__(self, chain, steps):
        self.pts, self.seg_of = [], []
        for si, s in enumerate(chain):
            n = 1 if s[0] == 'L' else steps
            p = [qpt(s, i / n) for i in range(n + 1)]
            if self.pts:
                p = p[1:]
            self.pts += p
            self.seg_of += [si] * len(p)
        self.cum = [0.0]
        for a, b in zip(self.pts, self.pts[1:]):
            self.cum.append(self.cum[-1] + dist(a, b))
        self.length = self.cum[-1]
        self.closed = len(self.pts) > 2 and dist(self.pts[0], self.pts[-1]) < 0.5

    def at(self, s):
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

    def project(self, p):
        best = (float('inf'), 0.0)
        for i, (a, b) in enumerate(zip(self.pts, self.pts[1:])):
            dx, dy = b[0] - a[0], b[1] - a[1]
            L2 = dx * dx + dy * dy
            u = 0.0 if L2 == 0 else max(0.0, min(1.0, ((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / L2))
            d = dist(p, (a[0] + u * dx, a[1] + u * dy))
            if d < best[0] - 1e-9:
                best = (d, self.cum[i] + u * math.sqrt(L2))
        return best[1], best[0]


def nearest_edge(segs, p, steps):
    best = (float('inf'), None)
    for i, s in enumerate(segs):
        n = 1 if s[0] == 'L' else steps
        pts = [qpt(s, k / n) for k in range(n + 1)]
        for a, b in zip(pts, pts[1:]):
            dx, dy = b[0] - a[0], b[1] - a[1]
            L2 = dx * dx + dy * dy
            u = 0.0 if L2 == 0 else max(0.0, min(1.0, ((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / L2))
            d = dist(p, (a[0] + u * dx, a[1] + u * dy))
            if d < best[0]:
                best = (d, i)
    return best


def progress(k, n, attrs):
    """Flash 8's eased 16.16 progress (classic ease, XFL sign as JPEXS writes it)."""
    t = math.floor(k * 65536 / n + 0.5)
    ease = -float(attrs.get('acceleration', 0))
    s = math.floor(ease * 65536 / 100 + 0.5)
    t2 = math.floor(t * t / 65536 + 0.5)
    return math.floor(t + math.floor(s * t / 65536 + 0.5) - s * t2 / 65536 + 0.5) / 65536


def apply(m, p):
    return ((m[0] * p[0] + m[2] * p[1] + m[4]) * 20, (m[1] * p[0] + m[3] * p[1] + m[5]) * 20)


def model(tw, steps):
    """Per in-between frame k: the transformation point (twips) and the path
    tangent there (radians), or None when the tween ignores the guide."""
    segs = tw['segs']
    (m0, tp0), (m1, tp1) = tw['from'], tw['to']
    p0, p1 = apply(m0, tp0), apply(m1, tp1)
    if not segs:
        return None, 'no guide'
    ends = odd_vertices(segs)
    d0, e0 = nearest_edge(segs, p0, steps)
    if ends:
        start = min(ends, key=lambda e: dist(e, p0))
    else:
        start = segs[e0][1]
    chain, idx = walk(segs, start)
    path = Path(chain, steps)
    d1, e1 = nearest_edge(segs, p1, steps)
    if d0 >= ATTACH or d1 >= ATTACH:
        return None, 'a keyframe is 80 twips or more off the guide'
    if e0 not in idx or e1 not in idx:
        return None, 'a keyframe is on an edge the walk does not reach'
    s0, _ = path.project(p0)
    s1, _ = path.project(p1)
    span = s1 - s0
    if path.closed:
        fwd = (s1 - s0) % path.length
        span = fwd if fwd <= path.length - fwd else fwd - path.length
    out = {}
    n = tw['duration']
    for k in range(1, n):
        q = progress(k, n, tw['attrs'])
        p, ang = path.at(s0 + span * q)
        if span < 0:
            ang += math.pi
        out[k] = (p, ang)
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
    match, quiet, verbose, steps = 'name', '--quiet' in args, '--verbose' in args, 256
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
        pts, kind = model(tw, steps)
        (m0, tp0), (m1, tp1) = tw['from'], tw['to']
        worst, worst_rot, n = 0.0, 0.0, tw['duration']
        orient = tw['attrs'].get('motionTweenOrientToPath') == 'true'
        for k in range(1, n):
            e = next((x for x in fr[tw['start'] + k] if x['depth'] == depth), None)
            if e is None:
                continue
            got = tp_of(e, tp0)
            if pts is None:      # a straight tween of the transformation point
                q = progress(k, n, tw['attrs'])
                a, b = apply(m0, tp0), apply(m1, tp1)
                want = (a[0] + (b[0] - a[0]) * q, a[1] + (b[1] - a[1]) * q)
            else:
                want = pts[k][0]
            err = dist(want, got)
            frames += 1
            exact += (round(want[0]) == got[0] and round(want[1]) == got[1])
            worst = max(worst, err)
        rows.append((tw, kind, worst, orient))
    print('%d guided tweens, %d matched, %d not matched; %d in-between frames, %d exact after rounding to twips (%.1f%%)' % (
        len(tweens), len(rows), unmatched, frames, exact, 100.0 * exact / max(frames, 1)))
    kinds = {}
    for tw, kind, worst, orient in rows:
        kinds.setdefault(kind, []).append(worst)
    for kind, ws in sorted(kinds.items()):
        ws.sort()
        print('  %-50s %3d tweens, max error %.2f twips, median %.2f' % (kind, len(ws), ws[-1], ws[len(ws) // 2]))
    if not quiet:
        for tw, kind, worst, orient in rows:
            if verbose or worst > 1.5:
                print('  %-16s %-8s start=%-3d n=%-3d %-48s max error %8.2f' % (
                    tw['name'] or '-', (tw['symbol'] or 'scene')[:8], tw['start'], tw['duration'], kind, worst))


if __name__ == '__main__':
    main()
