"""The AS3 twin: an AS3 behavioural oracle for Al-Jazari's AS3 translation.

usage: python tools/as3-oracle/twin.py <xfl> [--click F:X,Y]... [--frames N]
                                       [--compare | --against FILE.swf]
                                       [--expect FILE] ...

Builds the twin of an XFL document whose frame scripts are ActionScript 3:
Al-Jazari's SWF 8 of the document (published from a script-free copy), with
the frame scripts compiled by Ruffle's asc.jar into timeline classes the
way Animate arranges them, then runs it in Ruffle's AVM2 through
`jazari-cli render` and prints the run. With --compare it also runs
Al-Jazari's own SWF 8 of the document (once jazari-cli translates AS3) with
the same clicks and frames and diffs the two runs; --expect diffs the
twin's trace with a hand-written expected trace. See README.md.

Python 3.11, standard library only; Java runs asc.jar.
"""

import argparse
import difflib
import glob
import os
import re
import shutil
import subprocess
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import as3gen  # noqa: E402
import swftwin  # noqa: E402
import xfl  # noqa: E402

REPO = os.path.normpath(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", ".."))
MARKER = "__jztwin_"
MOVIE_CLIP = "flash.display.MovieClip"

# Exit codes.
OK = 0
DIFFERENT = 1
USAGE = 2
FAILED = 3

# Lines of `jazari-cli render` output that belong to the run report.
_REPORT_LINE = re.compile(r"^(click after tick \d+ |tick \d+: root frame |log \w+: )")
# Messages of a jazari-cli that compiles AS3 scripts as AS2.
_NO_TRANSLATOR = "compiles ActionScript 2 only"


class TwinError(Exception):
    """The twin could not be built or run; the message says why."""


def note(message):
    print(message, file=sys.stderr)


# --- tools -----------------------------------------------------------------

def _newest(paths):
    paths = [p for p in paths if os.path.isfile(p)]
    return max(paths, key=os.path.getmtime) if paths else None


def find_cli(explicit):
    if explicit or os.environ.get("JAZARI_CLI"):
        path = explicit or os.environ["JAZARI_CLI"]
        if not os.path.isfile(path):
            raise TwinError(f"jazari-cli not found at {path}")
        return path
    exe = "jazari-cli.exe" if os.name == "nt" else "jazari-cli"
    target = os.path.join(REPO, "target")
    candidates = []
    for pattern in ("debug", "release", os.path.join("*", "debug"), os.path.join("*", "release")):
        candidates += glob.glob(os.path.join(target, pattern, exe))
    for path in sorted(set(candidates), key=os.path.getmtime, reverse=True):
        try:
            result = subprocess.run([path, "help"], capture_output=True, text=True,
                                    encoding="utf-8", errors="replace", env=_env(), timeout=60)
        except (OSError, subprocess.TimeoutExpired):
            continue
        if "--click" in result.stdout + result.stderr:
            return path
    raise TwinError("no jazari-cli with --click under target/; build it "
                    "(cargo build -p jazari-cli) or pass --cli")


def find_asc(explicit):
    path = explicit or os.environ.get("JAZARI_ASC")
    if path:
        if not os.path.isfile(path):
            raise TwinError(f"asc.jar not found at {path}")
        return path
    homes = [os.environ.get("CARGO_HOME"), os.path.join(os.path.expanduser("~"), ".cargo"),
             r"C:\dev\rust\cargo"]
    found = []
    for home in filter(None, homes):
        found += glob.glob(os.path.join(home, "git", "checkouts", "ruffle-*", "*", "tools",
                                        "asc", "asc.jar"))
    rev = _ruffle_rev()
    pinned = [p for p in found if rev and os.path.basename(
        os.path.dirname(os.path.dirname(os.path.dirname(p)))).startswith(rev[:7])]
    path = _newest(pinned) or _newest(found)
    if not path:
        raise TwinError("asc.jar not found in Cargo's Ruffle checkout; pass --asc or set "
                        "JAZARI_ASC")
    return path


def _ruffle_rev():
    try:
        lock = open(os.path.join(REPO, "Cargo.lock"), encoding="utf-8").read()
    except OSError:
        return None
    m = re.search(r"github\.com/ruffle-rs/ruffle\?rev=([0-9a-f]+)", lock)
    return m.group(1) if m else None


def find_playerglobal(explicit):
    path = explicit or os.environ.get("JAZARI_PLAYERGLOBAL")
    if path:
        if not os.path.isfile(path):
            raise TwinError(f"playerglobal_import.abc not found at {path}")
        return path
    found = []
    for depth in ("*", os.path.join("*", "*")):
        found += glob.glob(os.path.join(REPO, "target", depth, "build", "ruffle_core-*", "out",
                                        "playerglobal_import.abc"))
    path = _newest(found)
    if not path:
        raise TwinError("playerglobal_import.abc not found under target/*/build/ruffle_core-*/out; "
                        "build jazari-cli first, or pass --playerglobal")
    return path


def find_java(explicit):
    path = explicit or shutil.which("java")
    if not path and os.environ.get("JAVA_HOME"):
        path = shutil.which("java", path=os.path.join(os.environ["JAVA_HOME"], "bin"))
    if not path:
        raise TwinError("java not found; source tools/env.sh (or env.ps1) or pass --java")
    return path


def _env():
    env = dict(os.environ)
    # Never load the GPU: every jazari-cli run renders on the software adapter.
    env["JAZARI_FORCE_CPU"] = "1"
    return env


def _run(cmd, cwd=None, timeout=900):
    try:
        return subprocess.run(cmd, cwd=cwd, capture_output=True, text=True, encoding="utf-8",
                              errors="replace", env=_env(), timeout=timeout)
    except OSError as err:
        raise TwinError(f"cannot run {cmd[0]}: {err}") from err
    except subprocess.TimeoutExpired as err:
        raise TwinError(f"{os.path.basename(cmd[0])} timed out after {timeout} s") from err


# --- classes ---------------------------------------------------------------

class Plan:
    """The classes of a twin: the root class, and per library symbol that
    needs one its class name. `sources` holds the generated classes (root
    first), `origins` names every frame script."""

    def __init__(self):
        self.main_class = ""
        self.symbol_classes = {}
        self.sources = []
        self.origins = {}


def plan_classes(doc, warn):
    plan = Plan()
    package = as3gen.package_identifier(doc.name)
    plan.main_class = f"{package}.MainTimeline"

    root = xfl.Timeline("root")
    root.frame_count = doc.root_frame_count()
    for (scene_name, first), scene in zip(doc.scene_table(), doc.scenes):
        for s in scene.scripts:
            moved = xfl.FrameScript(first + s.frame, s.layer_index, s.layer_name, s.text)
            plan.origins[id(moved)] = f"{scene_name}, layer '{s.layer_name}', frame {s.frame + 1}"
            root.scripts.append(moved)
        for name, classes in scene.instances.items():
            root.instances.setdefault(name, set()).update(classes)
    root.scripts.sort(key=lambda s: (s.frame, s.layer_index))

    def origin_of(script):
        return plan.origins[id(script)]

    def build_class(qualified, base_class, timeline):
        try:
            plan.sources.append(
                as3gen.build_class(qualified, base_class, timeline, origin_of, warn))
        except as3gen.ScriptError as err:
            line = err.script.text.count("\n", 0, err.offset) + 1
            raise TwinError(f"{origin_of(err.script)}, line {line}: {err}") from err

    build_class(plan.main_class, MOVIE_CLIP, root)

    used = set()
    for name in sorted(doc.symbols):
        sym = doc.symbols[name]
        for s in sym.timeline.scripts:
            plan.origins[id(s)] = f"symbol '{name}', layer '{s.layer_name}', frame {s.frame + 1}"
        if sym.kind != "movie clip":
            if sym.timeline.scripts:
                warn(f"symbol '{name}': frame scripts of a {sym.kind} symbol do not run in "
                     "ActionScript 3; ignored")
            if sym.linkage_class:
                warn(f"symbol '{name}': the linkage class of a {sym.kind} symbol is not "
                     "generated")
            continue
        if not sym.timeline.scripts and not sym.linkage_class:
            continue
        if sym.linkage_class:
            class_file = os.path.join(doc.folder, *sym.linkage_class.split(".")) + ".as"
            if os.path.isfile(class_file):
                warn(f"symbol '{name}': class file {class_file} is not compiled; the twin "
                     "generates the class from the timeline, as for a class without a file")
            qualified = sym.linkage_class
        else:
            qualified = f"{package}.{as3gen.class_identifier(name, used)}"
        plan.symbol_classes[name] = qualified
        build_class(qualified, sym.base_class or MOVIE_CLIP, sym.timeline)
    return plan


_ASC_ERROR = re.compile(r"^\[Compiler\] (Error|Warning) #(\d+): (.*)$")
_ASC_WHERE = re.compile(r"^\s+(.+?), Ln (\d+), Col (\d+):")


def compile_classes(plan, src_dir, tools, strict, config):
    """Writes the class files and compiles them with asc.jar; returns the
    ABC bytes. Raises TwinError with asc.jar's messages mapped back to the
    frame scripts."""
    if os.path.isdir(src_dir):
        shutil.rmtree(src_dir)
    files = {}
    for source in plan.sources:
        rel = os.path.join(*source.qualified_name.split(".")) + ".as"
        path = os.path.join(src_dir, rel)
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path, "w", encoding="utf-8", newline="\n") as f:
            f.write(source.text)
        files[os.path.normcase(rel)] = source
    main_rel = os.path.join(*plan.sources[0].qualified_name.split(".")) + ".as"
    cmd = [tools["java"], "-cp", tools["asc"], "macromedia.asc.embedding.Main", "-AS3"]
    if strict:
        cmd.append("-strict")
    cmd += ["-import", tools["playerglobal"]]
    for entry in config:
        cmd += ["-config", entry]
    for source in plan.sources[1:]:
        cmd += ["-in", os.path.join(*source.qualified_name.split(".")) + ".as"]
    cmd.append(main_rel)
    result = _run(cmd, cwd=src_dir, timeout=300)
    output = (result.stdout + result.stderr).splitlines()
    abc_path = os.path.join(src_dir, os.path.splitext(main_rel)[0] + ".abc")

    messages = []
    located = False  # an error points into the code (not a missing file)
    for i, line in enumerate(output):
        m = _ASC_ERROR.match(line)
        if not m:
            continue
        severity, code, text = m.groups()
        where = _ASC_WHERE.match(output[i + 1]) if i + 1 < len(output) else None
        place = "asc.jar"
        if where:
            rel, gen_line, col = where.group(1), int(where.group(2)), int(where.group(3))
            source = files.get(os.path.normcase(rel))
            found = source.line_map.lookup(gen_line) if source else None
            if found:
                place = f"{found[0]}, line {found[1]}, column {col}"
            else:
                place = f"{rel} (generated), line {gen_line}, column {col}"
            located = located or severity == "Error"
        messages.append(f"{severity.lower()}: {place}: {severity} #{code}: {text}")
    if any(msg.startswith("error") for msg in messages) or not os.path.isfile(abc_path):
        detail = "\n".join(messages) or "\n".join(output[-20:])
        hint = ("\n(compiled in strict mode, Animate's default; --no-strict compiles as a "
                "document with strict mode off)") if strict and located else ""
        raise TwinError(f"asc.jar could not compile the frame scripts "
                        f"(generated classes in {src_dir}):\n{detail}{hint}")
    for msg in messages:
        note(msg)
    with open(abc_path, "rb") as f:
        return f.read()


