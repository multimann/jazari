# `jazari.as3.Runtime`: behaviour fixtures and Flash 8 oracle results

Work-plan step 2 of `docs/research/as3-to-as2.md` (sections 2.4, 3.3 and
6.4, open question 10). Run on 2026-10-31. Every fixture here is our own
code; nothing comes from any private document.

## What was run

`build.py` builds each fixture two ways from the same AS2 scripts and the
same class file (`crates/jazari-as3/runtime/Runtime.as`, copied next to each
document):

- a hand-written XFL, published by `jazari-cli` (Rascal) and run headless in
  Ruffle, once without input and once with injected clicks;
- a FLA built by JSFL in Flash 8 (`builder.jsfl`) and run with Test Movie,
  so Flash 8's own compiler and its player; the Output panel is captured
  after 4 to 5 seconds;
- our SWF played in Flash 8's Test Movie player, loaded into `_level0` by a
  host movie whose only script is `loadMovieNum("ours.swf", 0)`.

Flash 8's own SWF was also played in Ruffle. Versions: Flash 8 IDE, Test
Movie player `WIN 8,0,22,0` (`getVersion()` in the host); Ruffle rev
07d3e430; `jazari-cli` built from commit 56fc60a. The Ruffle runs used a
build of the `as3-translator` worktree because it adds `render --click`;
for all three fixtures it publishes byte-identical SWFs to the 56fc60a build
(checked with `cmp`).

```
python -I build.py all all <out> --cli <jazari-cli.exe> --oracle <tools/oracle of the checkout that owns target\flash8.lock>
python -I build.py compare all <out>      # diffs every trace pair
python -I build.py save all <out>         # rewrites the expected-*.txt files
```

## Fixtures

| fixture | timelines | covers |
|---|---|---|
| `rt-listen` | one scene, 2 frames; buttons `btn`, `btn2`; clips `mc` (with a frame-1 script), `box` … `box4` | listener order, mouseUp before click, deduplication by owner and key, a new function under the same key, identity for function expressions and aliases, `fn.call` binding, removal and addition during a dispatch, a mouseUp listener adding a click listener, slot installation and deletion for all four slot pairs, `for..in` hiding, the hand cursor rule, `dispatch`, missing targets and functions, a frame script that runs again (root frame 2 goes back to frame 1) |
| `rt-import` | one scene, 1 frame; `btn`, clip `clip` | `import jazari.as3.Runtime;` sharing line 1 with the script's first statement, short `Runtime.…` calls |
| `rt-scope` | scenes A (3 frames, clip `mc`) and B (4 frames, labels `btwo` and `bfour` on B's frames 2 and 4) | `this` in plain calls, aliases, methods and `call`; which timeline a bare goto moves; the scene bias of computed gotos; `rootFrame` |

`expected-trace.txt` is Flash 8's Test Movie output of the fixture (its own
build), normalised to LF without a BOM. `expected-click-trace.txt` is
Ruffle's run with injected clicks; Flash 8 has no counterpart (Test Movie
gets no input).

## Results

Every pair is identical, line for line:

| fixture | lines | Ruffle, our SWF | Flash Player 8, Flash 8's SWF | Flash Player 8, our SWF | Ruffle, Flash 8's SWF |
|---|---|---|---|---|---|
| `rt-listen` | 74 | reference | identical | identical | identical |
| `rt-import` | 6 | reference | identical | identical | identical |
| `rt-scope` | 23 | reference | identical | identical | identical |

Flash 8 reported no compiler error or warning for any fixture (empty Output
panel after `exportSWF`). With injected clicks, Ruffle adds 12 lines to
`rt-listen` (4 clicks) and 2 to `rt-import` (2 clicks), all as expected.

### Runtime behaviour verified

All in both players, except the injected clicks (Ruffle only):

- One release runs mouseUp listeners, then click listeners, in registration
  order; a second registration of a named listener is ignored; a listener of
  the same name from another timeline is a separate entry (T1).
- The same owner and key with a new function keeps the place and runs the
  new function (T2). After the frame script ran again (new function
  objects, the same button instance), one release still runs each listener
  once, in the original order (pass 2).
- An alias of a registered function with key `null` is found by identity
  (the count stays 3); the same function expression twice is one listener;
  a closure created twice in a loop is two (T3).
- `this` is the owner in named and function-expression listeners;
  `target` and `currentTarget` are the listening object.
