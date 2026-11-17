"""Behaviour fixtures for the AS2 class jazari.as3.Runtime (the runtime of the
AS3-to-AS2 translator, docs/research/as3-to-as2.md, sections 3.3 and 6.4).

Each fixture is one small AS2 document, built two ways from the same scripts:

  * a hand-written XFL, published by jazari-cli (Rascal) and run headless in
    Ruffle, with and without injected clicks;
  * a FLA built by JSFL in Flash 8 and run with Test Movie (its own compiler
    and player), traces captured from the Output panel.

Our SWF is also played in Flash 8's Test Movie player, loaded into _level0 by
a one-line host movie. The class file (crates/jazari-as3/runtime/Runtime.as)
is copied next to every document: the CLI puts the document folder on its
class path, and Flash 8's default class path has ".".

usage (python -I build.py <command> <fixture> <out> [options]):
  xfl      writes <out>/xfl/<fixture>/
  ruffle   xfl, then publish and render: <out>/ruffle/<fixture>/  (--cli EXE)
  twin     for a fixture with AS3 scripts (rt-operands): runs them in the AS3
           twin (tools/as3-oracle, Ruffle's AVM2): <out>/twin/<fixture>/
  flash8   builds the FLA in Flash 8 and captures Test Movie:
           <out>/f8/<fixture>/, <out>/cap/<fixture>/          (--oracle DIR)
  host     plays <out>/ruffle/<fixture>/<fixture>.swf in Flash 8:
           <out>/host/h-<fixture>/, <out>/cap/h-<fixture>/    (--oracle DIR)
  dump     disassembles both SWFs into <out>/dump/<fixture>-{ours,flash8}.txt
  compare  diffs the traces line by line: Ruffle against Flash 8's own build,
           against our SWF in Flash 8 and against expected-trace.txt; Ruffle's
           injected-click run against expected-click-trace.txt; the twin's
           trace against expected-as3-trace.txt, and the lines that go
           through the runtime ("R" lines) against the twin's AS3 lines
  save     writes expected-trace.txt (Flash 8's Test Movie trace),
           expected-click-trace.txt (Ruffle with clicks) and
           expected-as3-trace.txt (the twin) into the fixture
  facts    for rt-operands, from the saved traces: per operator and left
           operand, the right operands (#0 to #12) where Flash Player 8
           differs from AS3, and the string pairs that differ
  all      ruffle, twin, flash8, host, dump and compare, in that order
<fixture> is rt-listen, rt-import, rt-scope, rt-convert, rt-operands or all.
--oracle is the tools/oracle folder whose run-jsfl.ps1, capture-trace.ps1 and
flash-lock.ps1 take the shared Flash lock (default: this repository's). Paths
must be ASCII (Flash 8 JSFL). Results and their reading: RESULTS.md.
"""
import argparse
import html
import json
import os
import re
import shutil
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.normpath(os.path.join(HERE, "..", "..", "..", ".."))
RUNTIME = os.path.join(REPO, "crates", "jazari-as3", "runtime", "Runtime.as")
CLASS_FILES = {"jazari/as3/Runtime.as": RUNTIME}

