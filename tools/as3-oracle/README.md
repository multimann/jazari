# AS3 twin: a behavioural oracle for the AS3 translation

Al-Jazari translates snippet-style ActionScript 3 frame scripts to
ActionScript 2 and publishes SWF 8 (`docs/research/as3-to-as2.md`). These
tools answer "what does the AS3 original do?" for a document fixture, so a
translated SWF can be checked against it (section 6.7 of that note, phase 2).

The **twin** of an XFL document is Al-Jazari's own SWF 8 of the document with
its scripts replaced by the original AS3: the frame scripts are compiled with
Ruffle's `asc.jar` into timeline classes arranged the way Animate compiles
them, and the SWF is turned into an AVM2 movie. `jazari-cli render` then runs
it in Ruffle's AVM2 with scripted clicks and prints the trace. Because the
display list is Al-Jazari's, both sides of a comparison show the same
instances at the same places, and only the scripting differs.

Python 3.11, standard library only. Java runs `asc.jar`; it is a development
tool here, never a product dependency. Everything runs on the CPU
(`JAZARI_FORCE_CPU=1` is set for every `jazari-cli` run).

## Requirements

| what | where it is found |
|---|---|
| Python 3.11 | `python` on PATH |
| Java 21 | `java` on PATH (`source tools/env.sh` adds the JDK), else `$JAVA_HOME`, or `--java` |
| `jazari-cli` with `render --click` | `$JAZARI_CLI`, else the newest `target/{,*/}{debug,release}/jazari-cli(.exe)` whose usage mentions `--click`, or `--cli` |
| `asc.jar` | `$JAZARI_ASC`, else Cargo's Ruffle checkout (`$CARGO_HOME/git/checkouts/ruffle-*/*/tools/asc/asc.jar`, the revision in `Cargo.lock` first), or `--asc` |
| `playerglobal_import.abc` | `$JAZARI_PLAYERGLOBAL`, else the newest `target/{*,*/*}/build/ruffle_core-*/out/playerglobal_import.abc` (a by-product of building `jazari-cli`), or `--playerglobal` |

## Usage

```
source tools/env.sh
python tools/as3-oracle/twin.py <document> [--click F:X,Y]... [--clicks FILE]
       [--frames N] [--frames-log] [--trace-only]
       [--compare | --against FILE.swf] [--expect FILE]
       [--out DIR] [--build-only] [--no-strict] [--swf-version 20]
```

