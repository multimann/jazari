"""Self-test of the AS3 twin on two small documents of our own.

usage: python tools/as3-oracle/selftest.py [--out DIR] [twin.py options...]

Writes each document in the layout of a document fixture under
target/as3-twin/selftest/<name>/ (or --out): `xfl/`, `input.txt` (the
clicks) and `expected-trace.txt`. Runs twin.py on it with --clicks,
--expect and --frames-log, and checks the trace, click and tick lines
against the expectations below. A last run with one expected line removed
must report the difference. Exit code 0 when everything passes.

- `listeners`: a button that persists over three frames; frame 1 stops
  and adds a click listener that counts in a typed frame variable and goes
  to the next frame; frame 2 adds a second listener by the string "click".
  A lower layer also has a script on frame 1, which runs after the top
  layer's.
- `scenes`: a button on scene Intro goes to scene Quiz; Quiz stops on a
  labelled frame; a button there makes a scripted movie clip step to its
  frame 2, whose script sends the root back to Intro.

The expected lines are AS3 behaviour as Ruffle's AVM2 runs it; the comments
give the AS3 rule behind each one.
"""

import html
import os
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.normpath(os.path.join(HERE, "..", ".."))

PUBLISH_SETTINGS = """<?xml version="1.0" encoding="UTF-8"?>
<flash_profiles>
  <flash_profile version="1.0" name="Default" current="true">
    <PublishFlashProperties enabled="true">
      <ActionScriptVersion>3</ActionScriptVersion>
      <AS3Strict>2</AS3Strict>
      <AS3ConfigConst>CONFIG::FLASH_AUTHORING="true";</AS3ConfigConst>
    </PublishFlashProperties>
  </flash_profile>
</flash_profiles>
"""


def esc(text):
    return html.escape(text, quote=True)


def rect(width, height, color):
    w, h = width * 20, height * 20
    return ('<DOMShape><fills><FillStyle index="1"><SolidColor color="%s"/></FillStyle></fills>'
            '<edges><Edge fillStyle1="1" edges="!0 0|%d 0!%d 0|%d %d!%d %d|0 %d!0 %d|0 0"/>'
            '</edges></DOMShape>' % (color, w, w, w, h, w, h, h, h))


def instance(item, kind, name, x, y):
    kind_attr = f' symbolType="{kind}"' if kind != "movie clip" else ""
    return (f'<DOMSymbolInstance libraryItemName="{esc(item)}"{kind_attr} name="{esc(name)}">'
            f'<matrix><Matrix tx="{x}" ty="{y}"/></matrix>'
            '<transformationPoint><Point/></transformationPoint></DOMSymbolInstance>')


def frame(index, duration, script=None, label=None, elements=""):
    label_attr = f' name="{esc(label)}" labelType="name"' if label else ""
    code = f"<Actionscript><script><![CDATA[{script}]]></script></Actionscript>" if script else ""
    return (f'<DOMFrame index="{index}" duration="{duration}" keyMode="9728"{label_attr}>'
            f'{code}<elements>{elements}</elements></DOMFrame>')


def layer(name, frames):
    return f'<DOMLayer name="{esc(name)}"><frames>{"".join(frames)}</frames></DOMLayer>'


def timeline(name, layers):
    return f'<DOMTimeline name="{esc(name)}"><layers>{"".join(layers)}</layers></DOMTimeline>'


def button_symbol(name):
    states = "".join(frame(i, 1, elements=rect(100, 60, c))
                     for i, c in enumerate(["#33CC33", "#FFCC00", "#CC3333", "#000000"]))
    return ('<DOMSymbolItem xmlns="http://ns.adobe.com/xfl/2008/" '
            f'name="{esc(name)}" symbolType="button"><timeline>'
            f'{timeline(name, [layer("states", [states])])}</timeline></DOMSymbolItem>')


def clip_symbol(name, layers):
    return ('<DOMSymbolItem xmlns="http://ns.adobe.com/xfl/2008/" '
            f'name="{esc(name)}"><timeline>{timeline(name, layers)}</timeline></DOMSymbolItem>')


