"""A small reader for ActionScript bytecode (ABC) inside SWF files.

usage: python tools/as3-oracle/abcinfo.py FILE.swf

It reads what the AS3 twin needs to check its own output and to compare it
with an Animate-published SWF: the classes with their super class, flags
and traits, and for each method body the multinames and strings its code
refers to, in order. It does not verify bytecode. Run as a script, it
prints the layout of a SWF's timeline classes: header, scenes and labels,
SymbolClass links, and per class its slots, methods and frame scripts.

Standard library only. See README.md in this folder.
"""

import os
import re
import struct
import sys
import zlib

# Multiname kinds (AVM2 overview, 4.4.1).
_QNAME = (0x07, 0x0D)
_RTQNAME = (0x0F, 0x10)
_RTQNAME_L = (0x11, 0x12)
_MULTINAME = (0x09, 0x0E)
_MULTINAME_L = (0x1B, 0x1C)
_TYPENAME = 0x1D

# Instance flags.
CLASS_SEALED = 0x01
CLASS_FINAL = 0x02
CLASS_INTERFACE = 0x04
CLASS_PROTECTED_NS = 0x08

# Operand layouts of the opcodes that take operands. "u" is a u30, "b" a
# byte, "s" a signed 24-bit branch offset. Opcodes not listed take none,
# except lookupswitch (0x1B), which is decoded on its own.
_OPERANDS = {
    0x04: "u", 0x05: "u", 0x06: "u", 0x08: "u",
    0x0C: "s", 0x0D: "s", 0x0E: "s", 0x0F: "s", 0x10: "s", 0x11: "s",
    0x12: "s", 0x13: "s", 0x14: "s", 0x15: "s", 0x16: "s", 0x17: "s",
    0x18: "s", 0x19: "s", 0x1A: "s",
    0x24: "b", 0x25: "u", 0x2C: "u", 0x2D: "u", 0x2E: "u", 0x2F: "u",
    0x31: "u", 0x32: "uu",
    0x40: "u", 0x41: "u", 0x42: "u", 0x43: "uu", 0x44: "uu", 0x45: "uu",
    0x46: "uu", 0x49: "u", 0x4A: "uu", 0x4C: "uu", 0x4E: "uu", 0x4F: "uu",
    0x53: "u", 0x55: "u", 0x56: "u", 0x58: "u", 0x59: "u", 0x5A: "u",
    0x5D: "u", 0x5E: "u", 0x5F: "u", 0x60: "u", 0x61: "u", 0x62: "u",
    0x63: "u", 0x65: "b", 0x66: "u", 0x68: "u", 0x6A: "u", 0x6C: "u",
    0x6D: "u", 0x6E: "u", 0x6F: "u",
    0x80: "u", 0x86: "u", 0x92: "u", 0x94: "u", 0xB2: "u", 0xC2: "u",
    0xC3: "u",
    0xEF: "bubu", 0xF0: "u", 0xF1: "u",
}

# Opcodes whose first operand is a multiname index.
_NAME_OPS = {
    0x04, 0x05, 0x45, 0x46, 0x4A, 0x4C, 0x4E, 0x4F, 0x59, 0x5D, 0x5E,
    0x5F, 0x60, 0x61, 0x66, 0x68, 0x6A, 0x80, 0x86, 0xB2,
}
_PUSHSTRING = 0x2C


class AbcError(Exception):
    """The bytes are not ABC this reader understands."""


class _Reader:
    def __init__(self, data):
        self.data = data
        self.pos = 0

    def u8(self):
        if self.pos >= len(self.data):
            raise AbcError("unexpected end of ABC")
        value = self.data[self.pos]
        self.pos += 1
        return value

    def u16(self):
        value = struct.unpack_from("<H", self.data, self.pos)[0]
        self.pos += 2
        return value

    def s24(self):
        b = self.data[self.pos:self.pos + 3]
        self.pos += 3
        value = b[0] | (b[1] << 8) | (b[2] << 16)
        return value - (1 << 24) if value & 0x800000 else value

    def u30(self):
        result = 0
        for shift in range(0, 35, 7):
            byte = self.u8()
            result |= (byte & 0x7F) << shift
            if not byte & 0x80:
                return result
        raise AbcError("variable-length integer too long")

    def skip(self, n):
        self.pos += n

    def string(self):
        n = self.u30()
        raw = self.data[self.pos:self.pos + n]
        self.pos += n
        return raw.decode("utf-8", "replace")