# Symbols: buttons have four state frames; clips have an art layer and an
# actions layer with the scripts {0-based frame: file}. Instances are placed
# on one "objects" layer spanning their scene; positions are stage pixels.
FIXTURES = {
    "rt-listen": {
        "symbols": {
            "Btn": {"kind": "button"},
            "Clip": {"kind": "movie clip", "frames": 2, "scripts": {0: "Clip-1.as"}, "color": "#3366CC"},
            "Box": {"kind": "movie clip", "frames": 1, "scripts": {}, "color": "#996633"},
        },
        "scenes": [
            {
                "name": "Scene 1",
                "frames": 2,
                "scripts": {0: "root-1.as", 1: "root-2.as"},
                "labels": {},
                "instances": [
                    ("Btn", "btn", 60, 50), ("Btn", "btn2", 160, 50), ("Clip", "mc", 260, 50),
                    ("Box", "box", 60, 150), ("Box", "box2", 160, 150), ("Box", "box3", 260, 150),
                    ("Box", "box4", 340, 150),
                ],
            },
        ],
        # Ruffle: frames to run, and clicks after the movie stopped on frame 2:
        # btn2 (mouseDown listeners), btn (four click and mouseUp listeners;
        # leaving btn2 fires its rollOut), box3 and box (click on clips).
        "ruffle_frames": 8,
        "clicks": ["4:160,50", "5:60,50", "6:260,150", "7:60,150"],
        "play_sec": 5,
    },
    "rt-import": {
        "symbols": {
            "Btn": {"kind": "button"},
            "Box": {"kind": "movie clip", "frames": 1, "scripts": {}, "color": "#996633"},
        },
        "scenes": [
            {
                "name": "Scene 1",
                "frames": 1,
                "scripts": {0: "root-1.as"},
                "labels": {},
                "instances": [("Btn", "btn", 100, 100), ("Box", "clip", 250, 100)],
            },
        ],
        "ruffle_frames": 4,
        "clicks": ["2:100,100", "3:250,100"],
        "play_sec": 4,
    },
    "rt-convert": {
        "symbols": {},
        "scenes": [
            {"name": "Scene 1", "frames": 1, "scripts": {0: "root-1.as"}, "labels": {}, "instances": []},
        ],
        "ruffle_frames": 2,
        "clicks": [],
        "play_sec": 4,
    },
    # The operator matrix; as3-1.as is the same program in AS3 for the twin.
    "rt-operands": {
        "symbols": {},
        "scenes": [
            {"name": "Scene 1", "frames": 1, "scripts": {0: "root-1.as"}, "labels": {}, "instances": [],
             "as3": {0: "as3-1.as"}},
        ],
        "ruffle_frames": 2,
        "clicks": [],
        "play_sec": 6,
        # Lines where Ruffle's AVM1 differs from Flash Player 8, pinned:
        # Flash Player 8 sorts "" after every other string, Ruffle first.
        "ruffle_pinned": [f"B{op} {s}" for op in ("<", ">", "<=", ">=")
                          for s in ("''", "'12'", "' 12 '", "'012'", "'abc'")]
                         + ["S '' '#32'", "S '#32' ''", "S '' '0'"],
    },
    "rt-scope": {
        "symbols": {
            "Clip2": {"kind": "movie clip", "frames": 3, "scripts": {0: "Clip2-1.as"}, "color": "#3366CC"},
        },
        "scenes": [
            {
                "name": "A",
                "frames": 3,
                "scripts": {0: "A-1.as", 1: "A-2.as", 2: "A-3.as"},
                "labels": {},
                "instances": [("Clip2", "mc", 200, 150)],
            },
            {"name": "B", "frames": 4, "scripts": {0: "B-1.as"}, "labels": {1: "btwo", 3: "bfour"}, "instances": []},
        ],
        "ruffle_frames": 8,
        "clicks": [],
        "play_sec": 5,
    },
}

BUTTON_COLORS = ["#33CC33", "#FFCC00", "#CC3333", "#000000"]


def write_text(path, text):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w", encoding="utf-8", newline="\n") as f:
        f.write(text)


def script(fixture, name):
    with open(os.path.join(HERE, fixture, name), encoding="ascii") as f:
        return f.read()


def copy_classes(folder):
    for rel, src in CLASS_FILES.items():
        dst = os.path.join(folder, *rel.split("/"))
        os.makedirs(os.path.dirname(dst), exist_ok=True)
        shutil.copyfile(src, dst)


def fresh(folder):
    if os.path.isdir(folder):
        shutil.rmtree(folder)
    os.makedirs(folder)


# ---- XFL (Ruffle side) ----

def esc(s):
    return html.escape(s, quote=True)


RECT = ('<DOMShape><fills><FillStyle index="1"><SolidColor color="{c}"/></FillStyle></fills>'
        '<edges><Edge fillStyle1="1" edges="!-600 -300|600 -300!600 -300|600 300'
        '!600 300|-600 300!-600 300|-600 -300"/></edges></DOMShape>')


def frame_xml(index, duration, script_text=None, label=None, elements=""):
    lab = f' labelType="name" name="{esc(label)}"' if label else ""
    sc = f"<Actionscript><script>{esc(script_text)}</script></Actionscript>" if script_text else ""
    return (f'<DOMFrame index="{index}" duration="{duration}" keyMode="9728"{lab}>{sc}'
            f"<elements>{elements}</elements></DOMFrame>")