# --- base SWF --------------------------------------------------------------

_SCRIPT = re.compile(r"<Actionscript\b[^>]*?(?:/>|>.*?</Actionscript>)", re.S)
_SYMBOL_ITEM = re.compile(r'<DOM(?:Symbol|Component)Item\b(?:[^>"]|"[^"]*")*>')
_LINKAGE_ATTR = re.compile(r'\s+linkage\w*="[^"]*"')


def _mark_symbol(text, marker):
    """The symbol file text with its linkage replaced by an export marker."""
    m = _SYMBOL_ITEM.search(text)
    if not m:
        raise TwinError("a symbol file has no DOMSymbolItem or DOMComponentItem element")
    tag = _LINKAGE_ATTR.sub("", m.group(0))
    close = "/>" if tag.endswith("/>") else ">"
    tag = (tag[:-len(close)].rstrip() +
           f' linkageExportForAS="true" linkageIdentifier="{marker}"{close}')
    return text[:m.start()] + tag + text[m.end():]


def publish_base(doc, plan, out_dir, cli):
    """Publishes a copy of the document without scripts, with every symbol
    that needs a class exported under a marker name. Returns the parsed
    SWF and the sprite id of each such symbol."""
    copy = os.path.join(out_dir, "base-xfl")
    if os.path.isdir(copy):
        shutil.rmtree(copy)
    shutil.copytree(doc.folder, copy)
    markers = {name: f"{MARKER}{i}" for i, name in enumerate(sorted(plan.symbol_classes), 1)}
    rel_paths = {os.path.relpath(doc.symbols[name].path, doc.folder): name for name in markers}
    xml_files = [os.path.join(copy, "DOMDocument.xml")]
    for folder, _, names in os.walk(os.path.join(copy, "LIBRARY")):
        xml_files += [os.path.join(folder, n) for n in names if n.lower().endswith(".xml")]
    for path in xml_files:
        with open(path, encoding="utf-8") as f:
            text = f.read()
        changed = _SCRIPT.sub("", text)
        symbol = rel_paths.get(os.path.relpath(path, copy))
        if symbol:
            changed = _mark_symbol(changed, markers[symbol])
        if changed != text:
            with open(path, "w", encoding="utf-8", newline="") as f:
                f.write(changed)

    swf_path = os.path.join(out_dir, "base.swf")
    if os.path.exists(swf_path):
        os.remove(swf_path)
    result = _run([cli, "publish", copy, swf_path, "--no-compress"])
    if result.returncode != 0 or not os.path.isfile(swf_path):
        raise TwinError(f"jazari-cli publish failed (exit {result.returncode}):\n"
                        f"{result.stderr.strip()}")
    with open(swf_path, "rb") as f:
        base = swftwin.parse(f.read())
    exported = swftwin.exported_assets(base)
    sprites = {}
    for name, marker in markers.items():
        if marker in exported:
            sprites[name] = exported[marker]
        else:
            note(f"warning: symbol '{name}' is not in the published SWF; its class is unused")
    return base, sprites