class Trait:
    """A class or instance trait: kind is slot, const, method, getter,
    setter, class or function; type_name is set for slots and consts."""

    def __init__(self, kind, name, type_name=None, method=None):
        self.kind = kind
        self.name = name
        self.type_name = type_name
        self.method = method


class AbcClass:
    """One class: its name, super class, flags, instance and static traits,
    and the method indices of its constructors."""

    def __init__(self, name, super_name, flags, traits, static_traits, iinit, cinit):
        self.name = name
        self.super_name = super_name
        self.flags = flags
        self.traits = traits
        self.static_traits = static_traits
        self.iinit = iinit
        self.cinit = cinit

    @property
    def dynamic(self):
        return not self.flags & CLASS_SEALED


class Abc:
    """A parsed ABC block: classes, and per method index the names and
    strings its body refers to, in code order."""

    def __init__(self, classes, method_refs, method_names):
        self.classes = classes
        self.method_refs = method_refs
        self.method_names = method_names

    def find(self, name):
        for cls in self.classes:
            if cls.name == name:
                return cls
        return None


def parse_abc(data):
    """Parses one ABC block (the body of a DoABC tag without its header)."""
    r = _Reader(data)
    r.u16()  # minor version
    r.u16()  # major version
    for _ in range(max(0, r.u30() - 1)):  # ints
        r.u30()
    for _ in range(max(0, r.u30() - 1)):  # uints
        r.u30()
    r.skip(8 * max(0, r.u30() - 1))  # doubles
    strings = [""] + [r.string() for _ in range(max(0, r.u30() - 1))]
    namespaces = [""]
    for _ in range(max(0, r.u30() - 1)):
        r.u8()
        namespaces.append(strings[r.u30()])
    for _ in range(max(0, r.u30() - 1)):  # namespace sets
        for _ in range(r.u30()):
            r.u30()
    names = [""]
    # Class names keep their package: `qualified` mirrors `names` with
    # every QName written as package.name.
    qualified = {}
    for _ in range(max(0, r.u30() - 1)):
        kind = r.u8()
        if kind in _QNAME:
            ns = namespaces[r.u30()]
            local = strings[r.u30()]
            qualified[len(names)] = f"{ns}.{local}" if ns else local
            names.append(f"{ns}.{local}" if ns and ns.startswith("flash.") else local)
        elif kind in _RTQNAME:
            names.append(strings[r.u30()])
        elif kind in _RTQNAME_L:
            names.append("<runtime>")
        elif kind in _MULTINAME:
            local = strings[r.u30()]
            r.u30()
            names.append(local)
        elif kind in _MULTINAME_L:
            r.u30()
            names.append("<runtime>")
        elif kind == _TYPENAME:
            base = r.u30()
            params = [r.u30() for _ in range(r.u30())]
            names.append((base, params))
        else:
            raise AbcError(f"unknown multiname kind {kind:#x}")
    # Resolve generic type names now that every base exists.
    for i, entry in enumerate(names):
        if isinstance(entry, tuple):
            base, params = entry
            names[i] = f"{names[base]}.<{','.join(str(names[p]) for p in params)}>"

    method_count = r.u30()
    method_names = []
    for _ in range(method_count):
        params = r.u30()
        r.u30()  # return type
        for _ in range(params):
            r.u30()
        method_names.append(strings[r.u30()])
        flags = r.u8()
        if flags & 0x08:  # HAS_OPTIONAL
            for _ in range(r.u30()):
                r.u30()
                r.u8()
        if flags & 0x80:  # HAS_PARAM_NAMES
            for _ in range(params):
                r.u30()
    for _ in range(r.u30()):  # metadata
        r.u30()
        for _ in range(r.u30()):
            r.u30()
            r.u30()

    def traits():
        out = []
        for _ in range(r.u30()):
            name = names[r.u30()]
            kind_byte = r.u8()
            kind = kind_byte & 0x0F
            if kind in (0, 6):
                r.u30()  # slot id
                type_index = r.u30()
                if r.u30():  # value index
                    r.u8()
                out.append(Trait("slot" if kind == 0 else "const", name,
                                 names[type_index] if type_index else "*"))
            elif kind in (1, 2, 3):
                r.u30()  # disp id
                method = r.u30()
                out.append(Trait({1: "method", 2: "getter", 3: "setter"}[kind], name,
                                 method=method))
            elif kind in (4, 5):
                r.u30()
                index = r.u30()
                out.append(Trait("class" if kind == 4 else "function", name, method=index))
            else:
                raise AbcError(f"unknown trait kind {kind}")
            if kind_byte & 0x40:  # ATTR_Metadata
                for _ in range(r.u30()):
                    r.u30()
        return out

    class_count = r.u30()
    instances = []
    for _ in range(class_count):
        index = r.u30()
        name = qualified.get(index, names[index])
        index = r.u30()
        super_name = qualified.get(index, names[index]) if index else "*"
        flags = r.u8()
        if flags & CLASS_PROTECTED_NS:
            r.u30()
        for _ in range(r.u30()):  # interfaces
            r.u30()
        iinit = r.u30()
        instances.append((name, super_name, flags, traits(), iinit))
    classes = []
    for name, super_name, flags, inst_traits, iinit in instances:
        cinit = r.u30()
        classes.append(AbcClass(name, super_name, flags, inst_traits, traits(), iinit, cinit))
    for _ in range(r.u30()):  # scripts
        r.u30()
        traits()

    method_refs = {}
    for _ in range(r.u30()):  # method bodies
        method = r.u30()
        r.u30()  # max stack
        r.u30()  # local count
        r.u30()  # init scope depth
        r.u30()  # max scope depth
        code_length = r.u30()
        code = data[r.pos:r.pos + code_length]
        r.skip(code_length)
        for _ in range(r.u30()):  # exceptions
            for _ in range(5):
                r.u30()
        traits()
        method_refs[method] = _code_refs(code, names, strings)
    return Abc(classes, method_refs, method_names)