def keyed_layer(name, total, scripts, labels):
    keys = sorted({0} | set(scripts) | set(labels))
    frames = []
    for i, k in enumerate(keys):
        end = keys[i + 1] if i + 1 < len(keys) else total
        frames.append(frame_xml(k, end - k, scripts.get(k), labels.get(k)))
    return f'<DOMLayer name="{name}"><frames>{"".join(frames)}</frames></DOMLayer>'


def instance_xml(symbols, symbol, name, x, y):
    kind = symbols[symbol]["kind"]
    return (f'<DOMSymbolInstance libraryItemName="{symbol}" symbolType="{kind}" name="{name}">'
            f'<matrix><Matrix tx="{x}" ty="{y}"/></matrix>'
            "<transformationPoint><Point/></transformationPoint></DOMSymbolInstance>")


def symbol_xml(fixture, name, spec):
    if spec["kind"] == "button":
        frames = "".join(frame_xml(i, 1, elements=RECT.format(c=c)) for i, c in enumerate(BUTTON_COLORS))
        layers = f'<DOMLayer name="art"><frames>{frames}</frames></DOMLayer>'
    else:
        n = spec["frames"]
        scripts = {k: script(fixture, v) for k, v in spec["scripts"].items()}
        art = frame_xml(0, n, elements=RECT.format(c=spec["color"]))
        layers = (keyed_layer("actions", n, scripts, {})
                  + f'<DOMLayer name="art"><frames>{art}</frames></DOMLayer>')
    return ('<DOMSymbolItem xmlns="http://ns.adobe.com/xfl/2008/" '
            f'name="{name}" symbolType="{spec["kind"]}"><timeline><DOMTimeline name="{name}">'
            f"<layers>{layers}</layers></DOMTimeline></timeline></DOMSymbolItem>")


def build_xfl(fixture, out, as3=False):
    """The fixture as an XFL document. With as3, the scenes' AS3 scripts
    (the "as3" entries) in an ActionScript 3 document, for the AS3 twin."""
    spec = FIXTURES[fixture]
    folder = os.path.join(out, "twin-xfl" if as3 else "xfl", fixture)
    fresh(folder)
    timelines = []
    for scene in spec["scenes"]:
        n = scene["frames"]
        sources = scene.get("as3", {}) if as3 else scene["scripts"]
        scripts = {k: script(fixture, v) for k, v in sources.items()}
        layers = [keyed_layer("actions", n, scripts, scene["labels"])]
        if scene["instances"]:
            els = "".join(instance_xml(spec["symbols"], *i) for i in scene["instances"])
            layers.append(f'<DOMLayer name="objects"><frames>{frame_xml(0, n, elements=els)}</frames></DOMLayer>')
        timelines.append(f'<DOMTimeline name="{esc(scene["name"])}"><layers>{"".join(layers)}</layers></DOMTimeline>')
    includes = "".join(f'<Include href="{name}.xml"/>' for name in spec["symbols"])
    doc = ('<?xml version="1.0" encoding="UTF-8"?>\n'
           '<DOMDocument xmlns="http://ns.adobe.com/xfl/2008/" width="400" height="300" '
           'frameRate="12" backgroundColor="#FFFFFF" xflVersion="2.0">'
           f'<symbols>{includes}</symbols><timelines>{"".join(timelines)}</timelines></DOMDocument>\n')
    write_text(os.path.join(folder, "DOMDocument.xml"), doc)
    for name, sym in spec["symbols"].items():
        write_text(os.path.join(folder, "LIBRARY", name + ".xml"), symbol_xml(fixture, name, sym) + "\n")
    if as3:
        write_text(os.path.join(folder, "PublishSettings.xml"), AS3_PUBLISH)
    else:
        copy_classes(folder)
    return folder


AS3_PUBLISH = """<?xml version="1.0" encoding="UTF-8"?>
<flash_profiles>
  <flash_profile version="1.0" name="Default" current="true">
    <PublishFlashProperties enabled="true">
      <Version>8</Version>
      <ActionScriptVersion>3</ActionScriptVersion>
      <AS3Strict>2</AS3Strict>
    </PublishFlashProperties>
  </flash_profile>
</flash_profiles>
"""


