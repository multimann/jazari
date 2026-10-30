"""Compare the shape-tween data of an XFL folder with the morph shapes of a SWF.

usage: python morph-xfl-vs-swf.py XFL_DIR FILE.swf [--verbose]

For every DOMFrame that holds a <MorphShape> (DOMDocument.xml and LIBRARY/*.xml)
the MorphSegment/MorphCurves data is turned into a start and an end edge list,
and every DefineMorphShape/DefineMorphShape2 of the SWF (sprites included) is
decoded with swfdump.py. Each XFL morph is matched with the SWF morph whose
edges agree best, and the script reports per morph:

- whether the edge pairs agree (same count, same anchors and controls to
  within 1 twip on both sides);
- how each side's straight/curved choice in the SWF relates to the distance of
  the XFL control point from the chord midpoint and to the isLine attribute;
- the MorphSegment style indices next to the SWF style selectors.

Coordinates: a MorphShape point "x, y" uses the XFL number syntax (decimal or
'#' 24.8 hex), but the value is 1/256 of a twip count: twips = value * 256
(both JPEXS output and an Animate CC save measure this way). The script uses
that rule; --scale-twips 1 tests the other reading.
"""
import os
import re
import sys
import xml.etree.ElementTree as ET

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), '..'))
import swfdump  # noqa: E402

NS = '{http://ns.adobe.com/xfl/2008/}'
SCALE = 256.0


def xnum(t):
    t = t.strip()
    if t.startswith('#'):
        i, _, f = t[1:].partition('.')
        v = int(i.rjust(6, '0')[-6:] + f.ljust(2, '0')[:2], 16)
        if v & 0x80000000:
            v -= 1 << 32
        return v / 256.0
    return float(t)


def xpt(s):
    a, b = s.split(',')
    return (xnum(a) * SCALE, xnum(b) * SCALE)


def xfl_morphs(root):
    """Yield (file, timeline/layer/frame label, frame element, MorphShape element)."""
    files = [os.path.join(root, 'DOMDocument.xml')]
    lib = os.path.join(root, 'LIBRARY')
    for dp, _, fs in os.walk(lib):
        files += [os.path.join(dp, f) for f in sorted(fs) if f.endswith('.xml')]
    for path in files:
        if not os.path.isfile(path):
            continue
        tree = ET.parse(path)
        for tl in tree.iter(NS + 'DOMTimeline'):
            for layer in tl.iter(NS + 'DOMLayer'):
                for fr in layer.iter(NS + 'DOMFrame'):
                    ms = fr.find(NS + 'MorphShape')
                    if ms is not None:
                        label = '%s/%s/%s@%s' % (os.path.basename(path), tl.get('name'), layer.get('name'), fr.get('index'))
                        yield label, fr, ms


def mid_dev(p0, c, p1):
    """How far (twips, largest axis) the control point is from the chord midpoint."""
    return max(abs(c[0] - (p0[0] + p1[0]) / 2.0), abs(c[1] - (p0[1] + p1[1]) / 2.0))


def side_kind(p0, c, p1):
    """Bucket of mid_dev: 'mid<=0.5', 'mid<=2', 'mid<=3' or 'mid>3' (twips)."""
    d = mid_dev(p0, c, p1)
    return 'mid<=0.5' if d <= 0.5 else ('mid<=2' if d <= 2 else ('mid<=3' if d <= 3 else 'mid>3'))


def xfl_edges(ms):
    """Edge pairs: list of (segment index, isLine, (p0, c, p1) start, (p0, c, p1) end)."""
    out, segs = [], []
    for k, seg in enumerate(ms.iter(NS + 'MorphSegment')):
        a, b = xpt(seg.get('startPointA')), xpt(seg.get('startPointB'))
        segs.append({n: seg.get(n, '-1') for n in ('fillIndex1', 'fillIndex2', 'strokeIndex1', 'strokeIndex2')})
        for cv in seg.iter(NS + 'MorphCurves'):
            ca, aa = xpt(cv.get('controlPointA')), xpt(cv.get('anchorPointA'))
            cb, ab = xpt(cv.get('controlPointB')), xpt(cv.get('anchorPointB'))
            out.append((k, cv.get('isLine', 'false') == 'true', (a, ca, aa), (b, cb, ab)))
            a, b = aa, ab
    return out, segs


def swf_morphs(path):
    """Decode every morph shape: list of (id, version, start records, end records, header)."""
    h = swfdump.header(path)
    found = []

    def walk(d, pos, end):
        while pos < end:
            cl = int.from_bytes(d[pos:pos + 2], 'little')
            code, ln = cl >> 6, cl & 0x3F
            pos += 2
            if ln == 0x3F:
                ln = int.from_bytes(d[pos:pos + 4], 'little'); pos += 4
            if code == 39:
                walk(d, pos + 4, pos + ln)
            elif code in (46, 84):
                r = swfdump.R(d[pos:pos + ln])
                ver = 1 if code == 46 else 2
                cid = r.u16(); r.rect(); r.rect()
                if ver == 2:
                    r.rect(); r.rect(); r.u8()
                r.u32()
                for kind in ('fill', 'line'):
                    n = r.u8()
                    if n == 0xFF:
                        n = r.u16()
                    for _ in range(n):
                        swfdump.morph_fillstyle(r) if kind == 'fill' else swfdump.morph_linestyle(r, ver)
                r.align()
                nfb, nlb = r.ub(4), r.ub(4)
                srecs = swfdump.shape_records(r, nfb, nlb)
                r.align()
                eb = r.u8()
                erecs = swfdump.shape_records(r, eb >> 4, eb & 15)
                found.append((cid, ver, srecs, erecs))
            pos += ln
            if code == 0:
                break
    walk(h['body'], h['tags_at'], len(h['body']))
    return found