def _inside(path, folder):
    """Whether `path` is `folder` or lies inside it."""
    path, folder = (os.path.normcase(os.path.abspath(p)) for p in (path, folder))
    try:
        return os.path.commonpath([path, folder]) == folder
    except ValueError:  # different drives
        return False


def build(args, tools):
    """Builds the twin; returns (document, path of the twin SWF)."""
    out_dir = args.out
    os.makedirs(out_dir, exist_ok=True)
    folder = xfl.resolve_folder(args.document, out_dir)
    if _inside(out_dir, folder):
        raise TwinError(f"--out {out_dir} is inside the document folder, which the twin copies")
    doc = xfl.read_document(folder)
    if doc.actionscript_version < 3:
        note(f"warning: the document says ActionScript {doc.actionscript_version}; its frame "
             "scripts are compiled as ActionScript 3 anyway")
    if doc.document_class:
        raise TwinError(f"the document class '{doc.document_class}' is class code; the twin "
                        "only arranges frame scripts")

    def warn(message):
        note(f"warning: {message}")

    plan = plan_classes(doc, warn)
    abc = compile_classes(plan, os.path.join(out_dir, "src"), tools, args.strict,
                          doc.config_consts)
    base, sprites = publish_base(doc, plan, out_dir, tools["cli"])
    if base.frame_count != doc.root_frame_count():
        note(f"warning: the base SWF has {base.frame_count} root frames, the document "
             f"{doc.root_frame_count()}; scene starts may be off")
    sprite_classes = {sprites[name]: cls for name, cls in plan.symbol_classes.items()
                      if name in sprites}
    twin = swftwin.make_twin(base, abc, plan.main_class, sprite_classes, doc.scene_table(),
                             args.swf_version)
    path = os.path.join(out_dir, "twin.swf")
    with open(path, "wb") as f:
        f.write(swftwin.write(twin))
    return doc, path