def run_twin(fixture, out, cli):
    """Runs the fixture's AS3 scripts in the AS3 twin (Ruffle's AVM2):
    <out>/twin/<fixture>/twin-trace.txt."""
    spec = FIXTURES[fixture]
    if not any(s.get("as3") for s in spec["scenes"]):
        return
    xfl = build_xfl(fixture, out, as3=True)
    folder = os.path.join(out, "twin", fixture)
    fresh(folder)
    twin = os.path.join(REPO, "tools", "as3-oracle", "twin.py")
    cmd = [sys.executable, "-I", twin, xfl, "--trace-only", "--frames", str(spec["ruffle_frames"]),
           "--out", os.path.join(folder, "work"), "--cli", cli]
    r = subprocess.run(cmd, capture_output=True, text=True, env=dict(os.environ, JAZARI_FORCE_CPU="1"))
    write_text(os.path.join(folder, "twin-log.txt"), r.stderr)
    # --trace-only prints the trace lines and nothing else on stdout.
    traces = r.stdout.splitlines()
    write_text(os.path.join(folder, "twin-trace.txt"), "".join(t + "\n" for t in traces))
    print(f"[{fixture}] twin exit {r.returncode}, {len(traces)} trace lines")


def run_ruffle(fixture, out, cli):
    spec = FIXTURES[fixture]
    xfl = build_xfl(fixture, out)
    folder = os.path.join(out, "ruffle", fixture)
    fresh(folder)
    swf = os.path.join(folder, fixture + ".swf")
    env = dict(os.environ, JAZARI_FORCE_CPU="1")
    pub = subprocess.run([cli, "publish", xfl, swf], capture_output=True, text=True, env=env)
    write_text(os.path.join(folder, "publish.txt"), pub.stdout + pub.stderr)
    print(f"[{fixture}] publish exit {pub.returncode}")
    if pub.returncode != 0:
        print(pub.stderr)
        return
    runs = [("trace", [])]
    if spec["clicks"]:
        runs.append(("click-trace", spec["clicks"]))
    for label, clicks in runs:
        cmd = [cli, "render", swf, os.path.join(folder, "png-" + label), "--frames", str(spec["ruffle_frames"])]
        for c in clicks:
            cmd += ["--click", c]
        r = subprocess.run(cmd, capture_output=True, text=True, env=env)
        write_text(os.path.join(folder, label + "-log.txt"), r.stdout + r.stderr)
        traces = [line[len("log Trace: "):] for line in r.stdout.splitlines() if line.startswith("log Trace: ")]
        write_text(os.path.join(folder, "ruffle-" + label + ".txt"), "".join(t + "\n" for t in traces))
        others = [line for line in r.stdout.splitlines() if line.startswith("log ") and not line.startswith("log Trace: ")]
        print(f"[{fixture}] render {label}: exit {r.returncode}, {len(traces)} trace lines, {len(others)} other log lines")


# ---- Flash 8 side ----

def file_uri(path):
    full = os.path.abspath(path)
    if any(ord(ch) > 126 for ch in full):
        raise SystemExit(f"Flash 8 JSFL cannot use non-ASCII paths: {full}")
    return "file:///" + full[0] + "|/" + full[3:].replace("\\", "/").replace("%", "%25").replace(" ", "%20")


def oracle_script(oracle, name):
    return os.path.join(oracle, name)


def powershell(args):
    cmd = ["powershell", "-NoProfile", "-ExecutionPolicy", "Bypass", "-File"] + args
    print("$ " + " ".join(cmd))
    return subprocess.run(cmd, env=dict(os.environ, JAZARI_FORCE_CPU="1")).returncode


def jsfl_spec(fixture):
    spec = FIXTURES[fixture]
    symbols = []
    for name, sym in spec["symbols"].items():
        entry = {"name": name, "kind": sym["kind"]}
        if sym["kind"] != "button":
            entry.update(frames=sym["frames"], color=sym["color"],
                         scripts={str(k): script(fixture, v) for k, v in sym["scripts"].items()})
        symbols.append(entry)
    scenes = [{"name": s["name"], "frames": s["frames"],
               "scripts": {str(k): script(fixture, v) for k, v in s["scripts"].items()},
               "labels": {str(k): v for k, v in s["labels"].items()},
               "instances": [list(i) for i in s["instances"]]} for s in spec["scenes"]]
    return {"name": fixture, "symbols": symbols, "scenes": scenes}