def _code_refs(code, names, strings):
    """The multinames and strings a method body refers to, in order, as
    ("name", text) and ("string", text) pairs."""
    r = _Reader(code)
    out = []
    while r.pos < len(code):
        op = r.u8()
        if op == 0x1B:  # lookupswitch
            r.s24()
            for _ in range(r.u30() + 1):
                r.s24()
            continue
        layout = _OPERANDS.get(op, "")
        first = None
        for i, kind in enumerate(layout):
            if kind == "u":
                value = r.u30()
            elif kind == "b":
                value = r.u8()
            else:
                value = r.s24()
            if i == 0:
                first = value
        if op in _NAME_OPS and first is not None and first < len(names):
            out.append(("name", str(names[first])))
        elif op == _PUSHSTRING and first is not None and first < len(strings):
            out.append(("string", strings[first]))
    return out


def swf_body(data):
    """The uncompressed tag stream of a SWF and its header fields:
    (version, frame_count, tags_offset, data)."""
    if data[:3] == b"CWS":
        # Written back as uncompressed, so the result can be read again.
        data = b"FWS" + data[3:8] + zlib.decompress(data[8:])
    elif data[:3] == b"ZWS":
        raise AbcError("LZMA-compressed SWF files are not supported")
    elif data[:3] != b"FWS":
        raise AbcError("not a SWF file")
    nbits = data[8] >> 3
    rect_end = 8 + (5 + nbits * 4 + 7) // 8
    frame_count = struct.unpack_from("<H", data, rect_end + 2)[0]
    return data[3], frame_count, rect_end + 4, data


def abc_blocks(data):
    """Every ABC block in a SWF (DoABC and DoABC2 tags of the root)."""
    _, _, pos, data = swf_body(data)
    out = []
    while pos + 2 <= len(data):
        header = struct.unpack_from("<H", data, pos)[0]
        code, length = header >> 6, header & 63
        pos += 2
        if length == 63:
            length = struct.unpack_from("<I", data, pos)[0]
            pos += 4
        body = data[pos:pos + length]
        pos += length
        if code == 82:  # DoABC2: flags, name, data
            end = body.index(b"\0", 4)
            out.append(body[end + 1:])
        elif code == 72:
            out.append(body)
        elif code == 0:
            break
    return out