# --- runs ------------------------------------------------------------------

class Entry:
    """One line of a run report: kind is click, tick, Trace, AvmWarning,
    Ruffle or Preview; `line` is the line as jazari-cli printed it (log
    lines spanning several lines are joined with line breaks)."""

    def __init__(self, kind, line):
        self.kind = kind
        self.line = line

    @property
    def text(self):
        return self.line.split(": ", 1)[1] if self.kind not in ("click", "tick") else self.line


def run_movie(cli, swf, png_dir, frames, clicks, scale, frames_log):
    cmd = [cli, "render", swf, png_dir, "--frames", str(frames), "--scale", str(scale)]
    for click in clicks:
        cmd += ["--click", click]
    if frames_log:
        cmd.append("--frames-log")
    result = _run(cmd)
    if result.returncode != 0:
        raise TwinError(f"jazari-cli render failed (exit {result.returncode}):\n"
                        f"{result.stderr.strip() or result.stdout.strip()}")
    if "(the AVM halted)" in result.stdout:
        note(f"warning: the AVM halted while running {swf}")
    entries = []
    in_report = False
    # Split at line feeds only (a trace may hold other line separators), and
    # without the empty string after the output's final line feed.
    text = result.stdout[:-1] if result.stdout.endswith("\n") else result.stdout
    for line in text.split("\n"):
        m = _REPORT_LINE.match(line)
        if m:
            in_report = True
            head = m.group(1)
            if head.startswith("click"):
                kind = "click"
            elif head.startswith("tick"):
                kind = "tick"
            else:
                kind = head[4:-2]
            entries.append(Entry(kind, line))
        elif in_report and entries:
            entries[-1].line += "\n" + line
    return entries