- A listener removed during a dispatch still runs; one added during it runs
  from the next dispatch (T4). A click listener added by a mouseUp listener
  runs in the same release, since click is a later dispatch (T5).
- `onRelease` stays while either click or mouseUp has a listener and is
  deleted with the last one; removing a listener twice is harmless;
  rollOver runs before mouseOver from both `onRollOver` and `onDragOver`
  (the order changed on 2026-11-10: AS3's order, see the last section),
  mouseOut before rollOut from both `onRollOut` and `onDragOut`; the pair
  of slots goes when neither type has a listener; `for..in` sees none of
  the runtime's properties (T6, T7).
- Hand cursor of clips: false with a listener and no buttonMode, true with
  buttonMode, false after the script's own `useHandCursor = false`, false
  with buttonMode false, true again with buttonMode true; true when
  buttonMode came before the first listener; a button keeps its own true
  (T7). Only the property was checked; the cursor itself was not observed.
- `dispatch(obj, type)` runs one type only; unknown types, missing targets
  and functions that do not exist are ignored (T8, T9).
- Injected clicks (Ruffle): a real press runs the mouseDown listeners
  (`onPress`), a real release the mouseUp and click listeners
  (`onRelease`) of a button and of clips, and moving away from a button runs
  mouseOut then rollOut (`onRollOut`).

## Answers

### 1. The class prologue's unbalanced `Pop` (spec 3.3, open question 10)

**Flash 8's compiler writes exactly the same, and Flash Player 8 does not
mind.** Both compilers open a class module with one step per package
segment and one for the class:

```
Push '_global'; GetVariable; Push 'jazari'; GetMember; Not; Not; If L1
Push '_global'; GetVariable; Push 'jazari' 0 'Object'; NewObject; SetMember
L1: Pop
```

The `If` (taken when the package exists) jumps to the `Pop`, and the other
path leaves nothing on the stack either, so the `Pop` runs on an empty stack
on both paths. The class step jumps to the `Pop` after `CallFunction
ASSetPropFlags`, which is balanced when the class is defined and stray when
it already exists. The jump targets were checked in both disassemblies
(`swfdump.py`): Rascal `If +39`, `+48`, `+3020` and Flash 8 `If +24`, `+30`,
`+2927` all land on that `Pop`. Ruffle logs `Avm1::pop: Stack underflow`
for Flash 8's own SWF as for ours. Flash Player 8 runs Flash's own classes
with this prologue and ran our SWF with identical traces. Neither fallback
(a Rascal patch, or the runtime as a frame-1 prelude) is needed.

### 2. `DoInitAction` order relative to frame-1 scripts

**The class is defined before root frame 1's script and before a child
clip's frame-1 script, in both players, whatever the tag order.** Flash 8
puts the class module (DefineSprite, ExportAssets
`__Packages.jazari.as3.Runtime`, DoInitAction) at the end of frame 1, after
the frame's DoAction and every PlaceObject2; Al-Jazari puts it first in
frame 1. In all four player and compiler combinations the first line of
root frame 1 and the first line of the child's frame 1 print
`typeof jazari.as3.Runtime.listen` as `function`, and the root's frame
script runs before the child's (`root1;clip1;`). Only export frame 1 (Flash
8's default) was tested.

### 3. `this` in plain calls and inside `fn.call`

**Flash 8 agrees with Ruffle in every case**, so the decision of section 2.4
holds: `fn.call(owner, evt)` and no `this` rewriting.

| call | `this` |
|---|---|
| `f()`, a root frame function, from a root frame script | the root |
| `g()` calling `f()` | the root |
| `h = f; h()` | the root |
| `o.m = f; o.m()` | `o` |
| `f.call(x)` | `x` (a clip or a plain object) |
| `mc.cf()`, a function of the clip's timeline | `mc` |
| `cf2 = mc.cf; cf2()` on the root | the root, not `mc` |
| `mc.callsOwn()`, which calls `cf()` | `mc` |
| a listener called by the runtime | the owner passed to `listen` |

A bare goto inside a function moves the timeline the function was defined
on, not `this`: `mc.jump.call(_root, 2)` and the same listener registered
through the runtime with owner `_root` both moved `mc` and left the root.

Consequences for the translator (recommendations, not tested in AS3 here):
pass as owner the timeline the listener function belongs to. For a bare
name that is the registering timeline. For `mc.f` passed as a listener,
AS3's method closure has `this == mc`, so the owner should be `mc` (with key
`"f"`, which also matches AS3's deduplication of that closure). An AS3
method closure stored in a variable and called plainly keeps its `this` in
AS3 but gets the caller's timeline in AS2 (the `cf2` row): a warning case.

### 4. Scene bias of computed gotos

**Rascal's patch 6 and Flash 8 compile the same bytes.** The scene B
frame-1 script of `rt-scope` is byte-identical in both SWFs. Both write
`GotoFrame2 sceneBias=3` (3 = scene B's first root frame, 0-based) for
`gotoAndStop(n)` at the top level, inside a function declared in scene B,
and for `gotoAndStop(lab)` with a label string; no bias in the first scene,
including a function expression compiled there; `_root.gotoAndStop(n)` is a
method call without bias; the literal `gotoAndStop(4)` is `GotoFrame 6`.
Both players land on the same frames: `n = 3` gives root frame 6 (scene B
frame 3), `jumpB(2)` frame 5, `jumpA(2)`, compiled in scene A and called
during scene B, frame 2 (scene A's frame 2: the bias is fixed when
compiling), the label frame 7,
`_root.gotoAndStop(3)` frame 3 (absolute) and the literal frame 7. The
remark "not checked against Flash" of patch 6 in `vendor/rascal/PATCHES.md`
is now answered (that file is not changed by this step).

### 5. `import` with short calls (spec 3.3, open point)

`import jazari.as3.Runtime;` at the start of line 1, followed on the same
line by the script's own first statement, then `Runtime.listen(…)`,
`Runtime.buttonMode(…)`, `Runtime.dispatch(…)`: both compilers accept it,
`Runtime == jazari.as3.Runtime` is true and the listeners work in both
players (`rt-import`).

## Other findings

- Rascal rejects a static initialiser that is not a constant ("Variables
  may only be initialized with constants"), and when any class fails,
  `jazari_publish::script::class_tags` publishes no class at all: in the
  first run of this step every runtime call was a silent no-op. The runtime
  has no static initialisers. A user class with an error on the class path
  would disable the runtime the same way; the lowering (step 8) should
  report that, or compile the virtual runtime class on its own.
- Writing `useHandCursor` on a clip makes it an own property that `for..in`
  lists in Ruffle; the runtime hides it after writing. Flash Player 8 was
  only run after that change.
- Real mouse input in Flash 8 was not exercised: there, slots were called
  as `btn.onRelease()` and so on. Real events were checked in Ruffle only.
- One Flash 8 capture (`rt-listen`, Flash's own build) exited with code 1
  once and passed when rerun; its console output was not kept.

## Rerun after the adversarial reviews (2026-11-10)

The runtime gained `enabled`, `isEnabled` and `rootFrame`, and dispatches
rollOver before mouseOver (AS3's order: Ruffle's `interactive.rs` and its
tests `focus_events_mouse_basic` and `focus_events_mouse_same_object`,
whose expected output is recorded from Flash Player). `rt-listen` gained
T10 (`enabled` on a clip made with `createEmptyMovieClip`: no listener,
a listener, the listener removed, enabled again; a button never set) and
its expected traces the new over order; `rt-scope` gained the label `btwo`
and checks of `rootFrame`. The fixtures were rebuilt with `build.py all`
(the main checkout's oracle scripts, holding `target\flash8.lock`) and a
`jazari-cli` of the `as3-translator` worktree:

| fixture | lines | Ruffle, our SWF | Flash Player 8, Flash 8's SWF | Flash Player 8, our SWF | expected | Ruffle with clicks against expected |
|---|---|---|---|---|---|---|
| `rt-listen` | 80 | reference | identical | identical | identical | identical (92 lines) |
| `rt-import` | 6 | reference | identical | identical | identical | identical (8 lines) |
| `rt-scope` | 27 | reference | identical | identical | identical | — |

In both players `rootFrame` gives `5 5 5 bfour 2x` for `2`, `"2"`,
`" +2 "`, `"bfour"` and `"2x"` with start 3; a bare `gotoAndStop(lab2)` in
scene B lands on root frame 7 (the label's frame 5 plus the bias 3,
clamped), while `_root.gotoAndStop(rootFrame(lab2, 3))` lands on the
label's frame 5, and `rootFrame("3", 3)` on frame 6. T10 traces `false
false`, `false true`, `false false`, `true true` and `true` in both
players.
