"""Reference model of how Flash 8 keeps instances across keyframes and plans depths.

    python -I continuity-model.py XFL_DIR FILE.swf [--match old|new|lcs|slot] [--scene N] [--verbose]

Reads one scene timeline of an XFL folder (JPEXS or Animate layout), predicts
which depths are occupied at every frame and where a new movie clip or button
is placed, and compares that with the root timeline of FILE.swf (the scene
must start at root frame 1, i.e. --scene 0, or be the only scene). Exit code 1
when they differ. The model (MANIFEST, "continuity"):

1. Matching. For consecutive keyframes K -> K' of a layer (K' starts where K
   ends), walk K's elements bottom to top; each symbol instance continues the
   first element of K' after the previous match that has the same library
   item, symbol type (behaviour), instance name and instance script. Raw
   (merge-mode) shapes are drawn under a layer's other elements and never
   continue. --match new|lcs|slot try other rules (slot = same position).
2. Objects. A chain of continuing elements is one object; its life runs from
   its first frame to its last. A multi-keyframe graphic is one object per
   frame (its content changes); a single-keyframe graphic is one object.
3. Gap inheritance. An element of K' that continues nothing takes over the
   first unmatched element of K that lies between the same two matched
   pairs (in order): its depth is at least that element's depth.
4. Depths. Objects are taken in stacking order (layer bottom to top, element
   order); each gets the lowest depth that is at least the depth plus need of
   every object directly below it at any frame of its life (and at least its
   inherited depth). Needs: shape 1; graphic = its symbol's need; movie clip
   or button = max(2, its symbol's need); a symbol's need = the top of its own
   plan (highest depth + need - 1).
"""
import os
import struct
import sys
import xml.etree.ElementTree as ET
from collections import defaultdict

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import swfdump  # noqa: E402

NS = '{http://ns.adobe.com/xfl/2008/}'


# ---------------------------------------------------------------- XFL
def load_xfl(xfl):
    root = ET.parse(os.path.join(xfl, 'DOMDocument.xml')).getroot()
    scenes = root.find(NS + 'timelines').findall(NS + 'DOMTimeline')
    symbols = {}
    syms = root.find(NS + 'symbols')
    for inc in (syms.findall(NS + 'Include') if syms is not None else []):
        p = os.path.join(xfl, 'LIBRARY', inc.get('href'))
        if os.path.exists(p):
            s = ET.parse(p).getroot()
            symbols[s.get('name')] = (s.get('symbolType') or 'movie clip', s.find(NS + 'timeline').find(NS + 'DOMTimeline'))
    return scenes, symbols


def signature(e, symbols):
    tag = e.tag[len(NS):]
    if tag == 'DOMSymbolInstance':
        item = e.get('libraryItemName')
        st = e.get('symbolType') or symbols.get(item, ('movie clip',))[0]
        a = e.find(NS + 'Actionscript')
        sc = a.find(NS + 'script') if a is not None else None
        return ('I', item, e.get('name') or '', st, (sc.text or '') if sc is not None else '')
    if tag == 'DOMShape':
        return ('S', e.get('isDrawingObject') == 'true')
    return ('X', tag)


def keyframes(layer, symbols):
    out = []
    fr = layer.find(NS + 'frames')
    for f in (fr.findall(NS + 'DOMFrame') if fr is not None else []):
        els = f.find(NS + 'elements')
        sig = [signature(e, symbols) for e in (list(els) if els is not None else [])]
        # a layer's merge-mode shape is drawn under its other elements (JPEXS lists it last)
        sig.sort(key=lambda s: 0 if s == ('S', False) else 1)
        out.append(dict(index=int(f.get('index')), duration=int(f.get('duration') or 1), sig=sig))
    return out


def frame_count(t):
    n = 0
    for layer in t.find(NS + 'layers').findall(NS + 'DOMLayer'):
        fr = layer.find(NS + 'frames')
        for f in (fr.findall(NS + 'DOMFrame') if fr is not None else []):
            n = max(n, int(f.get('index')) + int(f.get('duration') or 1))
    return n


# ---------------------------------------------------------------- model
def continues(s):
    return s[0] == 'I'