def compared_lines(entries, frames_log):
    """The lines a comparison looks at: traces and clicks, and the root
    frame after every tick with --frames-log."""
    keep = {"Trace", "click"} | ({"tick"} if frames_log else set())
    return [e.line for e in entries if e.kind in keep]


def trace_lines(entries):
    """The trace() output of a run, one line per line printed (a trace of a
    string with line breaks gives several)."""
    return [line for e in entries if e.kind == "Trace" for line in e.text.split("\n")]


def read_expected(path):
    """The lines of an expected-trace file: UTF-8 with or without a byte
    order mark, any line breaks, trailing empty lines ignored."""
    try:
        with open(path, encoding="utf-8-sig") as f:
            # Universal newlines already turned \r\n and \r into \n.
            lines = f.read().split("\n")
    except (OSError, UnicodeDecodeError) as err:
        raise TwinError(f"cannot read the expected trace {path}: {err}") from err
    while lines and not lines[-1]:
        lines.pop()
    return lines


def diff_lines(a, b, name_a, name_b, what):
    """Prints whether two line lists agree, with a unified diff when they
    do not; returns OK or DIFFERENT."""
    if a == b:
        print(f"== same {what} ({len(a)})")
        return OK
    print(f"== {what} differ")
    sys.stdout.writelines(
        line + "\n" for line in difflib.unified_diff(a, b, name_a, name_b, lineterm=""))
    return DIFFERENT


def read_clicks(path):
    """The clicks of a clicks file: one F:X,Y per line; blank lines and
    lines starting with # are skipped."""
    try:
        with open(path, encoding="utf-8-sig") as f:
            lines = f.read().splitlines()
    except (OSError, UnicodeDecodeError) as err:
        raise TwinError(f"cannot read the clicks file {path}: {err}") from err
    clicks = []
    for number, line in enumerate(lines, 1):
        line = line.strip()
        if not line or line.startswith("#"):
            continue
        if not _CLICK.match(line):
            raise TwinError(f"{path}, line {number}: expected F:X,Y, for example 3:120,80")
        clicks.append(line)
    return clicks