def swf_pairs(start, end):
    """Edge pairs of a SWF morph: list of (start edge, end edge, start selectors)."""
    out = []
    sel = [0, 0, 0]
    for s, e in swfdump.morph_pairs(start, end):
        if s and s[0] == 'style':
            for i in range(3):
                if s[i + 2] is not None:
                    sel[i] = s[i + 2]
            continue
        if s and e and s[0] != 'style' and e[0] != 'style':
            out.append((s, e, tuple(sel)))
    return out


def as_pc(e):
    """(p0, c, p1, kind) of a decoded SWF edge; a straight edge's control is its midpoint."""
    if e[0] == 'line':
        p0, p1 = (e[1], e[2]), (e[3], e[4])
        return p0, ((p0[0] + p1[0]) / 2.0, (p0[1] + p1[1]) / 2.0), p1, 'line'
    return (e[1], e[2]), (e[3], e[4]), (e[5], e[6]), 'curve'


def close(p, q, tol=1.0):
    return abs(p[0] - q[0]) <= tol and abs(p[1] - q[1]) <= tol


def side_ok(x, sw):
    """An XFL side (p0, c, p1) agrees with a SWF edge: same anchors; a SWF curve
    also has the same control (a SWF straight edge has none to compare)."""
    p = as_pc(sw)
    if p[3] == 'line':
        return close(x[0], p[0]) and close(x[2], p[2])
    return all(close(a, b) for a, b in zip(x, p[:3]))


def compare(xe, sp):
    """Number of edge pairs that agree on both sides (-1: different counts)."""
    if len(xe) != len(sp):
        return -1
    return sum(1 for (_, _, xa, xb), (s, e, _) in zip(xe, sp) if side_ok(xa, s) and side_ok(xb, e))


def main(argv):
    global SCALE
    sys.stdout.reconfigure(encoding='utf-8')
    verbose = '--verbose' in argv
    if '--scale-twips' in argv:
        SCALE = float(argv[argv.index('--scale-twips') + 1])
    args = [a for a in argv if not a.startswith('--') and not re.fullmatch(r'[0-9.]+', a)]
    root, swf = args[0], args[1]
    morphs = swf_morphs(swf)
    pairs = {cid: (ver, swf_pairs(s, e)) for cid, ver, s, e in morphs}
    print('SWF morph shapes: %d (%s)' % (len(morphs), ', '.join('id %d v%d' % (c, v) for c, v, _, _ in morphs)))
    stats = {}
    bad = 0
    for label, fr, ms in xfl_morphs(root):
        xe, segs = xfl_edges(ms)
        best = max(((compare(xe, sp), cid) for cid, (_, sp) in pairs.items()), default=(-1, None))
        n, cid = best
        status = 'MATCH' if n == len(xe) and n > 0 else ('PARTIAL %d/%d' % (n, len(xe)) if n > 0 else 'NO MATCH')
        bad += 0 if status == 'MATCH' else 1
        print('%-48s %2d edge pairs, %d segment(s) -> SWF id %s: %s' % (label, len(xe), len(segs), cid, status))
        print('    segment style indices (fillIndex1, fillIndex2, strokeIndex1, strokeIndex2): %s' % '; '.join(
            '(%s,%s,%s,%s)' % (s['fillIndex1'], s['fillIndex2'], s['strokeIndex1'], s['strokeIndex2']) for s in segs))
        if cid is None or n < 0:
            continue
        ver, sp = pairs[cid]
        seen = []
        for (k, is_line, xa, xb), (s, e, sel) in zip(xe, sp):
            ka, kb = side_kind(*xa), side_kind(*xb)
            ta, tb = as_pc(s)[3], as_pc(e)[3]
            key = ('A', ka, ta)
            stats[key] = stats.get(key, 0) + 1
            key = ('B', kb, tb)
            stats[key] = stats.get(key, 0) + 1
            key = ('isLine=%s' % is_line, 'swf %s/%s' % (ta, tb))
            stats[key] = stats.get(key, 0) + 1
            if (k, sel) not in seen:
                seen.append((k, sel))
            if verbose:
                print('    seg %d isLine=%-5s start %s ctrl=%s | end %s ctrl=%s' % (k, is_line, ta, ka, tb, kb))
        print('    SWF selectors (fill0, fill1, line) per segment: %s' % '; '.join('seg %d=%s' % kv for kv in seen))
    print('\nstraight/curved choice in the SWF against the XFL control point (side, control-to-midpoint distance in twips, SWF edge = count):')
    for key in sorted(k for k in stats if k[0] in ('A', 'B')):
        print('    %s %-9s -> %-5s = %d' % (key[0], key[1], key[2], stats[key]))
    print('isLine against the SWF edge kinds (start/end):')
    for key in sorted(k for k in stats if k[0].startswith('isLine')):
        print('    %s %s = %d' % (key[0], key[1], stats[key]))
    return 1 if bad else 0


if __name__ == '__main__':
    sys.exit(main(sys.argv[1:]))