_FRAME_METHOD = re.compile(r"^frame\d+$")


def frame_scripts(abc, cls):
    """The names of the frame methods (`frame<N>`) a class refers to in its
    constructor, in code order: the methods it registers through
    addFrameScript."""
    refs = abc.method_refs.get(cls.iinit, [])
    methods = {t.name for t in cls.traits if t.kind == "method"}
    return [name for kind, name in refs
            if kind == "name" and name in methods and _FRAME_METHOD.match(name)]


def _tags(data, pos, end):
    while pos + 2 <= end:
        header = struct.unpack_from("<H", data, pos)[0]
        code, length = header >> 6, header & 63
        pos += 2
        if length == 63:
            length = struct.unpack_from("<I", data, pos)[0]
            pos += 4
        yield code, data[pos:pos + length]
        pos += length
        if code == 0:
            return


def _encoded_u32(data, pos):
    value = 0
    for shift in range(0, 35, 7):
        byte = data[pos]
        pos += 1
        value |= (byte & 0x7F) << shift
        if not byte & 0x80:
            break
    return value, pos


def _cstring(data, pos):
    end = data.index(b"\0", pos)
    return data[pos:end].decode("utf-8", "replace"), end + 1


def describe(data):
    """The lines `abcinfo.py FILE.swf` prints for the bytes of a SWF."""
    version, frame_count, pos, data = swf_body(data)
    out = []
    as3 = False
    links = []
    scenes = []
    labels = []
    frame = 1
    for code, body in _tags(data, pos, len(data)):
        if code == 69 and body:  # FileAttributes
            as3 = bool(body[0] & 0x08)
        elif code == 76:  # SymbolClass
            p = 2
            for _ in range(struct.unpack_from("<H", body, 0)[0]):
                char_id = struct.unpack_from("<H", body, p)[0]
                name, p = _cstring(body, p + 2)
                links.append(f"frame {frame}: {char_id} -> {name}")
        elif code == 86:  # DefineSceneAndFrameLabelData
            count, p = _encoded_u32(body, 0)
            for _ in range(count):
                first, p = _encoded_u32(body, p)
                name, p = _cstring(body, p)
                scenes.append(f"{name} @{first + 1}")
            count, p = _encoded_u32(body, p)
            for _ in range(count):
                at, p = _encoded_u32(body, p)
                name, p = _cstring(body, p)
                labels.append(f"{name} @{at + 1}")
        elif code == 1:
            frame += 1
    out.append(f"SWF {version}, {frame_count} frames, "
               f"ActionScript {'3' if as3 else '1/2'}")
    out.append(f"scenes ({len(scenes)}): {', '.join(scenes) or '-'}")
    out.append(f"labels ({len(labels)}): {', '.join(labels) or '-'}")
    out.append(f"SymbolClass ({len(links)}):")
    out.extend(f"  {link}" for link in links)
    for block in abc_blocks(data):
        abc = parse_abc(block)
        for cls in abc.classes:
            flags = "dynamic" if cls.dynamic else "sealed"
            out.append(f"class {cls.name} extends {cls.super_name} ({flags})")
            for t in cls.traits:
                if t.kind in ("slot", "const"):
                    out.append(f"  {'var' if t.kind == 'slot' else 'const'} {t.name}:{t.type_name}")
            frames = frame_scripts(abc, cls)
            others = [t.name for t in cls.traits
                      if t.kind == "method" and t.name not in frames]
            out.append(f"  methods ({len(others)}): {' '.join(others) or '-'}")
            out.append(f"  frame scripts ({len(frames)}): {' '.join(frames) or '-'}")
    return out


def main(argv):
    if len(argv) != 1 or argv[0].startswith("-"):
        print(__doc__.strip().splitlines()[2], file=sys.stderr)
        return 2
    try:
        with open(argv[0], "rb") as f:
            lines = describe(f.read())
    except (OSError, AbcError, ValueError, IndexError, struct.error, zlib.error) as err:
        print(f"error: {os.path.basename(argv[0])}: {err}", file=sys.stderr)
        return 1
    if hasattr(sys.stdout, "reconfigure"):
        sys.stdout.reconfigure(encoding="utf-8", errors="replace")
    print("\n".join(lines))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