def run_flash8(fixture, out, oracle):
    folder = os.path.join(out, "f8", fixture)
    fresh(folder)
    copy_classes(folder)
    uri = file_uri(folder) + "/"
    prelude = (f'var JZ_OUT = "{uri}"; var JZ_LOG = "{uri}build.log";\n'
               f"var SPEC = {json.dumps(jsfl_spec(fixture), ensure_ascii=True)};\n")
    with open(os.path.join(HERE, "builder.jsfl"), encoding="ascii") as f:
        body = f.read()
    jsfl = os.path.join(folder, "build.jsfl")
    with open(jsfl, "w", encoding="ascii", newline="\n") as f:
        f.write(prelude + body)
    code = powershell([oracle_script(oracle, "run-jsfl.ps1"), "-Script", jsfl,
                       "-Log", os.path.join(folder, "build.log"), "-TimeoutSec", "180"])
    print(f"[{fixture}] Flash 8 build exit {code}")
    if code != 0:
        return
    capture(fixture, os.path.join(out, "f8"), os.path.join(out, "cap"), oracle, FIXTURES[fixture]["play_sec"])


def capture(name, fixtures_root, work_root, oracle, play_sec, extra=None):
    work = os.path.join(work_root, name)
    os.makedirs(work, exist_ok=True)
    copy_classes(work)
    for dst, src in (extra or {}).items():
        shutil.copyfile(src, os.path.join(work, dst))
    code = powershell([oracle_script(oracle, "capture-trace.ps1"), "-Name", name,
                       "-FixturesRoot", fixtures_root, "-WorkDir", work_root,
                       "-PlaySec", str(play_sec), "-NoInstall"])
    print(f"[{name}] capture exit {code}")


HOST_JSFL = r'''
var OUT = JZ_OUT, LOG = JZ_LOG;
FLfile.write(LOG, "");
function log(m) { FLfile.write(LOG, m + "\n", "append"); }
var doc = null;
try {
  doc = fl.createDocument();
  doc.width = 400; doc.height = 300; doc.frameRate = 12;
  doc.getTimeline().layers[0].frames[0].actionScript =
      'trace("host: player " + getVersion());\nloadMovieNum("ours.swf", 0);\n';
  log("saved " + fl.saveDocument(doc, OUT + NAME + ".fla"));
} catch (e) { log("ERROR: " + e); }
try { if (doc) fl.closeDocument(doc, false); } catch (e) { log("close: " + e); }
log("DONE");
fl.quit(false);
'''


def run_host(fixture, out, oracle):
    ours = os.path.join(out, "ruffle", fixture, fixture + ".swf")
    if not os.path.isfile(ours):
        raise SystemExit(f"missing {ours}: run the ruffle step first")
    name = "h-" + fixture
    folder = os.path.join(out, "host", name)
    fresh(folder)
    uri = file_uri(folder) + "/"
    jsfl = os.path.join(folder, "build.jsfl")
    with open(jsfl, "w", encoding="ascii", newline="\n") as f:
        f.write(f'var JZ_OUT = "{uri}"; var JZ_LOG = "{uri}build.log"; var NAME = "{name}";\n' + HOST_JSFL)
    code = powershell([oracle_script(oracle, "run-jsfl.ps1"), "-Script", jsfl,
                       "-Log", os.path.join(folder, "build.log")])
    print(f"[{name}] host build exit {code}")
    if code != 0:
        return
    capture(name, os.path.join(out, "host"), os.path.join(out, "cap"), oracle,
            FIXTURES[fixture]["play_sec"], {"ours.swf": ours})


# ---- Evidence ----

def run_dump(fixture, out):
    swfdump = os.path.join(REPO, "tools", "oracle", "swfdump.py")
    folder = os.path.join(out, "dump")
    os.makedirs(folder, exist_ok=True)
    for label, swf in (("ours", os.path.join(out, "ruffle", fixture, fixture + ".swf")),
                       ("flash8", os.path.join(out, "f8", fixture, "flash8.swf"))):
        if not os.path.isfile(swf):
            print(f"[{fixture}] no {swf}")
            continue
        r = subprocess.run([sys.executable, "-I", swfdump, swf], capture_output=True, text=True)
        write_text(os.path.join(folder, f"{fixture}-{label}.txt"), r.stdout + r.stderr)
        print(f"[{fixture}] dump {label}: {len(r.stdout.splitlines())} lines")


