"""What the AS3 twin needs from an XFL document: scenes, symbol timelines,
their frame scripts and named instances, and a few publish settings.

The rules follow Al-Jazari's reader and publisher (jazari-xfl, jazari-publish)
so that the twin and Al-Jazari's own SWF agree on frames and scenes:

- a timeline's length is the end of its longest layer, guide layers
  included; scenes are concatenated, a blank scene name reads "Scene N";
- frame scripts come from normal and mask layers (hidden layers only when
  the document publishes them), top layer first;
- a script belongs to its keyframe only, not to the frames it spans.

Standard library only.
"""

import os
import re
import shutil
import xml.etree.ElementTree as ET
import zipfile

NS = "{http://ns.adobe.com/xfl/2008/}"

# Runtime classes of named instances, by kind.
SIMPLE_BUTTON = "flash.display.SimpleButton"
MOVIE_CLIP = "flash.display.MovieClip"
TEXT_FIELD = "flash.text.TextField"
VIDEO = "flash.media.Video"
ANY = "*"

_IDENTIFIER = re.compile(r"^[^\W\d]\w*$")
_AS3_RESERVED = {
    "as", "break", "case", "catch", "class", "const", "continue", "default",
    "delete", "do", "else", "extends", "false", "finally", "for", "function",
    "if", "implements", "import", "in", "instanceof", "interface", "internal",
    "is", "native", "new", "null", "package", "private", "protected", "public",
    "return", "super", "switch", "this", "throw", "to", "true", "try",
    "typeof", "use", "var", "void", "while", "with", "each", "get", "set",
    "namespace", "include", "dynamic", "final", "override", "static",
}


class XflError(Exception):
    """The document cannot be read."""


def is_identifier(name):
    """Whether `name` can be declared as an AS3 variable."""
    return bool(_IDENTIFIER.match(name)) and name not in _AS3_RESERVED


class FrameScript:
    """One keyframe's script: 0-based frame, layer position (0 is the top)
    and name, and the text with line breaks normalised to `\\n`."""

    def __init__(self, frame, layer_index, layer_name, text):
        self.frame = frame
        self.layer_index = layer_index
        self.layer_name = layer_name
        self.text = text


class Timeline:
    """A scene or symbol timeline: name, frame count, frame scripts (sorted
    by frame, then top layer first) and named instances (name to the set
    of runtime classes seen for it)."""

    def __init__(self, name):
        self.name = name
        self.frame_count = 0
        self.scripts = []
        self.instances = {}

    def scripts_by_frame(self):
        """The scripts grouped per frame, in frame order."""
        out = {}
        for script in self.scripts:
            out.setdefault(script.frame, []).append(script)
        return sorted(out.items())


class Symbol:
    """A library symbol: name, kind ("movie clip", "button", "graphic"),
    the file it came from, its AS3 linkage class and base class (or None)
    and its timeline."""

    def __init__(self, name, kind, path, linkage_class, base_class, timeline):
        self.name = name
        self.kind = kind
        self.path = path
        self.linkage_class = linkage_class
        self.base_class = base_class
        self.timeline = timeline


class Document:
    """An XFL document: its folder, name, scenes (with their display names
    and first root frames), library symbols and publish settings."""

    def __init__(self):
        self.folder = ""
        self.name = ""
        self.scenes = []
        self.symbols = {}
        self.actionscript_version = 2
        self.document_class = ""
        self.config_consts = []
        self.publish_hidden_layers = True

    def scene_table(self):
        """(display name, 0-based first root frame) per scene, as
        jazari-xfl's Document::scene_table computes it."""
        out = []
        first = 0
        for i, scene in enumerate(self.scenes):
            name = scene.name if scene.name.strip() else f"Scene {i + 1}"
            out.append((name, first))
            first += scene.frame_count
        return out

    def root_frame_count(self):
        return sum(scene.frame_count for scene in self.scenes)


def resolve_folder(path, scratch):
    """The XFL folder for a document path: an XFL folder, its .xfl file, or
    a .fla archive (extracted into `scratch`)."""
    if os.path.isdir(path):
        folder = path
    elif path.lower().endswith(".xfl") and os.path.isfile(path):
        folder = os.path.dirname(os.path.abspath(path))
    elif path.lower().endswith(".fla") and os.path.isfile(path):
        folder = os.path.join(scratch, "fla")
        if os.path.isdir(folder):
            shutil.rmtree(folder)
        try:
            with zipfile.ZipFile(path) as archive:
                archive.extractall(folder)
        except (zipfile.BadZipFile, OSError) as err:
            raise XflError(
                f"{path}: cannot extract the .fla ({err}); pass its extracted XFL folder") from err
    else:
        raise XflError(f"{path}: not an XFL folder, .xfl file or .fla archive")
    if not os.path.isfile(os.path.join(folder, "DOMDocument.xml")):
        raise XflError(f"{folder}: no DOMDocument.xml")
    return folder


def _parse(path):
    try:
        return ET.parse(path).getroot()
    except (ET.ParseError, OSError) as err:
        raise XflError(f"{path}: {err}") from err


def _int(value, default=0):
    try:
        return int(value)
    except (TypeError, ValueError):
        return default


def _normalise(text):
    return (text or "").replace("\r\n", "\n").replace("\r", "\n")