def write_document(folder, scenes, symbols):
    """Writes an XFL folder: `scenes` are DOMTimeline texts, `symbols`
    maps library names to DOMSymbolItem texts."""
    os.makedirs(os.path.join(folder, "LIBRARY"), exist_ok=True)
    includes = "".join(f'<Include href="{esc(name)}.xml"/>' for name in symbols)
    doc = ('<?xml version="1.0" encoding="UTF-8"?>\n'
           '<DOMDocument xmlns="http://ns.adobe.com/xfl/2008/" width="400" height="300" '
           'frameRate="12" backgroundColor="#FFFFFF" xflVersion="2.0">'
           f'<symbols>{includes}</symbols><timelines>{"".join(scenes)}</timelines>'
           '</DOMDocument>\n')
    files = {"DOMDocument.xml": doc, "PublishSettings.xml": PUBLISH_SETTINGS}
    for name, text in symbols.items():
        files[os.path.join("LIBRARY", name + ".xml")] = text
    for rel, text in files.items():
        with open(os.path.join(folder, rel), "w", encoding="utf-8", newline="\n") as f:
            f.write(text)


# --- listeners ---------------------------------------------------------------

LISTENERS_1 = """import flash.events.MouseEvent;
stop();
var clicks:int;
trace("frame " + currentFrame);
nextBtn.addEventListener(MouseEvent.CLICK, first);
function first(e:MouseEvent):void {
\tclicks++;
\ttrace("first " + currentFrame + ", clicks " + clicks);
\tnextFrame();
}
"""
LISTENERS_1_LOWER = 'trace("lower layer " + currentFrame)\n'
LISTENERS_2 = """trace("frame " + currentFrame);
nextBtn.addEventListener("click", second);
function second(e:*):void {
\ttrace("second " + currentFrame);
}
"""
LISTENERS_3 = 'trace("frame " + currentFrame);\n'


def listeners(folder):
    scene = timeline("Scene 1", [
        layer("actions", [frame(0, 1, LISTENERS_1), frame(1, 1, LISTENERS_2),
                          frame(2, 1, LISTENERS_3)]),
        layer("more", [frame(0, 3, LISTENERS_1_LOWER)]),
        layer("button", [frame(0, 3, elements=instance("Next Button", "button", "nextBtn",
                                                        150, 120))]),
    ])
    write_document(folder, [scene], {"Next Button": button_symbol("Next Button")})


LISTENERS_CLICKS = ["2:200,150", "4:200,150"]
LISTENERS_EXPECTED = [
    # Each tick or click line comes before the log lines it produced.
    # Frame 1: the top layer's script, then the lower layer's.
    "tick 1: root frame 1",
    "log Trace: frame 1",
    "log Trace: lower layer 1",
    "tick 2: root frame 1",
    # The typed frame variable starts at 0. A goto in a listener runs the
    # target frame's script inside the call.
    "click after tick 2 at (200, 150): root frame 1 -> 2",
    "log Trace: first 1, clicks 1",
    "log Trace: frame 2",
    "tick 3: root frame 2",
    "tick 4: root frame 2",
    # Both listeners run, in the order they were added; the second sees the
    # frame the first one went to.
    "click after tick 4 at (200, 150): root frame 2 -> 3",
    "log Trace: first 2, clicks 2",
    "log Trace: frame 3",
    "log Trace: second 3",
    "tick 5: root frame 3",
    "tick 6: root frame 3",
]


# --- scenes ------------------------------------------------------------------

INTRO_1 = """stop();
trace("intro " + currentFrame + " of " + currentScene.name);
goBtn.addEventListener(MouseEvent.CLICK, toQuiz);
function toQuiz(e:MouseEvent):void {
\ttrace("to quiz");
\tMovieClip(this.root).gotoAndPlay(1, "Quiz");
}
"""
QUIZ_1 = 'trace("quiz " + currentFrame + " of " + currentScene.name);\n'
QUIZ_3 = """stop();
trace("stopped at " + currentLabel + ", frame " + currentFrame);
backBtn.addEventListener(MouseEvent.CLICK, back);
function back(e:MouseEvent):void {
\ttrace("back");
\thelper.nextFrame();
}
"""
HELPER_1 = 'stop();\ntrace("helper ready");\n'
HELPER_2 = """trace("helper " + currentFrame);
MovieClip(root).gotoAndStop(1, "Intro");
"""


def scenes(folder):
    intro = timeline("Intro", [
        layer("actions", [frame(0, 3, INTRO_1)]),
        layer("button", [frame(0, 3, elements=instance("Go Button", "button", "goBtn", 150, 120))]),
    ])
    quiz = timeline("Quiz", [
        layer("actions", [frame(0, 2, QUIZ_1), frame(2, 2, QUIZ_3, label="check")]),
        layer("objects", [frame(0, 2, elements=instance("Helper", "movie clip", "helper", 20, 20)),
                          frame(2, 2, elements=instance("Helper", "movie clip", "helper", 20, 20)
                                + instance("Go Button", "button", "backBtn", 150, 120))]),
    ])
    helper = clip_symbol("Helper", [
        layer("actions", [frame(0, 1, HELPER_1), frame(1, 1, HELPER_2)]),
        layer("art", [frame(0, 2, elements=rect(40, 40, "#3366CC"))]),
    ])
    write_document(folder, [intro, quiz], {"Go Button": button_symbol("Go Button"),
                                           "Helper": helper})