def match(old, new, how):
    if how == 'slot':
        return [(i, i) for i in range(min(len(old), len(new))) if continues(old[i]) and old[i] == new[i]]
    if how == 'old':
        pairs, j0 = [], 0
        for i, s in enumerate(old):
            if continues(s):
                for j in range(j0, len(new)):
                    if new[j] == s:
                        pairs.append((i, j)); j0 = j + 1; break
        return pairs
    if how == 'new':
        pairs, i0 = [], 0
        for j, s in enumerate(new):
            if continues(s):
                for i in range(i0, len(old)):
                    if old[i] == s:
                        pairs.append((i, j)); i0 = i + 1; break
        return pairs
    if how == 'lcs':
        n, m = len(old), len(new)
        L = [[0] * (m + 1) for _ in range(n + 1)]
        for i in range(n - 1, -1, -1):
            for j in range(m - 1, -1, -1):
                L[i][j] = 1 + L[i + 1][j + 1] if continues(old[i]) and old[i] == new[j] else max(L[i + 1][j], L[i][j + 1])
        pairs, i, j = [], 0, 0
        while i < n and j < m:
            if continues(old[i]) and old[i] == new[j] and L[i][j] == 1 + L[i + 1][j + 1]:
                pairs.append((i, j)); i += 1; j += 1
            elif L[i + 1][j] >= L[i][j + 1]:
                i += 1
            else:
                j += 1
        return pairs
    raise ValueError(how)


class Model:
    def __init__(self, symbols, how):
        self.symbols, self.how, self.needs = symbols, how, {}

    def symbol_need(self, name):
        if name not in self.needs:
            self.needs[name] = 1  # recursion guard
            if name in self.symbols:
                objs, depth, _, _ = self.plan(self.symbols[name][1])
                self.needs[name] = max([depth[o] + objs[o]['need'] - 1 for o in depth] or [1])
        return self.needs[name]

    def need_of(self, s):
        if s[0] != 'I':
            return 1
        if s[3] == 'graphic':
            return self.symbol_need(s[1])
        return max(2, self.symbol_need(s[1]))

    def plan(self, t):
        objs, stack = [], defaultdict(list)
        layers = t.find(NS + 'layers').findall(NS + 'DOMLayer')
        for li in range(len(layers) - 1, -1, -1):
            if (layers[li].get('layerType') or 'normal') in ('guide', 'folder'):
                continue
            prev = prev_ids = None
            for f in keyframes(layers[li], self.symbols):
                cur, inherit = [None] * len(f['sig']), {}
                if prev is not None and f['index'] == prev['index'] + prev['duration']:
                    pairs = match(prev['sig'], f['sig'], self.how)
                    for i, j in pairs:
                        cur[j] = prev_ids[i]
                    bounds = [(-1, -1)] + pairs + [(len(prev['sig']), len(f['sig']))]
                    for (i0, j0), (i1, j1) in zip(bounds, bounds[1:]):
                        for j, i in zip(range(j0 + 1, j1), range(i0 + 1, i1)):
                            inherit[j] = prev_ids[i]
                for j, s in enumerate(f['sig']):
                    if cur[j] is None:
                        objs.append(dict(layer=li, start=f['index'], end=f['index'], sig=s, need=self.need_of(s),
                                         prev=inherit.get(j)))
                        cur[j] = len(objs) - 1
                    objs[cur[j]]['end'] = f['index'] + f['duration'] - 1
                for fr in range(f['index'], f['index'] + f['duration']):
                    stack[fr].extend(cur)
                prev, prev_ids = f, cur
        # a multi-keyframe graphic is one object per frame
        for oi in range(len(objs)):
            o = objs[oi]
            s = o['sig']
            if s[0] == 'I' and s[3] == 'graphic' and s[1] in self.symbols and self.multi_keyframe(s[1]):
                last = o['prev']
                for fr in range(o['start'], o['end'] + 1):
                    objs.append(dict(o, start=fr, end=fr, prev=last))
                    last = len(objs) - 1
                    stack[fr] = [last if x == oi else x for x in stack[fr]]
                for p in objs:
                    if p.get('prev') == oi:
                        p['prev'] = last
                o['dead'] = True
        live = [i for i, o in enumerate(objs) if not o.get('dead')]
        below = defaultdict(set)
        for fr, st in stack.items():
            for x, y in zip(st, st[1:]):
                below[y].add(x)
        for i in live:
            if objs[i]['prev'] is not None:
                below[i].add(('inherit', objs[i]['prev']))
        depth, todo = {}, sorted(live, key=lambda i: (-objs[i]['layer'], objs[i]['start']))
        while todo:
            for k, y in enumerate(todo):
                deps = [x[1] if isinstance(x, tuple) else x for x in below[y]]
                if all(d in depth for d in deps):
                    break
            else:
                raise RuntimeError('cyclic stacking order')
            todo.pop(k)
            d = 1
            for x in below[y]:
                d = max(d, depth[x[1]] if isinstance(x, tuple) else depth[x] + objs[x]['need'])
            depth[y] = d
        return objs, depth, stack, frame_count(t)

    def multi_keyframe(self, name):
        t = self.symbols[name][1]
        return any(len(keyframes(layer, self.symbols)) > 1 for layer in t.find(NS + 'layers').findall(NS + 'DOMLayer'))