def _instance_class(element, symbols_meta):
    """The runtime class of a named element, or None when AS3 gives it no
    name (graphics, static text, shapes).

    An instance without `symbolType` is a movie clip, as jazari-xfl reads
    it: the twin's display list comes from Al-Jazari's SWF, so the slot
    type must match what Al-Jazari places there."""
    tag = element.tag[len(NS):] if element.tag.startswith(NS) else element.tag
    if tag == "DOMSymbolInstance":
        kind = element.get("symbolType", "movie clip")
        if kind == "graphic":
            return None
        if kind == "button":
            return SIMPLE_BUTTON
        meta = symbols_meta.get(element.get("libraryItemName", ""))
        # Only movie clip symbols get a generated class (twin.plan_classes).
        if meta and meta[0] == "movie clip" and meta[1]:
            return meta[1]
        return MOVIE_CLIP
    if tag in ("DOMDynamicText", "DOMInputText"):
        return TEXT_FIELD
    if tag == "DOMVideoInstance":
        return VIDEO
    if tag in ("DOMComponentInstance", "DOMTLFText"):
        return ANY
    return None


def _collect_instances(elements, timeline, symbols_meta):
    for element in elements:
        tag = element.tag[len(NS):]
        if tag == "DOMGroup":
            members = element.find(NS + "members")
            if members is not None:
                _collect_instances(members, timeline, symbols_meta)
            continue
        name = element.get("name", "")
        if not name:
            continue
        cls = _instance_class(element, symbols_meta)
        if cls is not None:
            timeline.instances.setdefault(name, set()).add(cls)


def _read_timeline(node, symbols_meta, publish_hidden):
    timeline = Timeline(node.get("name", ""))
    layers = node.find(NS + "layers")
    if layers is None:
        return timeline
    for index, layer in enumerate(layers.findall(NS + "DOMLayer")):
        kind = layer.get("layerType", "normal")
        visible = layer.get("visible", "true") != "false"
        frames = layer.find(NS + "frames")
        if frames is None:
            continue
        scripted = kind in ("normal", "masked", "guided", "mask") and (visible or publish_hidden)
        for frame in frames.findall(NS + "DOMFrame"):
            start = _int(frame.get("index"))
            timeline.frame_count = max(timeline.frame_count,
                                       start + max(1, _int(frame.get("duration"), 1)))
            elements = frame.find(NS + "elements")
            if elements is not None:
                _collect_instances(elements, timeline, symbols_meta)
            script = frame.find(NS + "Actionscript/" + NS + "script")
            if scripted and script is not None and (script.text or "").strip():
                timeline.scripts.append(
                    FrameScript(start, index, layer.get("name", ""), _normalise(script.text)))
    timeline.scripts.sort(key=lambda s: (s.frame, s.layer_index))
    return timeline


def _publish_settings(folder, doc):
    path = os.path.join(folder, "PublishSettings.xml")
    if not os.path.isfile(path):
        return
    root = _parse(path)
    profiles = root.findall("flash_profile") if root.tag != "flash_profile" else [root]
    profile = next((p for p in profiles if p.get("current") == "true"),
                   profiles[0] if profiles else None)
    props = profile.find("PublishFlashProperties") if profile is not None else None
    if props is None:
        return

    def text(name):
        node = props.find(name)
        return (node.text or "").strip() if node is not None else ""

    version = re.match(r"\d+", text("ActionScriptVersion"))
    if version:
        doc.actionscript_version = int(version.group(0))
    doc.document_class = text("DocumentClass")
    hidden = text("InvisibleLayer")
    if hidden:
        doc.publish_hidden_layers = _int(hidden, 1) != 0
    doc.config_consts = split_config(text("AS3ConfigConst"))


def split_config(value):
    """`NS::NAME=value;` pairs of AS3ConfigConst, split outside quotes."""
    out = []
    current = ""
    quote = None
    for ch in value:
        if quote:
            current += ch
            if ch == quote:
                quote = None
        elif ch in "\"'":
            quote = ch
            current += ch
        elif ch == ";":
            if current.strip():
                out.append(current.strip())
            current = ""
        else:
            current += ch
    if current.strip():
        out.append(current.strip())
    return [entry for entry in out if "::" in entry and "=" in entry]


def read_document(folder):
    """Reads DOMDocument.xml, the symbol files it includes and
    PublishSettings.xml."""
    doc = Document()
    doc.folder = folder
    root = _parse(os.path.join(folder, "DOMDocument.xml"))
    xfl_files = [f for f in os.listdir(folder) if f.lower().endswith(".xfl")]
    base = os.path.splitext(xfl_files[0])[0] if len(xfl_files) == 1 else os.path.basename(
        os.path.normpath(folder))
    doc.name = base
    _publish_settings(folder, doc)

    # First pass over the symbol files: kinds and linkage classes, needed to
    # type instances wherever they are placed.
    symbol_roots = []
    symbols = root.find(NS + "symbols")
    for include in symbols.findall(NS + "Include") if symbols is not None else []:
        href = include.get("href", "")
        path = os.path.join(folder, "LIBRARY", *href.split("/"))
        if not os.path.isfile(path):
            continue
        symbol_roots.append((path, _parse(path)))
    meta = {}
    for path, node in symbol_roots:
        name = node.get("name", "")
        kind = node.get("symbolType", "movie clip")
        linkage = None
        if node.get("linkageExportForAS") == "true" and node.get("linkageClassName"):
            linkage = node.get("linkageClassName")
        meta[name] = (kind, linkage, node.get("linkageBaseClass") or None, path)

    for path, node in symbol_roots:
        name = node.get("name", "")
        kind, linkage, base, _ = meta[name]
        tl_node = node.find(NS + "timeline/" + NS + "DOMTimeline")
        timeline = (_read_timeline(tl_node, meta, doc.publish_hidden_layers)
                    if tl_node is not None else Timeline(name))
        doc.symbols[name] = Symbol(name, kind, path, linkage, base, timeline)

    timelines = root.find(NS + "timelines")
    for node in timelines.findall(NS + "DOMTimeline") if timelines is not None else []:
        doc.scenes.append(_read_timeline(node, meta, doc.publish_hidden_layers))
    return doc