def print_run(entries, trace_only):
    for e in entries:
        if trace_only:
            if e.kind == "Trace":
                print(e.text)
        else:
            print(e.line)


def translated_swf(args, cli, out_dir):
    """Al-Jazari's own SWF 8 of the document, or None (with a note) when
    this jazari-cli does not translate AS3 yet."""
    path = os.path.join(out_dir, "translated.swf")
    if os.path.exists(path):
        os.remove(path)
    result = _run([cli, "publish", args.document, path])
    if _NO_TRANSLATOR in result.stderr:
        note("compare skipped: this jazari-cli compiles AS3 frame scripts as ActionScript 2 "
             "(no AS3 translation yet)")
        return None
    if result.returncode != 0 or not os.path.isfile(path):
        raise TwinError(f"jazari-cli publish of the document failed (exit {result.returncode}):\n"
                        f"{result.stderr.strip()}")
    # Scripts the translator leaves out explain most differences: show the
    # errors (stderr) and the summary (stdout), keep everything in a file.
    report = result.stderr + result.stdout
    with open(os.path.join(out_dir, "translated-publish.txt"), "w", encoding="utf-8",
              newline="\n") as f:
        f.write(report)
    for line in report.splitlines():
        if line.startswith(("error:", "wrote ")):
            note(f"translated publish: {line}")
    return path


# --- command line ----------------------------------------------------------

_CLICK = re.compile(r"^\d+:-?\d+(\.\d+)?,-?\d+(\.\d+)?$")


def parse_args(argv):
    p = argparse.ArgumentParser(
        prog="twin.py",
        description="Build and run the AS3 twin of an XFL document whose frame scripts are "
                    "ActionScript 3 (see tools/as3-oracle/README.md).")
    p.add_argument("document", help="XFL folder, its .xfl file, or a .fla archive")
    p.add_argument("--click", action="append", default=[], metavar="F:X,Y",
                   help="click at stage pixel (X, Y) once frame F has run (repeatable)")
    p.add_argument("--clicks", metavar="FILE",
                   help="more clicks, one F:X,Y per line (# starts a comment line); they "
                        "come before the --click ones, and clicks after one frame run in "
                        "the order given")
    p.add_argument("--frames", type=int, metavar="N",
                   help="frames to run (default: the root frame count, and at least five "
                        "frames past the last click)")
    mode = p.add_mutually_exclusive_group()
    mode.add_argument("--compare", action="store_true",
                      help="also run Al-Jazari's SWF 8 of the document and diff the two runs "
                           "(skipped while jazari-cli does not translate AS3)")
    mode.add_argument("--against", metavar="FILE.swf",
                      help="diff the twin's run with the run of this SWF (any version)")
    p.add_argument("--expect", metavar="FILE",
                   help="diff the twin's trace with this expected trace (one trace line per "
                        "line, UTF-8)")
    p.add_argument("--frames-log", action="store_true",
                   help="also print, and compare, the root frame after every tick")
    p.add_argument("--trace-only", action="store_true",
                   help="print only the trace() output of each run")
    p.add_argument("--build-only", action="store_true", help="build the twin and stop")
    p.add_argument("--out", metavar="DIR",
                   help="working folder (default: target/as3-twin/<document name>)")
    p.add_argument("--scale", type=float, default=0.25,
                   help="render scale of the PNG written for the last frame (default 0.25)")
    p.add_argument("--swf-version", type=int, default=20,
                   help="SWF version of the twin, 10 or later (default 20)")
    p.add_argument("--no-strict", dest="strict", action="store_false",
                   help="compile without asc.jar's strict mode (Animate's default is strict)")
    p.add_argument("--cli", help="jazari-cli binary (default: $JAZARI_CLI, else the newest "
                                 "under target/ that supports --click)")
    p.add_argument("--asc", help="asc.jar (default: $JAZARI_ASC, else Cargo's Ruffle checkout)")
    p.add_argument("--playerglobal",
                   help="playerglobal_import.abc (default: $JAZARI_PLAYERGLOBAL, else the "
                        "newest under target/*/build/ruffle_core-*/out)")
    p.add_argument("--java", help="java binary (default: java on PATH, else $JAVA_HOME)")
    args = p.parse_args(argv)
    for click in args.click:
        if not _CLICK.match(click):
            p.error(f"bad --click {click!r}: expected F:X,Y, for example 3:120,80")
    if args.clicks:
        try:
            args.click = read_clicks(args.clicks) + args.click
        except TwinError as err:
            p.error(str(err))
    if args.swf_version < 10 or args.swf_version > 255:
        p.error("--swf-version must be 10 to 255")
    if args.frames is not None and args.frames < 1:
        p.error("--frames must be at least 1")
    args.last_click = max((int(c.split(":")[0]) for c in args.click), default=0)
    if args.frames is not None and args.last_click > args.frames:
        p.error(f"--frames {args.frames} ends before the click after frame {args.last_click}")
    if args.out is None:
        path = os.path.abspath(args.document)
        name = os.path.splitext(os.path.basename(path))[0]
        if name.lower() == "xfl":
            # A fixture's tests/fixtures/<kind>/<name>/xfl: use <name>.
            name = os.path.basename(os.path.dirname(path))
        name = re.sub(r"[^A-Za-z0-9_.-]", "_", name) or "document"
        args.out = os.path.join(REPO, "target", "as3-twin", name)
    args.out = os.path.abspath(args.out)
    return args


