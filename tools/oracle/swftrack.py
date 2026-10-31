"""Per-frame display lists of a SWF, with exact placement matrices.

usage: python swftrack.py file.swf [--sprite ID|root|all] [--json out.json]
                                    [--frames A-B] [--depth N]

Walks the root timeline and every DefineSprite and replays their
PlaceObject/PlaceObject2/PlaceObject3/RemoveObject(2) tags frame by frame.
For each timeline it prints, per frame, every depth whose state changed:
the character id, the matrix as Flash stores it (a, b, c, d in 1/65536,
tx, ty in twips) and the ratio. With --json it writes the whole replay:

    {"root": {"frames": [[{"depth": d, "char": c, "m": [a,b,c,d,tx,ty],
                          "ratio": r, "name": n, "placed": f}, ...], ...]},
     "sprites": {"ID": {...same...}}}

`placed` is the 1-based frame of the timeline where that instance was
created (a PlaceObject that is not a move), so a re-placed instance can be
told from a moved one. Works on SWF 8 and on newer SWFs (FWS, CWS and
ZWS; PlaceObject3 class names and AS3 tags are skipped).
"""
import json
import lzma
import struct
import sys
import zlib


class Bits:
    def __init__(self, d, p=0):
        self.d, self.p, self.b = d, p, 0

    def align(self):
        if self.b:
            self.b = 0
            self.p += 1

    def ub(self, n):
        v = 0
        for _ in range(n):
            v = (v << 1) | ((self.d[self.p] >> (7 - self.b)) & 1)
            self.b += 1
            if self.b == 8:
                self.b = 0
                self.p += 1
        return v

    def sb(self, n):
        if n == 0:
            return 0
        v = self.ub(n)
        return v - (1 << n) if v & (1 << (n - 1)) else v

    def u8(self):
        self.align()
        v = self.d[self.p]
        self.p += 1
        return v

    def u16(self):
        self.align()
        v = struct.unpack_from('<H', self.d, self.p)[0]
        self.p += 2
        return v

    def string(self):
        self.align()
        e = self.d.index(0, self.p)
        s = self.d[self.p:e]
        self.p = e + 1
        return s.decode('utf-8', 'replace')

    def matrix(self):
        """[a, b, c, d, tx, ty]: a..d in 1/65536, tx, ty in twips."""
        self.align()
        a = d = 65536
        b = c = 0
        if self.ub(1):
            n = self.ub(5)
            a, d = self.sb(n), self.sb(n)
        if self.ub(1):
            n = self.ub(5)
            b, c = self.sb(n), self.sb(n)
        n = self.ub(5)
        tx, ty = self.sb(n), self.sb(n)
        self.align()
        return [a, b, c, d, tx, ty]

    def cxform(self, alpha):
        self.align()
        has_add, has_mult, n = self.ub(1), self.ub(1), self.ub(4)
        k = 4 if alpha else 3
        mult = [self.sb(n) for _ in range(k)] if has_mult else None
        add = [self.sb(n) for _ in range(k)] if has_add else None
        self.align()
        return {'mult': mult, 'add': add}


def load(path):
    raw = open(path, 'rb').read()
    sig, ver = raw[:3], raw[3]
    if sig == b'FWS':
        body = raw[8:]
    elif sig == b'CWS':
        body = zlib.decompress(raw[8:])
    elif sig == b'ZWS':
        # LZMA SWF: 4-byte compressed length, 5-byte LZMA properties.
        props = raw[12:17]
        dec = lzma.LZMADecompressor(lzma.FORMAT_RAW, filters=[
            lzma._decode_filter_properties(lzma.FILTER_LZMA1, props)])
        body = dec.decompress(raw[17:])
    else:
        raise SystemExit('not a SWF: %r' % sig)
    r = Bits(body)
    nbits = r.ub(5)
    for _ in range(4):
        r.sb(nbits)
    r.align()
    rate = struct.unpack_from('<H', body, r.p)[0] / 256.0
    count = struct.unpack_from('<H', body, r.p + 2)[0]
    return ver, body, r.p + 4, rate, count


