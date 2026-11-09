"""Turns Al-Jazari's SWF 8 of a document into its AS3 twin.

The display list stays byte for byte: only script tags change.

- the header gets a newer version, FileAttributes the ActionScript 3 flag;
- DoAction, DoInitAction and ExportAssets are dropped (the base SWF is
  published from a script-free copy, so only the export markers of the
  symbols that need classes are there to drop);
- DefineSceneAndFrameLabelData follows SetBackgroundColor, with the scenes
  and the root's frame labels;
- as in an Animate-published SWF, a DoABC2 (lazy, no name) and a
  SymbolClass come last in frame 1, the SymbolClass listing the frame's
  sprites and then the root (id 0); a sprite defined in a later frame is
  listed by a SymbolClass at the end of that frame.

Standard library only.
"""

import struct
import zlib

END = 0
SHOW_FRAME = 1
DEFINE_BUTTON_2 = 34
DO_ACTION = 12
PLACE_OBJECT_2 = 26
SET_BACKGROUND_COLOR = 9
DEFINE_SPRITE = 39
FRAME_LABEL = 43
EXPORT_ASSETS = 56
DO_INIT_ACTION = 59
FILE_ATTRIBUTES = 69
PLACE_OBJECT_3 = 70
SYMBOL_CLASS = 76
DO_ABC_2 = 82
SCENE_AND_FRAME_LABELS = 86

FA_ACTIONSCRIPT_3 = 0x08
FA_USE_GPU = 0x20
FA_DIRECT_BLIT = 0x40
DO_ABC_LAZY = 1


class SwfError(Exception):
    """The SWF cannot be read or turned into a twin."""


class Swf:
    """A parsed SWF: version, the raw frame-size rectangle, frame rate,
    frame count and the root tags as (code, body) pairs (End included)."""

    def __init__(self, version, rect, rate, frame_count, tags):
        self.version = version
        self.rect = rect
        self.rate = rate
        self.frame_count = frame_count
        self.tags = tags


def read_tags(data, pos, end):
    tags = []
    while pos + 2 <= end:
        header = struct.unpack_from("<H", data, pos)[0]
        code, length = header >> 6, header & 63
        pos += 2
        if length == 63:
            if pos + 4 > end:
                raise SwfError("truncated tag header")
            length = struct.unpack_from("<I", data, pos)[0]
            pos += 4
        if pos + length > end:
            raise SwfError(f"tag {code} runs past the end of the file")
        tags.append((code, data[pos:pos + length]))
        pos += length
        if code == END:
            break
    return tags


def parse(data):
    if data[:3] == b"CWS":
        data = data[:8] + zlib.decompress(data[8:])
    elif data[:3] != b"FWS":
        raise SwfError("not an uncompressed or zlib-compressed SWF")
    nbits = data[8] >> 3
    rect_end = 8 + (5 + nbits * 4 + 7) // 8
    rate, count = struct.unpack_from("<HH", data, rect_end)
    return Swf(data[3], data[8:rect_end], rate, count, read_tags(data, rect_end + 4, len(data)))


def encode_tag(code, body):
    if len(body) < 63:
        return struct.pack("<H", (code << 6) | len(body)) + body
    return struct.pack("<HI", (code << 6) | 63, len(body)) + body


def write(swf):
    body = b"".join(encode_tag(code, data) for code, data in swf.tags)
    if not swf.tags or swf.tags[-1][0] != END:
        body += encode_tag(END, b"")
    rest = swf.rect + struct.pack("<HH", swf.rate, swf.frame_count) + body
    return b"FWS" + bytes([swf.version]) + struct.pack("<I", 8 + len(rest)) + rest


def _string(data, pos):
    end = data.index(b"\0", pos)
    return data[pos:end].decode("utf-8", "replace"), end + 1


def _encoded_u32(n):
    out = b""
    while True:
        byte = n & 0x7F
        n >>= 7
        if n:
            out += bytes([byte | 0x80])
        else:
            return out + bytes([byte])


def exported_assets(swf):
    """Name to character id, from every ExportAssets tag of the root."""
    out = {}
    for code, body in swf.tags:
        if code == EXPORT_ASSETS:
            count = struct.unpack_from("<H", body, 0)[0]
            pos = 2
            for _ in range(count):
                char_id = struct.unpack_from("<H", body, pos)[0]
                name, pos = _string(body, pos + 2)
                out[name] = char_id
    return out


def sprite_frames(swf):
    """Character id of every DefineSprite to the 0-based root frame that
    defines it."""
    out = {}
    frame = 0
    for code, body in swf.tags:
        if code == DEFINE_SPRITE:
            out[struct.unpack_from("<H", body, 0)[0]] = frame
        elif code == SHOW_FRAME:
            frame += 1
    return out