def read_lines(path):
    if not os.path.isfile(path):
        return None
    with open(path, "rb") as f:
        text = f.read().decode("utf-8", "replace").lstrip("\ufeff")
    lines = text.replace("\r\n", "\n").replace("\r", "\n").split("\n")
    while lines and not lines[-1].strip():
        lines.pop()
    return lines


def run_compare(fixture, out):
    traces = {
        "ruffle": os.path.join(out, "ruffle", fixture, "ruffle-trace.txt"),
        "flash8-own": os.path.join(out, "cap", fixture, "trace.txt"),
        "flash8-ours": os.path.join(out, "cap", "h-" + fixture, "trace.txt"),
        "expected": os.path.join(HERE, fixture, "expected-trace.txt"),
        "ruffle-clicks": os.path.join(out, "ruffle", fixture, "ruffle-click-trace.txt"),
        "expected-clicks": os.path.join(HERE, fixture, "expected-click-trace.txt"),
    }
    loaded = {k: read_lines(v) for k, v in traces.items()}
    # The host movie prints the player version before it loads ours.
    hosted = loaded["flash8-ours"]
    if hosted is not None:
        for line in hosted:
            if line.startswith("host: "):
                print(f"[{fixture}] flash8-ours {line}")
        loaded["flash8-ours"] = [x for x in hosted if not x.startswith("host: ")]
    pairs = [("ruffle", "flash8-own"), ("ruffle", "flash8-ours"), ("flash8-own", "flash8-ours"),
             ("ruffle", "expected")]
    if FIXTURES[fixture]["clicks"]:
        pairs.append(("ruffle-clicks", "expected-clicks"))
    for left, right in pairs:
        a, b = loaded[left], loaded[right]
        if a is None or b is None:
            missing = [traces[n] for n, v in ((left, a), (right, b)) if v is None]
            print(f"[{fixture}] {left} vs {right}: missing " + ", ".join(missing))
            continue
        diffs = [i for i in range(max(len(a), len(b))) if i >= len(a) or i >= len(b) or a[i] != b[i]]
        pinned = set(FIXTURES[fixture].get("ruffle_pinned", [])) if left == "ruffle" else set()
        known = [i for i in diffs if i < len(a) and i < len(b)
                 and a[i].split(":")[0] == b[i].split(":")[0] and a[i].split(":")[0] in pinned]
        diffs = [i for i in diffs if i not in known]
        verdict = "identical" if not diffs else f"{len(diffs)} differing lines, first at line {diffs[0] + 1}"
        if known:
            verdict += f" (apart from {len(known)} pinned lines of {len(pinned)})"
        print(f"[{fixture}] {left} ({len(a)} lines) vs {right} ({len(b)} lines): {verdict}")
        for i in diffs[:20]:
            print(f"    {i + 1}: {left} {a[i] if i < len(a) else '<none>'!r}")
            print(f"    {i + 1}: {right} {b[i] if i < len(b) else '<none>'!r}")
    compare_twin(fixture, out, loaded)


def compare_twin(fixture, out, loaded):
    """For a fixture with AS3 scripts: the twin's trace against the saved
    expected-as3-trace.txt, and the AS2 lines that go through the runtime
    ("R" lines) of each player against the twin's lines of the same
    operator and operands ("B", "U" and "S" lines, AS3's own results)."""
    if not any(s.get("as3") for s in FIXTURES[fixture]["scenes"]):
        return
    twin = read_lines(os.path.join(out, "twin", fixture, "twin-trace.txt"))
    saved = read_lines(os.path.join(HERE, fixture, "expected-as3-trace.txt"))
    if twin is None or saved is None:
        print(f"[{fixture}] twin vs expected-as3: missing")
    else:
        same = twin == saved
        print(f"[{fixture}] twin ({len(twin)} lines) vs expected-as3 ({len(saved)} lines): "
              + ("identical" if same else "differ"))
    as3 = twin if twin is not None else saved
    if as3 is None:
        return
    # "R+ 0: …" pairs with the twin's "B+ 0: …", "RU 0: …" with "U 0: …".
    keys = {line[1:] if line.startswith("B") else line for line in as3}
    for player in ("ruffle", "flash8-own", "flash8-ours"):
        rt = [line[1:] for line in loaded[player] or [] if line.startswith("R")]
        if not rt:
            continue
        bad = [k for k in rt if k not in keys]
        print(f"[{fixture}] {player} R lines ({len(rt)}) against the twin's AS3 lines: "
              + ("all equal" if not bad else f"{len(bad)} differ"))
        for k in bad[:20]:
            print(f"    R{k}")