SCENES_CLICKS = ["2:200,150", "9:200,150"]
SCENES_EXPECTED = [
    "tick 1: root frame 1",
    "log Trace: intro 1 of Intro",
    "tick 2: root frame 1",
    # gotoAndPlay(1, "Quiz") from a listener: Quiz's frame 1 script and the
    # new clip's frame 1 script run inside the call.
    "click after tick 2 at (200, 150): root frame 1 -> 4",
    "log Trace: to quiz",
    "log Trace: quiz 1 of Quiz",
    "log Trace: helper ready",
    "tick 3: root frame 5",
    # currentFrame and currentLabel count within the scene.
    "tick 4: root frame 6",
    "log Trace: stopped at check, frame 3",
    "tick 5: root frame 6",
    "tick 6: root frame 6",
    "tick 7: root frame 6",
    "tick 8: root frame 6",
    "tick 9: root frame 6",
    # The clip's frame 2 script (its own class) sends the root to Intro.
    "click after tick 9 at (200, 150): root frame 6 -> 1",
    "log Trace: back",
    "log Trace: helper 2",
    "log Trace: intro 1 of Intro",
    "tick 10: root frame 1",
    "tick 11: root frame 1",
]

CASES = [
    ("listeners", listeners, LISTENERS_CLICKS, 6, LISTENERS_EXPECTED),
    ("scenes", scenes, SCENES_CLICKS, 11, SCENES_EXPECTED),
]


def write_lines(path, lines):
    with open(path, "w", encoding="utf-8", newline="\n") as f:
        f.write("".join(line + "\n" for line in lines))


def run_twin(case_dir, frames, expect, argv):
    cmd = [sys.executable, "-B", os.path.join(HERE, "twin.py"), os.path.join(case_dir, "xfl"),
           "--frames", str(frames), "--frames-log",
           "--clicks", os.path.join(case_dir, "input.txt"), "--expect", expect,
           "--out", os.path.join(case_dir, "twin")] + argv
    return subprocess.run(cmd, capture_output=True, text=True, encoding="utf-8",
                          errors="replace")


def main(argv):
    out = os.path.join(REPO, "target", "as3-twin", "selftest")
    if "--out" in argv:
        i = argv.index("--out")
        out = os.path.abspath(argv[i + 1])
        argv = argv[:i] + argv[i + 2:]
    failures = 0
    for name, make, clicks, frames, expected in CASES:
        case_dir = os.path.join(out, name)
        make(os.path.join(case_dir, "xfl"))
        write_lines(os.path.join(case_dir, "input.txt"), ["# frame:x,y in stage pixels"] + clicks)
        traces = [line[len("log Trace: "):] for line in expected
                  if line.startswith("log Trace: ")]
        expect = os.path.join(case_dir, "expected-trace.txt")
        write_lines(expect, traces)
        result = run_twin(case_dir, frames, expect, argv)
        got = [line for line in result.stdout.splitlines()
               if line.startswith(("log Trace: ", "click after", "tick "))]
        if result.returncode == 0 and got == expected:
            print(f"{name}: ok ({len(got)} lines)")
            continue
        failures += 1
        print(f"{name}: FAILED (exit {result.returncode})")
        print(result.stderr.rstrip())
        for line in got:
            print(f"  got      {line}")
        for line in expected:
            print(f"  expected {line}")

    # --expect must notice a missing line: drop the last trace of the first
    # case and expect exit code 1 with a diff naming it.
    name, _, _, frames, expected = CASES[0]
    case_dir = os.path.join(out, name)
    traces = [line[len("log Trace: "):] for line in expected if line.startswith("log Trace: ")]
    short = os.path.join(case_dir, "expected-trace-short.txt")
    write_lines(short, traces[:-1])
    result = run_twin(case_dir, frames, short, argv)
    if result.returncode == 1 and f"+{traces[-1]}" in result.stdout.splitlines():
        print(f"{name}, one expected line missing: difference reported")
    else:
        failures += 1
        print(f"{name}, one expected line missing: FAILED (exit {result.returncode})")
        print(result.stdout.rstrip())
        print(result.stderr.rstrip())
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