`<document>` is an XFL folder, its `.xfl` file, or a `.fla` (extracted with
Python's `zipfile`; pass the XFL folder of a damaged `.fla`).

| option | meaning |
|---|---|
| `--click F:X,Y` | click at stage pixel (X, Y) after frame F has run; repeatable. As in `jazari-cli render`: mouse move, press and release with no frame between them, then frame F+1 runs |
| `--clicks FILE` | clicks from a file, one `F:X,Y` per line, `#` comment lines; they come before the `--click` ones. Clicks after the same frame run in the order given |
| `--frames N` | frames to run; default the root frame count, and at least five frames past the last click |
| `--frames-log` | print the root frame after every tick, each followed by the log lines it produced; the tick lines are then compared too |
| `--trace-only` | print only the `trace()` output |
| `--compare` | also publish the document with `jazari-cli publish` (Al-Jazari's AS3 translation), run that SWF with the same clicks and frames, and diff the two runs. Skipped, with a note, with a `jazari-cli` that compiles AS3 scripts as AS2 (recognised by the publisher's "compiles ActionScript 2 only" summary; any `jazari-cli` since the translator landed lowers AS3 documents). The translated publish's errors are shown, and its whole report is kept in `translated-publish.txt` |
| `--against FILE.swf` | diff the twin's run with the run of any SWF, for example Animate's own SWF of the document |
| `--expect FILE` | diff the twin's trace with a hand-written expected trace: one trace line per line, UTF-8 with or without BOM, any line breaks, trailing empty lines ignored |
| `--out DIR` | working folder; default `target/as3-twin/<name>` (`<name>` is the document's name, or the fixture folder's name when the document folder is called `xfl`) |
| `--build-only` | build `twin.swf` and stop |
| `--no-strict` | compile without strict mode (Animate compiles in strict mode by default) |
| `--swf-version` | the twin's SWF version, 10 to 255 (default 20, as Animate CC writes) |

Examples:

```
# The twin's trace for a fixture, clicks from its input.txt.
python tools/as3-oracle/twin.py tests/fixtures/as3/listeners/xfl \
       --clicks tests/fixtures/as3/listeners/input.txt --trace-only

# Check a hand-written expected trace against AS3 as Ruffle's AVM2 runs it.
python tools/as3-oracle/twin.py tests/fixtures/as3/listeners/xfl \
       --clicks tests/fixtures/as3/listeners/input.txt \
       --expect tests/fixtures/as3/listeners/expected-trace.txt

# Twin against Al-Jazari's translation, root frame per tick included.
python tools/as3-oracle/twin.py tests/fixtures/as3/scenes/xfl --click 2:200,150 \
       --frames 12 --frames-log --compare
```

### Output

The run is printed as `jazari-cli render` reports it: `click after tick N at
(x, y): root frame A -> B` per click, `tick N: root frame F` per frame with
`--frames-log`, and `log <kind>: <text>` per log line (`Trace` for `trace()`,
`Ruffle` for AVM errors such as an uncaught `ReferenceError`, `AvmWarning`).
A comparison prints both runs under `== twin` and `== other`, then `== same
... (n)` or a unified diff. Comparisons look at the `Trace` and click lines
(and tick lines with `--frames-log`); other log lines are printed but not
compared. Notes, warnings and the path of `twin.swf` go to stderr.

Exit codes: 0 ran (and every comparison agreed), 1 a comparison differed,
2 bad arguments, 3 the twin could not be built or run (asc.jar errors are
mapped back to the frame script, line and column).

The working folder keeps `twin.swf`, `base.swf` (the script-free SWF 8),
`base-xfl/`, the generated classes in `src/`, `twin-run.txt` and, after a
comparison, `other-run.txt`.

### Fixture layout

`selftest.py` writes its documents the way `tests/fixtures/as3/<name>/` is
laid out (section 6.5): `xfl/`, `input.txt` (clicks in the `--clicks` format)
and `expected-trace.txt` (the `--expect` format). So a document fixture is
checked with `--clicks <fixture>/input.txt --expect
<fixture>/expected-trace.txt --compare` (the frame counts are in the table
of `crates/jazari-cli/tests/as3_golden.rs`).

```
python tools/as3-oracle/selftest.py [--out DIR] [twin.py options]
```

It builds two documents of its own and checks every trace, click and tick
line of their runs, then checks that `--expect` reports a missing line:

- `listeners`: `stop()` on frame 1 and a button that persists over three
  frames; frame 1 adds a click listener that counts in a typed frame variable
  and calls `nextFrame()`, frame 2 adds a second listener by the string
  `"click"`. The second click runs both listeners in the order they were
  added. A second layer's frame 1 script runs after the top layer's.
- `scenes`: a button on the first scene calls
  `MovieClip(this.root).gotoAndPlay(1, "Quiz")`; the second scene stops on a
  labelled frame, where a button steps a scripted movie clip, whose frame 2
  script sends the root back with `gotoAndStop(1, "Intro")`.

## How the twin is built

1. `xfl.py` reads the scenes, the library symbols, their frame scripts (top
   layer first; guide layers and, unless published, hidden layers skipped)
   and named instances, following Al-Jazari's reader: a timeline is as long
   as its longest layer, scenes are concatenated, a blank scene name reads
   "Scene N".
2. `as3gen.py` writes the classes. The root is `<document>_fla.MainTimeline`,
   a dynamic class extending `MovieClip`. Each movie clip symbol with frame
   scripts gets its own class, and a symbol with an AS3 linkage class gets
   that class (empty without scripts). Named instances become public
   variables typed `SimpleButton`, `MovieClip`, `TextField` or the linkage
   class. Each scripted frame becomes a method `frame<N>`, registered with
   `addFrameScript` in the constructor (N counts across scenes on the root);
   the scripts of several layers on one frame share one method, top layer
   first; functions declared in frame scripts become methods; frame-level
   `var` and `const` become public variables, and their initialisers stay in
   the frame method as assignments. Every line of a script keeps its number,
   so asc.jar's positions map back.
3. `twin.py` compiles the classes with asc.jar (`-AS3 -strict -import
   playerglobal_import.abc`, plus the document's `AS3ConfigConst` values as
   `-config`) into one ABC block.
4. It publishes a copy of the document with every `<Actionscript>` removed
   and each symbol that needs a class exported under a marker name, with
   `jazari-cli publish --no-compress`. The markers give the symbols'
   character ids.
5. `swftwin.py` turns that SWF 8 into the twin: version 20 and the
   ActionScript 3 flag in FileAttributes; DoAction, DoInitAction and
   ExportAssets dropped; DefineSceneAndFrameLabelData after
   SetBackgroundColor with the scene table and the root's labels; as in
   Animate's SWFs, a DoABC2 and a SymbolClass (the frame's sprites, then the
   root as id 0) end frame 1, and a sprite first defined in a later frame is
   linked by a SymbolClass at the end of that frame (with the marker exports
   of step 4, Al-Jazari defines those sprites in frame 1). The End tag, frame
   count and frame rate come from Al-Jazari's SWF, so nothing that asc.jar's
   own `-swf` output lacks needs patching.
6. `jazari-cli render` runs it.

`abcinfo.py FILE.swf` prints the layout of a SWF's timeline classes (header,
scenes and labels, SymbolClass links, per class its variables, methods and
frame scripts), for comparing a twin with an Animate-published SWF.