def tags(d, pos, end):
    while pos < end:
        cl = struct.unpack_from('<H', d, pos)[0]
        code, ln = cl >> 6, cl & 0x3F
        pos += 2
        if ln == 0x3F:
            ln = struct.unpack_from('<I', d, pos)[0]
            pos += 4
        yield code, d[pos:pos + ln]
        pos += ln
        if code == 0:
            return


def replay(d, pos, end, ver, sprites):
    frames, state, frame = [], {}, 1
    for code, body in tags(d, pos, end):
        if code == 1:
            frames.append([dict(v, depth=k) for k, v in sorted(state.items())])
            frame += 1
        elif code == 39:
            sid = struct.unpack_from('<H', body, 0)[0]
            sprites[str(sid)] = {'frames': replay(body, 4, len(body), ver, sprites)}
        elif code == 4:
            r = Bits(body)
            cid, depth = r.u16(), r.u16()
            m = r.matrix()
            state[depth] = {'char': cid, 'm': m, 'ratio': None, 'name': None, 'placed': frame}
        elif code in (26, 70):
            r = Bits(body)
            f1 = r.u8()
            f2 = r.u8() if code == 70 else 0
            depth = r.u16()
            move = bool(f1 & 1)
            if code == 70 and (f2 & 8 or (f2 & 16 and f1 & 2)):
                r.string()
            old = state.get(depth) if move else None
            cur = dict(old) if old else {'char': None, 'm': [65536, 0, 0, 65536, 0, 0],
                                         'ratio': None, 'name': None, 'placed': frame}
            if f1 & 2:
                cid = r.u16()
                if move and old and old.get('char') != cid:
                    cur['replaced'] = frame
                cur['char'] = cid
            if f1 & 4:
                cur['m'] = r.matrix()
            if f1 & 8:
                cur['cx'] = r.cxform(True)
            if f1 & 16:
                cur['ratio'] = r.u16()
            if f1 & 32:
                cur['name'] = r.string()
            if f1 & 64:
                cur['clip'] = r.u16()
            state[depth] = cur
        elif code in (5, 28):
            r = Bits(body)
            if code == 5:
                r.u16()
            state.pop(r.u16(), None)
    return frames


def main():
    args = sys.argv[1:]
    if not args:
        raise SystemExit(__doc__)
    path = args.pop(0)
    which, out, f0, f1, only = 'root', None, 1, 1 << 30, None
    while args:
        a = args.pop(0)
        if a == '--sprite':
            which = args.pop(0)
        elif a == '--json':
            out = args.pop(0)
        elif a == '--frames':
            lo, _, hi = args.pop(0).partition('-')
            f0, f1 = int(lo), int(hi or lo)
        elif a == '--depth':
            only = int(args.pop(0))
        else:
            raise SystemExit('unknown argument ' + a)
    ver, d, pos, rate, count = load(path)
    sprites = {}
    root = replay(d, pos, len(d), ver, sprites)
    if out:
        with open(out, 'w', encoding='utf-8', newline='\n') as fh:
            json.dump({'version': ver, 'rate': rate, 'frames': count,
                       'root': {'frames': root}, 'sprites': sprites}, fh)
    names = ['root'] + sorted(sprites, key=int) if which == 'all' else [which]
    for name in names:
        frames = root if name == 'root' else sprites[name]['frames']
        print('== %s (%d frames)' % (name, len(frames)))
        prev = {}
        for i, fr in enumerate(frames, 1):
            for e in fr:
                if only is not None and e['depth'] != only:
                    continue
                key = (e['char'], tuple(e['m']), e['ratio'], e['placed'])
                if prev.get(e['depth']) == key or not f0 <= i <= f1:
                    prev[e['depth']] = key
                    continue
                prev[e['depth']] = key
                a, b, c, dd, tx, ty = e['m']
                print('f%-4d d%-4d ch%-5s a=%-7d b=%-7d c=%-7d d=%-7d tx=%-7d ty=%-7d%s%s' % (
                    i, e['depth'], e['char'], a, b, c, dd, tx, ty,
                    '' if e['ratio'] is None else ' ratio=%d' % e['ratio'],
                    ' placed=%d' % e['placed'] if e['placed'] == i else ''))


if __name__ == '__main__':
    main()