def main(argv=None):
    # Traces may hold any text (Arabic lessons): never fail on the console's
    # code page.
    for stream in (sys.stdout, sys.stderr):
        if hasattr(stream, "reconfigure"):
            stream.reconfigure(encoding="utf-8", errors="replace")
    args = parse_args(sys.argv[1:] if argv is None else argv)
    try:
        expected = read_expected(args.expect) if args.expect else None
        if args.against and not os.path.isfile(args.against):
            raise TwinError(f"--against: {args.against} does not exist")
        tools = {
            "cli": find_cli(args.cli),
            "java": find_java(args.java),
            "asc": find_asc(args.asc),
            "playerglobal": find_playerglobal(args.playerglobal),
        }
        # asc.jar runs in the class folder: relative paths would break there.
        tools = {k: os.path.abspath(v) if os.path.isfile(v) else v for k, v in tools.items()}
        doc, twin_path = build(args, tools)
        note(f"twin: {twin_path}")
        if args.build_only:
            return OK
        frames = args.frames or max(doc.root_frame_count(), args.last_click + 5)
        twin_run = run_movie(tools["cli"], twin_path, os.path.join(args.out, "png-twin"), frames,
                             args.click, args.scale, args.frames_log)
        with open(os.path.join(args.out, "twin-run.txt"), "w", encoding="utf-8",
                  newline="\n") as f:
            f.write("".join(e.line + "\n" for e in twin_run))

        other = None
        if args.against:
            other = os.path.abspath(args.against)
        elif args.compare:
            other = translated_swf(args, tools["cli"], args.out)

        status = OK
        if other is None:
            print_run(twin_run, args.trace_only)
        else:
            other_run = run_movie(tools["cli"], other, os.path.join(args.out, "png-other"),
                                  frames, args.click, args.scale, args.frames_log)
            with open(os.path.join(args.out, "other-run.txt"), "w", encoding="utf-8",
                      newline="\n") as f:
                f.write("".join(e.line + "\n" for e in other_run))
            print(f"== twin (AS3 in Ruffle's AVM2): {twin_path}")
            print_run(twin_run, args.trace_only)
            print(f"== other: {other}")
            print_run(other_run, args.trace_only)
            what = "trace, click" + (" and tick" if args.frames_log else "") + " lines"
            status = diff_lines(compared_lines(twin_run, args.frames_log),
                                compared_lines(other_run, args.frames_log), "twin", "other",
                                what)
        if expected is not None:
            status = max(status, diff_lines(expected, trace_lines(twin_run), args.expect,
                                            "twin", "expected and twin trace lines"))
        return status
    except (TwinError, xfl.XflError, swftwin.SwfError) as err:
        note(f"error: {err}")
        return FAILED


if __name__ == "__main__":
    sys.exit(main())