## What has been checked

- The self-test passes, and fails when the twin is broken on purpose (no
  SymbolClass for symbol timelines: the `scenes` case fails; layer scripts
  in the wrong order: the `listeners` case fails).
- On a private Animate CC lesson (4 scenes, 185 root frames, 7 timeline
  classes) the twin and Animate's own SWF have the same class layout by
  `abcinfo.py` (super classes, variables, methods, frame methods), apart from
  names, class order, character ids and the frames of the SymbolClass tags;
  the same placements as Al-Jazari's SWF 8 (root
  placement tags identical with character ids removed); and, run in Ruffle
  with the same clicks, the same root frame after every tick and after every
  click, for runs of 90 to 214 frames with up to 13 clicks.

## Limits

- **Ruffle's AVM2 is an emulator.** The twin shows AS3 as Ruffle runs it:
  secondary evidence, not Flash Player. Known differences: an unknown scene
  name does not throw (Flash Player throws an ArgumentError); the frame
  number counts from the start of the movie instead (checked:
  `gotoAndStop(2, "NoSuchScene")` in a listener on the second scene went to
  root frame 2). `for..in` order is hash-based. Frame labels live in one
  map per clip in which the first frame of a label wins, and gotos look
  labels up there even when a scene is given: a label used in two scenes
  always leads to the first scene's copy (and `gotoAndStop("label",
  "LaterScene")` throws #2109), where AS3 scopes labels by scene
  (`core/src/display_object/movie_clip.rs`, `frame_label_to_number`; seen in
  `tests/fixtures/as3/scenes`).
- **Timers do not fire offscreen.** Headless runs step frames with
  `Player::run_frame` and never advance the clock: `Timer` and `setTimeout`
  callbacks never run (checked with a 10 ms Timer over eight frames). Drive
  timed behaviour with clicks or `dispatchEvent` instead.
- **Gotos inside an AS3 frame script are deferred** to the end of the
  script, and only the last one counts: `currentFrame` does not change until
  then, and the frame scripts of the frames skipped by earlier gotos never
  run (checked: `gotoAndStop(4); gotoAndStop(5);` in a frame script runs only
  frame 5's script, after the rest of the script). AS2 moves at once, so
  navigation tests should navigate from listeners; a goto in a listener runs
  the target frame's script inside the call in AS3.
- **Clicks** are a mouse move, press and release after the given frame with
  no frame between them, at stage pixels. Content that reacts to a frame
  passing between press and release can behave differently. There is no
  keyboard input.
- **Links leave no line in the run**: `navigateToURL` (and AS2 `getURL`)
  print nothing (checked). Trace around them, or read the target in the
  disassembly (`jazari-cli dump --swf`).
- **Assumed parts of the arrangement**, not visible in an Animate SWF: how
  frame-level `var` declarations and their initialisers are compiled (a `var`
  without initialiser does not reset its variable when the frame runs again),
  `const` compiled as a variable, the `flash.*` packages imported
  automatically (`adobe.utils` is left out: Ruffle's playerglobal lacks it).
  Generated symbol class names end in a counter, Animate's in a library item
  number; class order differs. Neither changes behaviour.
- **Not arranged**: the document class (the twin refuses the document), class
  files of linkage classes (the class is generated from the timeline, with a
  warning), AS3 components (their linkage classes are generated as empty
  movie clip classes, as Animate's SWF of the lesson above has them),
  `include`, `package` or `class` code in frame scripts. Scripts in button and
  graphic symbols are ignored, as AS3 ignores them, with a warning.
- **The display list is Al-Jazari's.** What Al-Jazari places or renders
  differently from Animate is the same on both sides of `--compare`, but may
  differ from Animate's SWF in `--against` runs. Instances are typed as
  Al-Jazari reads them (an instance without `symbolType` is a movie clip).
- **Marker exports**: the symbols that need classes are exported in the base
  SWF, so Al-Jazari builds them in frame 1 (with different character ids)
  even when no instance places them, as Animate exports linkage symbols. The
  placements are the same as without the markers.
- `--compare` runs since `jazari-cli publish` lowers AS3 documents; the
  document fixtures in `tests/fixtures/as3` were checked with it (see their
  `NOTES.md` and `tests/fixtures/MANIFEST.md`). The base copy is then lowered
  too, which clears AS3 linkage class names but keeps the marker exports
  (identifiers), so the symbol classes stay linked.

## Files

| file | what it does |
|---|---|
| `twin.py` | The command line: finds the tools, builds the twin, runs and compares |
| `xfl.py` | Reads what the twin needs from an XFL document |
| `as3gen.py` | Takes AS3 frame scripts apart and writes the timeline classes, with line maps |
| `swftwin.py` | Reads and writes SWF tags; turns the base SWF 8 into the twin |
| `abcinfo.py` | ABC reader; `python abcinfo.py FILE.swf` prints the class layout |
| `selftest.py` | The two self-test documents and their expected runs |