def root_labels(swf):
    """(0-based root frame, label) for every FrameLabel of the root."""
    out = []
    frame = 0
    for code, body in swf.tags:
        if code == FRAME_LABEL:
            out.append((frame, _string(body, 0)[0]))
        elif code == SHOW_FRAME:
            frame += 1
    return out


def _check_no_avm1(code, body, where):
    """Clip actions and button actions cannot be left in an AVM2 movie; the
    base SWF is published without scripts, so finding them is a bug."""
    if code in (PLACE_OBJECT_2, PLACE_OBJECT_3) and body and body[0] & 0x80:
        raise SwfError(f"{where}: a placement still carries clip actions")
    if code == DEFINE_BUTTON_2 and len(body) >= 5 and struct.unpack_from("<H", body, 3)[0]:
        raise SwfError(f"{where}: a button still carries actions")


def _strip_sprite(body):
    """A DefineSprite body without its DoAction and DoInitAction tags."""
    sprite_id, frames = struct.unpack_from("<HH", body, 0)
    out = []
    for code, data in read_tags(body, 4, len(body)):
        if code in (DO_ACTION, DO_INIT_ACTION):
            continue
        _check_no_avm1(code, data, f"sprite {sprite_id}")
        out.append(encode_tag(code, data))
    tail = b"" if out and out[-1][:2] == b"\0\0" else encode_tag(END, b"")
    return struct.pack("<HH", sprite_id, frames) + b"".join(out) + tail


def scene_labels_tag(scenes, labels):
    """The body of DefineSceneAndFrameLabelData: scenes as (name, 0-based
    first frame), labels as (0-based frame, name)."""
    body = _encoded_u32(len(scenes))
    for name, first in scenes:
        body += _encoded_u32(first) + name.encode("utf-8") + b"\0"
    body += _encoded_u32(len(labels))
    for frame, name in labels:
        body += _encoded_u32(frame) + name.encode("utf-8") + b"\0"
    return body


def symbol_class_tag(entries):
    body = struct.pack("<H", len(entries))
    for char_id, name in entries:
        body += struct.pack("<H", char_id) + name.encode("utf-8") + b"\0"
    return body


def make_twin(base, abc, main_class, sprite_classes, scenes, version):
    """The twin of `base` (a parsed SWF 8).

    `sprite_classes` maps sprite character ids to class names; `scenes`
    lists (name, 0-based first root frame)."""
    defined_in = sprite_frames(base)
    missing = [cid for cid in sprite_classes if cid not in defined_in]
    if missing:
        raise SwfError(f"no DefineSprite for character(s) {missing}")
    per_frame = {}
    for cid, name in sorted(sprite_classes.items()):
        per_frame.setdefault(defined_in[cid], []).append((cid, name))
    per_frame.setdefault(0, []).append((0, main_class))

    labels = root_labels(base)
    out = []
    frame = 0
    has_attributes = any(code == FILE_ATTRIBUTES for code, _ in base.tags)
    if not has_attributes:
        out.append((FILE_ATTRIBUTES, struct.pack("<I", FA_ACTIONSCRIPT_3)))
    scene_tag_done = False
    for index, (code, body) in enumerate(base.tags):
        if code in (DO_ACTION, DO_INIT_ACTION, EXPORT_ASSETS):
            continue
        if code == FILE_ATTRIBUTES:
            flags = (body[0] | FA_ACTIONSCRIPT_3) & ~(FA_USE_GPU | FA_DIRECT_BLIT)
            out.append((code, bytes([flags]) + body[1:]))
            continue
        if code == DEFINE_SPRITE:
            out.append((code, _strip_sprite(body)))
            continue
        _check_no_avm1(code, body, f"root tag {index}")
        if code == SHOW_FRAME:
            if not scene_tag_done:
                out.append((SCENE_AND_FRAME_LABELS, scene_labels_tag(scenes, labels)))
                scene_tag_done = True
            if frame == 0:
                out.append((DO_ABC_2, struct.pack("<I", DO_ABC_LAZY) + b"\0" + abc))
            if frame in per_frame:
                out.append((SYMBOL_CLASS, symbol_class_tag(per_frame[frame])))
            frame += 1
        out.append((code, body))
        if code == SET_BACKGROUND_COLOR and not scene_tag_done and frame == 0:
            out.append((SCENE_AND_FRAME_LABELS, scene_labels_tag(scenes, labels)))
            scene_tag_done = True
    if frame == 0:
        raise SwfError("the base SWF has no frames")
    return Swf(version, base.rect, base.rate, base.frame_count, out)