# ---------------------------------------------------------------- SWF
def swf_root(path):
    h = swfdump.header(path)
    d, pos, end = h['body'], h['tags_at'], len(h['body'])
    kinds, frames = {}, [[]]
    while pos < end:
        cl = struct.unpack_from('<H', d, pos)[0]
        code, ln = cl >> 6, cl & 0x3F
        pos += 2
        if ln == 0x3F:
            ln = struct.unpack_from('<I', d, pos)[0]; pos += 4
        body = d[pos:pos + ln]
        if code == 1:
            frames.append([])
        elif code == 0:
            break
        elif code == 28:
            frames[-1].append(('R', struct.unpack_from('<H', body, 0)[0], None, False))
        elif code in (26, 70):
            f1 = body[0]
            p = 2 if code == 70 else 1
            depth = struct.unpack_from('<H', body, p)[0]; p += 2
            if code == 70 and (body[1] & 8 or (body[1] & 16 and f1 & 2)):
                p = body.index(b'\0', p) + 1
            char = struct.unpack_from('<H', body, p)[0] if f1 & 2 else None
            frames[-1].append(('P', depth, char, bool(f1 & 1)))
        elif code == 39:
            kinds[struct.unpack_from('<H', body, 0)[0]] = 'sprite'
        elif code in (7, 34):
            kinds[struct.unpack_from('<H', body, 0)[0]] = 'button'
        pos += ln
    if not frames[-1]:
        frames.pop()
    return frames, kinds


def main():
    a = sys.argv
    how = a[a.index('--match') + 1] if '--match' in a else 'old'
    scene = int(a[a.index('--scene') + 1]) if '--scene' in a else 0
    scenes, symbols = load_xfl(a[1])
    model = Model(symbols, how)
    objs, depth, stack, n = model.plan(scenes[scene])
    frames, kinds = swf_root(a[2])
    occupied, bad = set(), 0
    for fr in range(n):
        for op, d, char, move in frames[fr] if fr < len(frames) else []:
            if op == 'R':
                occupied.discard(d)
            elif not move:
                occupied.add(d)
        pred = sorted(depth[o] for o in stack[fr] if o in depth)
        new_pred = sorted(depth[o] for o in stack[fr] if o in depth and fr > 0 and objs[o]['start'] == fr
                          and objs[o]['sig'][0] == 'I' and objs[o]['sig'][3] != 'graphic')
        new_got = sorted(d for op, d, char, move in (frames[fr] if fr < len(frames) else [])
                         if fr > 0 and op == 'P' and not move and kinds.get(char) in ('sprite', 'button'))
        ok = pred == sorted(occupied) and new_pred == new_got
        bad += not ok
        if not ok or '--verbose' in a:
            print('frame %d: depths %s (swf %s), new clips/buttons %s (swf %s)' % (
                fr + 1, pred, sorted(occupied), new_pred, new_got))
    print('match=%s: %d of %d frames differ' % (how, bad, n))
    sys.exit(1 if bad else 0)


if __name__ == '__main__':
    main()