def cells(lines, tag):
    """The results of the trace lines starting with tag, by the rest of
    their head ("+ 0" for "B+ 0: ..."): quoted strings may hold spaces."""
    out = {}
    for line in lines or []:
        if line.startswith(tag):
            head, _, rest = line.partition(":")
            out[head[len(tag):]] = re.findall(r"'[^']*'|\S+", rest)
    return out


def run_facts(fixture):
    """For a fixture with AS3 scripts (rt-operands): per operator, the
    pairs of operands where the saved Flash Player 8 trace differs from the
    saved AS3 twin trace (the table of docs/research/as3-to-as2.md, 2.8)."""
    as2 = read_lines(os.path.join(HERE, fixture, "expected-trace.txt"))
    as3 = read_lines(os.path.join(HERE, fixture, "expected-as3-trace.txt"))
    if as2 is None or as3 is None:
        print(f"[{fixture}] facts: no saved traces")
        return
    for tag, what in (("B", "binary"), ("U ", "unary")):
        a2, a3 = cells(as2, tag), cells(as3, tag)
        for key in a2:
            diffs = [j for j, (x, y) in enumerate(zip(a2[key], a3.get(key, []))) if x != y]
            if diffs:
                print(f"[{fixture}] {what} {key}: {len(diffs)} of {len(a2[key])} differ: "
                      + ", ".join(f"#{j} {a2[key][j]} (AS3 {a3[key][j]})" for j in diffs))
    pairs = [line for line in as2 if line.startswith("S ") and line not in as3]
    print(f"[{fixture}] string pairs that differ: {len(pairs)}")


def run_save(fixture, out):
    """Installs Flash 8's Test Movie trace, Ruffle's injected-click trace and
    the AS3 twin's trace as the fixture's expected traces, normalised to LF
    without a BOM."""
    for src, dst in ((os.path.join(out, "cap", fixture, "trace.txt"), "expected-trace.txt"),
                     (os.path.join(out, "ruffle", fixture, "ruffle-click-trace.txt"), "expected-click-trace.txt"),
                     (os.path.join(out, "twin", fixture, "twin-trace.txt"), "expected-as3-trace.txt")):
        lines = read_lines(src)
        if lines is None:
            continue
        write_text(os.path.join(HERE, fixture, dst), "".join(x + "\n" for x in lines))
        print(f"[{fixture}] wrote {dst} ({len(lines)} lines)")


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("command", choices=["xfl", "ruffle", "twin", "flash8", "host", "dump", "compare", "save",
                                       "facts", "all"])
    p.add_argument("fixture", choices=sorted(FIXTURES) + ["all"])
    p.add_argument("out")
    p.add_argument("--cli", default=os.path.join(REPO, "target", "debug", "jazari-cli.exe"))
    p.add_argument("--oracle", default=os.path.join(REPO, "tools", "oracle"))
    a = p.parse_args()
    out = os.path.abspath(a.out)
    for fixture in sorted(FIXTURES) if a.fixture == "all" else [a.fixture]:
        if a.command == "xfl":
            print(build_xfl(fixture, out))
        if a.command in ("ruffle", "all"):
            run_ruffle(fixture, out, a.cli)
        if a.command in ("twin", "all"):
            run_twin(fixture, out, a.cli)
        if a.command in ("flash8", "all"):
            run_flash8(fixture, out, a.oracle)
        if a.command in ("host", "all"):
            run_host(fixture, out, a.oracle)
        if a.command in ("dump", "all"):
            run_dump(fixture, out)
        if a.command in ("compare", "all"):
            run_compare(fixture, out)
        if a.command == "save":
            run_save(fixture, out)
        if a.command == "facts" and any(s.get("as3") for s in FIXTURES[fixture]["scenes"]):
            run_facts(fixture)


if __name__ == "__main__":
    main()
