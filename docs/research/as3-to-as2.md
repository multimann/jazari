# Research: ActionScript 3 snippets translated to ActionScript 2 (design)

Status: tier 1 implemented (work-plan steps 1 to 12, section 7) for the
read-only milestone: the `jazari-as3` crate (parser, lowering rules,
`lower_document`, the runtime class), the hooks in `jazari-as2`,
`jazari-xfl`, `jazari-preview`, `jazari-cli` and `jazari-app`, the document
fixtures and the AS3 twin. Tier 2, tier 3 and editing are not implemented.
Section 9 records what was built, where it departs from the design below
and how it was checked; section 1.4 records the user's decisions.

Written on 2026-10-31 as a design from three research reports (a survey of
what real files use, a semantics study with probes, an architecture study
with a prototype) and from checks made while writing this note. Where the
reports disagreed, the choice and its reason are given in place, marked
**Decision**. Rows that the implementation changed are marked
**Implemented** with the rule that was built.

Every claim carries one of these evidence tags:

| Tag | Meaning |
|---|---|
| probe F8 | run in Flash 8 (Test Movie through `tools/oracle`), Output panel captured |
| probe R | published by Al-Jazari (jazari-cli, or a hand-written XFL) and run in Ruffle's AVM1 |
| probe AVM2 | AS3 compiled with Ruffle's `tools/asc/asc.jar` and run in Ruffle's AVM2: secondary evidence for AS3, not Flash Player |
| source | read in Ruffle (rev 07d3e430), vendored Rascal or Al-Jazari at HEAD |
| docs | Adobe documentation: AS2 and AS3 Language References, Developer Connection articles (2010, archived), Animate help |
| public | public third-party files: AS3 projects on GitHub, a CS5 class handout reproducing snippet bodies |
| sample | counted in a private Animate CC lesson (counts and shapes only; its code, names and strings stay out of this repository) |
| assumed | reasoning or memory, not checked |

Probe material is under `target/as3-design/` (never committed): `semantics/`
(the `sem8`/`sem8b` probes with their Flash 8 traces, and `as3/` with the
AVM2 programs), `architecture/proto/` (a line-preserving prototype with the
runtime class), `synthesis/probe-this/` (`this` in plain calls, functions on
skipped frames). `survey/` and `architecture/` also hold extracts of the
private lesson and must never be copied into git.

## 1. Decision and scope

### 1.1 The decision

The user decided that Al-Jazari stays an ActionScript 2 tool that publishes
SWF 8. It will open documents whose frame scripts are AS3 written in the
simple "Code Snippets" style and translate them to AS2, so they run in a
SWF 8. Full AS3 (packages, classes, the document class, display-list
programming) is out of scope, and every unsupported construct is reported
at its exact place.

At HEAD an AS3 document's scripts go to the AS2 compiler unchanged. In the
private lesson 48 of 98 scripts compile and 50 fail at a `:*` parameter type
[probe R, sample]. Worse, some AS3 compiles as AS2 and misbehaves without
any error [probe R]:

- `MovieClip(this.root).gotoAndPlay(1, "Quiz")` goes to root frame 1 and
  drops the scene;
- `btn.visible = false` does nothing;
- `btn.addEventListener("click", f)` does nothing.

So every script of an AS3 document goes through the translator. A plain AS2
compile is never a fallback.

### 1.2 What "snippet style" means

Frame scripts, and only frame scripts, that:

- register listeners on named stage instances (`MouseEvent.CLICK` or the
  string `"click"`, typed or untyped handler parameter) and declare the
  handlers as named frame functions;
- navigate a timeline: stop, play, go to a frame number or label with or
  without a scene, next or previous frame or scene, on the timeline itself,
  on the root, on the parent or on a named child clip;
- open links (`navigateToURL` with a `URLRequest`);
- show, hide, move, rotate, fade or scale named instances through
  properties;
- use plain statements: variables, arithmetic, `if`/`else`, `switch`,
  loops, `trace`, `Math`;
- carry the snippet comment blocks, which are inert.

The panel's conventions [docs]: code goes into a layer named Actions,
created above the others when missing; handlers are named `fl_<Action>`
with `_2`, `_3` suffixes; a selected shape is converted to a movie clip and
unnamed targets get automatic names (`movieClip_1`, `button_1`); every
snippet starts with a block comment (title, description, numbered
instructions). Hand-written code in the same spirit matters as much: the
private lesson uses no `fl_` names, registers 97 of its 100 listeners with
the string `"click"` and an `evt:*` parameter, keeps a `URLRequest` in a
typed local, and calls gotos on named child clips [sample].

Not snippet style, always reported: package and class code, the document
class, AS3 linkage classes with code, `new` of display classes,
`addChild`/`removeChild`/`getChildAt`/`setChildIndex`, `Vector`,
`Dictionary`, `RegExp`, E4X, `ByteArray`, namespaces, video, mobile and AIR
APIs.

### 1.3 Tiers

Tier 1 is what the first milestone translates. Until a later tier lands, a
script that uses one of its constructs gets an error naming the construct
and is not published (section 4).

**Tier 1 (must)**

| # | Pattern | Typical AS3 | Use |
|---|---|---|---|
| 1 | Stop/play on a frame | `stop();` | sample 50; catalogue [docs] |
| 2 | Click to go to a frame (stop or play), next/previous frame | `startBtn.addEventListener(MouseEvent.CLICK, fl_ClickToGoToAndStopAtFrame_3); function fl_ClickToGoToAndStopAtFrame_3(event:MouseEvent):void { gotoAndStop(12); }` | sample 62 handler bodies; catalogue [docs, public] |
| 3 | Click to go to a scene; next/previous scene | `MovieClip(this.root).gotoAndPlay(1, "Quiz");` | sample 9; one public lesson about 20 [public] |
| 4 | Child clip control | `door_mc.play(); fan_mc.gotoAndStop(3);` | sample 32 |
| 5 | Frame-level gotos inside clips | `gotoAndPlay(40);` | sample 19 |
| 6 | Links | `navigateToURL(new URLRequest(u), "_blank");` and the typed-local form | sample 3 [docs] |
| 7 | Show/hide and simple properties | `hint_mc.visible = false; ball_mc.x -= 50; logo_mc.alpha = 0.5;` | the user's scope; catalogue [docs] |
| 8 | Mouse events on buttons and clips | click, mouse down/up, mouse over/out, roll over/out | catalogue [docs] |
| 9 | Listener semantics | several listeners per event, re-registration on revisits and on later keyframes, `removeEventListener` | sample: 40 registrations accumulate on persisting buttons; a public lesson stacks two snippets on one button 8 times [public] |
| 10 | Handler scope | `this`, `root`, `parent`, `MovieClip(...)`/`Object(...)` casts | sample 9 |
| 11 | Declarations | imports, type annotations, typed locals and frame variables with AS3 defaults, `int` coercion, `const` | sample |
| 12 | Click targets | buttons and movie clips, `buttonMode`, `mouseChildren`, `useHandCursor` | the panel turns shapes into `movieClip_N` [docs] |
| 13 | Basic event object | `event.currentTarget.visible = false;` (type, target, currentTarget) | Click to Hide [public] |
| 14 | Cheap companions | `trace` with several arguments, `Math`, `SoundMixer.stopAll()` | catalogue; Stop All Sounds stacked with navigation 8 times [public] |
| 15 | Reporting the rest | a parse of the whole AS3 frame-script grammar, so everything outside the tiers is named precisely | design |

**Decision.** Stop All Sounds and the basic event object move up from the
survey's tier 2 to tier 1, and the typed-variable defaults and `int`
coercion found by the semantics study join the tier-1 declarations. They
are cheap, they sit next to tier-1 code on the same buttons, and a script
with one untranslated construct is not published at all.

**Tier 2 (should)**: functions and variables used on a frame other than the
one declaring them (hoisting); `ENTER_FRAME` (the Animation snippets,
per-frame checks); keyboard (Key Pressed, arrow keys) and stage mouse
events; `Timer`, `setTimeout`, `getTimer`; drag and drop with
`hitTestObject`/`hitTestPoint`/`dropTarget`; dynamic and input text
(`text`, `appendText`, `setTextFormat`, AS3 number conversions,
`toFixed`); playhead queries that need tables (`currentLabel`,
`currentScene`, root `currentFrame` from symbol timelines); key event
fields; `stage.stageWidth`/`stageHeight`/`focus`; `for each`, default and
rest parameters, `is`, `uint`; custom cursor; non-ASCII identifiers;
`dispatchEvent(new MouseEvent(...))` (needed by the test fixtures).

**Tier 3 (later)**: sound play/stop and library sounds (Al-Jazari publishes
no sounds yet); Load and Unload (`Loader`, `URLLoader`, symbols from the
library); `new TextField()`; fullscreen and quit buttons; `SharedObject`;
filters, `ColorTransform`, `Tween` classes; `MOUSE_MOVE` on objects,
`DOUBLE_CLICK`, `MOUSE_WHEEL`; AS3 `include "file.as"`; `Vector` as an
`Array` with a warning.

**Out**: Bring to Front (display-list iteration), display-list programming,
packages and classes, the document class, AS3 components with code, video
snippets, `Dictionary`, `RegExp`, E4X, `ByteArray`, mobile and AIR snippets.

Frequencies outside the private lesson are not measured: tiers 2 and 3 rest
on the snippet catalogue, one public e-learning project and judgement
[public, assumed].

### 1.4 User decisions

Taken by the user on 2026-10-31, after this design was written; they
answer questions 1 to 5 of section 8.

- Al-Jazari stays an ActionScript 2 tool. AS3 is never supported as a
  language; the translator is an import aid for snippet-style AS3 frame
  scripts.
- A script with any line that cannot be translated is left out of the SWF
  entirely, as a script with an AS2 compile error is today; the publish
  continues (question 2).
- Behaviour is faithful to AS3: the translation copies what AS3 does (for
  example, listeners that accumulate on a persisting button), never a guess
  at what the author meant (question 3).
- A small AS2 helper class, `jazari.as3.Runtime`, inside published SWFs is
  acceptable (question 4).
- Features that need Flash Player 9 or later are reported as unsupported
  (question 5).
- Editing, and so the source-of-truth question, is out of scope: this
  milestone is read-only (question 1 stays open for later).

The reason behind the work: the user's real lesson, made in Animate CC with
snippet-style AS3, works in Animate, but played as AS2 in Flash Player 8 it
ran like a continuous movie instead of waiting for clicks. The translated
SWF 8 must stop where the original stops and navigate on clicks exactly as
Animate's own SWF does (section 9.3).

## 2. Mapping rules

The translator rewrites token runs and keeps every line break (section
3.6). It prefers idiomatic AS2 where the meaning is identical, and calls
the runtime class `jazari.as3.Runtime` (section 3.3) only where AS2 cannot
express AS3's behaviour. Below, `S` is the 0-based first root frame of a
scene, from the document's scene table.

### 2.1 Declarations and syntax

| AS3 | AS2 emitted | Tier | Evidence |
|---|---|---|---|
| `import flash.…;` | removed; the line stays, empty. An unknown package is reported at its first use | 1 | probe F8 (an unused import is accepted); probe R (Rascal cannot load `flash.events.MouseEvent`) |
| type annotations (`:int :uint :Number :String :Boolean :* :void :MouseEvent …`) | removed | 1 | probe F8 (rejects `:void`, `:*`, unknown classes); probe R (Rascal rejects `:*`, `int`, `MouseEvent`, but accepts `:void`) |
| `var n:int;` (typed, no initialiser) | `var n; if (n === undefined) n = 0;` on the same line. Defaults: `int`/`uint` 0, `Number` NaN, `Boolean` false, `String`/`Object`/`Array`/classes null, `*` undefined | 1 | probe AVM2 (the defaults); probe F8 (AS2 starts undefined, `undefined++` is NaN, `var x;` does not reset on re-entry) |
| `var n:int = v;` | `var n = v;` (runs each time the frame runs, in both) | 1 | probe F8, probe AVM2 |
| a store to an `int` variable (`=`, `+=`, `/=` …, not `++`/`--` or an integer literal) | `i = (expr) \| 0` | 1 | probe AVM2 (`int 7/2` is 3); probe F8 (`\|0` wraps like AS3) |
| **Implemented:** a store to a `Number`, `String` or `Boolean` variable: an initialiser, `=`, a compound assignment, a typed parameter | a value already of the type stays (a number expression, a concatenation with a string that is never null, an equality, `<=` and `>=` (written NaN-safe, below), `<` and `>` between numbers that are never NaN, a variable of the type); a literal is converted by the translator (`"010"` is 10, `" 0x1A "` 26, `5` `"5"`, `"false"` true, `null` 0, null and false, `undefined` NaN, null and false; a string needing a power of ten beyond 10^22, or of more than 15 digits, is left to `Runtime.num`, which reads it the same way, so that one string gives one number in every player); a constant string (`"a" + "b"`) stored into a `Boolean` is decided too; anything else becomes `Runtime.num(v)`, `Runtime.str(v)` or `!!(v)`. Compound: `n += v` is `n = Runtime.num(n + v)` when `v` may be no number (other operators give numbers, though computed with AS2's conversions: 9.4); `s op= v` is `s = Runtime.str(s op v)` except `+=` (a string whenever `s` is one); `b op= v` is `b = !!(b op v)`. A parameter is converted when its function starts (`n = Runtime.num(n);`), as an `int` one is. `++`/`--`, returned values and member stores (`this.n = v`) are not converted | 1 | probe AVM2 (the twin: fixture `typed-stores`, 24 lines, and a non-strict probe of the literal folds); probe F8+R (`rt-convert`: AS2's own `Number()`, `String()` and `!!` differ from AS3 on `""`, `" 12 "`, `"010"`, `"-0x10"`, `"Infinity"`, null, undefined and `[7]`; `Runtime.num` and `str` give AS3's values in both players) |
| **Implemented:** a unary plus `+v` | a literal converted by the translator (`+"5"` is `5`); `v` when it is certainly a number; `Runtime.num(v)` otherwise | 1 | probe F8+R (both compile a unary plus to nothing: `+v + 1` with `v = "5"` traces `51`); probe AVM2 (the twin: `6`; fixture `typed-stores`, line 25) |
| **Implemented:** the value of `v++` or `v--` (not a statement) | `Runtime.num(v++)` when `v` may be no number | 1 | probe F8+R (the old value stays a string: `n = w++` with `w = "5"`, then `n + 1`, traces `51`); probe AVM2 (`6`) |
| **Implemented:** `a <= b`, `a >= b` with a side that may be NaN or no number (anything but number literals, `int`/`uint` variables, `int()`, bitwise results, display objects' numeric properties, and their sums, differences and products) | `(a > b === false)`, `(a < b === false)` | 1 | probe F8+R (`a <= b` compiles to `Greater`, `Not`, which is true for NaN and undefined; `NaN < 1` is undefined; `(NaN > 1) === false` is false in Flash Player 8); probe AVM2 (false; fixture `typed-stores`, line 26) |
| **Implemented:** `!` of a constant string (`!"x"`, `!("a" + "b")`) | `false` or `true`, decided by the translator, as is `Boolean(<constant string>)` | 1 | probe F8+R (both fold `!"x"` to true, SWF 6's rule that reads the string as a number; Flash 8 folds the whole constant expression); probe AVM2 (false; fixture `typed-stores`, line 27) |
| **Implemented:** an operand of `-`, `*`, `/`, `%`, `&`, `\|`, `^`, `<<`, `>>`, unary `-` or `~` that the types prove a string or `null` (a `String` variable or parameter, a string literal, a concatenation with one, `charAt`, `substr` and the other `String` methods that give a string, called on a string); also the value of a compound store with these operators, a `String` variable as its target, a string stored into an `int` or passed to `int()` | a string through `Runtime.num` (`n - s` is `n - Runtime.num(s)`, `int(s)` is `((Runtime.num(s)) \| 0)`); a constant string converted by the translator (`n -= ""` is `n -= 0`, `"012" * 2` is `12 * 2`); `null` is 0 (`m *= null` is `m *= 0`), except for the bitwise operators, where AS2's NaN and AS3's 0 both give 0. Numbers, booleans, undefined and untyped operands stay | 1 | probe F8+R (`rt-operands`: AS2 reads `""`, `" 12 "`, null and objects as NaN and `"012"` as 10, AS3 as 0, 12, 0, its number and 12; `num` gives AS3's values in every player); probe AVM2 (the twin; fixture `operands`, lines 1 to 3, 7 and 9) |
| **Implemented:** `a + b` with a `String` variable or `null` on one side and, on the other, anything but a string that is never null or `undefined` | `Runtime.plus(a, b)` (`s + 1`, `s + n`, `s + raw`); `null` among numbers and booleans only is written 0 (`null + 1` is `0 + 1`); a compound `+=` the same, converted to the target's type (`s += 1` is `s = Runtime.str(Runtime.plus(s, 1))`, `i += s` with `i:int` is `i = Runtime.num(Runtime.plus(i, s)) \| 0`). A string that is never null on either side joins strings in both and stays; any other sum stored into a `String` is converted (`var t:String = s + 1` is `var t = Runtime.str(Runtime.plus(s, 1))`: AS3 stores `"1"` when `s` is null) | 1 | probe F8+R (`rt-operands`: AS2 adds null and objects as NaN, AS3 null as 0 and an object as its `toString()`); probe AVM2 (fixture `operands`, lines 4, 7 and 12) |
| **Implemented:** `<`, `>`, `<=`, `>=` with a string or `null` on one side and a number, a boolean, `null` or `undefined` on the other; of two strings | the string or `null` read as AS3 reads numbers (`"" < 1` is `0 < 1`, `s < 5` is `Runtime.num(s) < 5`); two strings, unless both are non-empty constants, through `Runtime.less`, `greater`, `lessEq` or `greaterEq` (Flash Player 8 sorts `""` after every other string; AS3 reads null as 0). `<` and `>` whose value is used, not tested, with a side that may be NaN: `!!(a < b)` | 1 | probe F8+R (`rt-operands`: `"" < "abc"` is false in Flash Player 8, true in Ruffle's AVM1 and in AS3; `NaN < 1` is undefined in AS2, false in AS3); probe AVM2 (fixture `operands`, lines 5, 10 and 13; rule case `operands/compare.txt`) |
| **Implemented:** `a == b`, `a != b` of a string with a number or a boolean | a constant string converted by the translator (`"" == 0` is `0 == 0`), a string that is never null through `Runtime.num`, a `String` variable through `Runtime.equals` (null equals no number); two strings, null and undefined stay, and so do two numbers (NaN equals NaN in AS2: 9.4) and `===`, `!==` | 1 | probe F8+R (`rt-operands`: `"" == 0`, `" 12 " == 12`, `"012" == 12`, `"" == false` and `[12] == 12` are false in AS2, true in AS3; null and undefined compare alike); probe AVM2 (fixture `operands`, line 6) |
| **Implemented:** `s++`, `s--`, `b++`, `b--` as a statement on a `String` or `Boolean` variable | `s = Runtime.str(Runtime.num(s) + 1)`, `b = !!(b + 1)`; the values of `++` and `--` inside an expression stay (9.4) | 1 | probe F8+R (`rt-operands`, the `U` lines); probe AVM2 (fixture `operands`, line 8) |
| `int(x)` | `((x) \| 0)`; never `int(<literal>)` | 1 | probe F8+R (run-time ToInteger wraps); probe R (Rascal folds `int(3000000000)` to 2147483647) |
| `uint(x)`, stores to `uint`, `x >>> 0` | `Runtime.u32(x)` | 2 | probe F8 (`-1 >>> 0` is -1 in SWF 8); source (Ruffle `action_bit_urshift`) |
| `const K = 5;` | `var K = 5;` | 1 | probe F8 (syntax error); probe R (Rascal compiles `const; K = 5`) |
| `Boolean(x)` | `!!(x)`. **Implemented:** a constant string argument (a literal, or literals joined with `+`) becomes `true` (non-empty) or `false` (`""`), because Rascal and Flash 8 fold `!` of a string constant with SWF 6 rules (`"a"` is false there) | 1 | probe F8+R (Rascal emits CastOp, which yields null); source (`vendor/rascal` `constant_folder.rs`, `as_bool`); fixture `defaults` |
| `trace(a, b, c)` | `trace(a + " " + b + " " + c)` | 1 | probe AVM2 (joined with spaces); probe F8+R (one argument only) |
| a named function declared inside a block | `var g = function (…) {…};` at that place. **Implemented:** it is no method of the timeline (a new closure on every run, as in AS3), so as a listener it is compared by identity (key `null`) | 1 | probe F8 (Flash 8 drops it silently); probe R (Rascal keeps it); probe AVM2 (the twin: a revisit adds the listener again; that Animate makes only top-level frame functions methods is assumed) |
| `new X(a).m()` | `(new X(a)).m()` | 1 | probe F8+R (Rascal parses `new (X(a).m)()`) |
| AS3 statement ends by ASI | an explicit `;` on the same line | 1 | source (PATCHES.md: Rascal reads `a`, a line break, then `++b` as `a++; b`) |
| identifiers that are AS2 keywords (`and or not eq ne lt le gt ge on onClipEvent tellTarget ifFrameLoaded`) | renamed with the reserved prefix (`__jz_and`); `__jz` is reserved for translator output | 1 | probe F8 (`var and` and `o.on` rejected); probe R (Rascal rejects `var and`, accepts `.on`) |
| **Implemented:** names an AS2 timeline acts on by itself: the clip and button handlers (`onPress`, `onRelease`, `onMouseDown`, `onEnterFrame`, `onLoad` …), the `_` properties (`_x`, `_name`, `_root`, `_global`, `_levelN` …) | renamed with the reserved prefix (`__jz_onMouseDown`) at the declaration, at every use and as members; locals keep their names | 1 | probe R and probe AVM2 (the twin): a frame function `onMouseDown` ran on every mouse press, `onPress` in a symbol turned the timeline into a button that swallowed its child |
| **Implemented:** literal forms Flash 8 rejects or reads differently | a quoted object key that is an AS2 name becomes the name; other quoted keys and number keys are reported (tier 2); an array hole is `undefined` and a comma before `]` goes; a function expression loses its name (reported when the body calls it by that name); a decimal literal loses its leading zeros (`010` is 10 in AS3, 8 in Flash 8) | 1 | probe F8 (`{"q1": …}` and `{2: …}`: "Identifier expected"; `[1, , 3]`, `[1, 2, ]`: unexpected comma or bracket; a named function expression: "Function declaration not permitted here"; `010` traces 8); probe R (Rascal rejects the first three) |
| non-ASCII identifiers (locals, functions) | renamed to ASCII-safe names per timeline; non-ASCII instance names read as `this["…"]` | 2 | source (Rascal identifiers are ASCII only, `docs/research/rascal.md` F11); assumed for AS3 |
| `===`, `!==` | unchanged | 1 | probe F8+R |
| `x == NaN`, `x != NaN` | `isNaN(x)`, `!isNaN(x)`. **Implemented:** `false` and `true`, AS3's actual answer (NaN equals nothing), by the faithfulness decision (1.4) | 1 | probe F8 (NaN == NaN is true in AVM1); probe AVM2 (false) |
| casts `MovieClip(x)`, `SimpleButton(x)`, `Object(x)`, `x as T` | `x` | 1 | probe R (the cast of the root survives and the scene is lost); a CastOp yielding null for a Button is assumed by analogy with `Boolean` |
| `x is T` | `x instanceof T` (SimpleButton → Button, Sprite → MovieClip); `is Number/String/Boolean` → a `typeof` test | 2 | probe F8 (`is` rejected, `instanceof Button` works) |
| `typeof` comparisons | warning: AVM1 gives `"movieclip"` for clips and `"null"` for null | 2 | probe F8; probe AVM2 (`"object"`) |
| `for each (var v in a)` | arrays: an indexed loop; objects: `for (var k in o) { var v = o[k]; … }` with an order warning | 2 | probe F8 (AVM1 enumerates arrays in reverse, objects in reverse insertion order) |
| default and rest parameters | `if (arguments.length < n) b = d;`, `var rest = arguments.slice(k);` | 2 | probe F8+R |
| `package`, `class`, `interface`, `namespace`, `x::y`, `CONFIG::X`, E4X, regex literals | reported | out | user decision |

### 2.2 Timeline navigation

A "root scene script" is a frame script of a scene timeline, including the
functions it declares. Receivers that mean the root there: none (bare),
`this`, `root`, `this.root` and their casts.

| AS3 | AS2 emitted | Tier | Evidence |
|---|---|---|---|
| `stop()`, `play()`, bare or inside a function | unchanged | 1 | source (Ruffle `avm1/function.rs`: a bare call in a function acts on the defining timeline, SWF 6+); probe F8 (the same for gotos) |
| `nextFrame()`, `prevFrame()` | unchanged; both stop, both cross scene boundaries | 1 | docs |
| `gotoAndStop(n)`/`gotoAndPlay(n)`, literal, no scene | unchanged; Rascal patch 6 counts from the script's scene | 1 | probe R (a scene-B script's `gotoAndStop(1)` lands on B's first frame); probe F8 (a bare goto in a handler moves the defining timeline) |
| the same with a computed frame | unchanged (GotoFrame2 with the scene bias) when the frame is certainly a number (a number literal, arithmetic, an `int`/`uint`/`Number` variable, `currentFrame` …) or the script is in the first scene. **Implemented** otherwise (a `String` or untyped value, a concatenation): `_root.gotoAndPlay(Runtime.rootFrame(f, S))`, which adds `S` to a number or a string of digits and gives a label as it is; with a scene argument the same with that scene's `S` | 1 | source (PATCHES.md 6); probe F8+R: for numbers Flash 8 compiles the same bytes and both players land on the same frames (section 8, question 10); for a label both players add the bias to the label's frame too (Flash 8 oracle: a scene-2 `gotoAndStop(where)` to a label on root frame 5 landed on root frame 7); source (Ruffle AVM2 `goto_frame`: a string of digits is a frame of the scene, any other string a label of the clip) |
| `gotoAndPlay(n, "S")` on a root scene script, any root receiver | `gotoAndPlay("S", n)`, bare, arguments swapped | 1 | probe F8+R (from a function of scene A called as `btn.onRelease()`, it reached scene B frame 2) |
| the same from a symbol timeline (`MovieClip(root).…`) | `_root.gotoAndPlay(S + n)`, computed by the translator; a frame that may be a string goes through `Runtime.rootFrame(f, S)` | 1 | probe R (prototype); the label case as above |
| `_root.gotoAndPlay("S", n)` (method form with a scene) | never emitted | — | probe F8+R (the scene is read as a frame label; nothing moves) |
| unknown scene name | error at translation time | 1 | docs (AS3 throws ArgumentError); source (patch 6 takes the current scene, Ruffle's AVM2 offset 0) |
| a scene given by an expression | reported; tier 2 calls `Runtime.gotoInScene(_root, [S…], names, frame, play)` with the table at the call site | 2 | design |
| a numeric goto without scene inside a function used as a stage, keyboard or timer listener on a multi-scene root | `Runtime.gotoInScene(…)` with the current scene looked up at run time: such listeners outlive their scene, so the compile-time scene of patch 6 can be wrong | 2 | docs (AS3 resolves against the current scene); assumed |
| `gotoAndPlay("label")` | unchanged when the label is unique on that timeline. A label that matches only when case is ignored is an error (AS3 does not find it). A label in several scenes of the root becomes `gotoAndPlay("S", k)` for the current scene's copy (which copy AS3 picks is assumed: section 8) | 1 | probe F8 (AVM1 labels are case-insensitive, one map per clip); probe AVM2 (case-sensitive) |
| `gotoAndPlay("label", "S")` | root scene script: `gotoAndPlay("S", k)` with k the label's frame in S; symbol timeline: `_root.gotoAndPlay(S + k)` | 1 | source (patch 6 drops the scene from label gotos) |
| a literal label that does not exist | error | 1 | probe AVM2 (#2109); docs; AS2 ignores it silently [probe F8] |
| `nextScene()`/`prevScene()` on a root scene script | `nextScene(); play();` when the adjacent scene exists; nothing otherwise. **Implemented:** `gotoAndPlay("<adjacent scene>", 1)`; past the last (or before the first) scene, `gotoAndPlay("<current scene>", 1)`, since AS3 then restarts the current scene and plays | 1 | source and probe AVM2 (AS3 plays); source (Ruffle's `movieclip_next_scene` and `movieclip_prev_scene` tests, whose expected output is recorded from Flash Player: at an end the current scene restarts); source (patch 6: GotoFrame without Play); probe R (Al-Jazari's `nextScene()` on the last scene goes to root frame 1); fixture `scenes` |
| the same from a symbol timeline targeting the root | `Runtime.sceneStep(_root, [S…], ±1)`. **Implemented** in tier 1 when the symbol appears in exactly one scene: `_root.gotoAndPlay(S + 1)` of the adjacent (or, at an end, the current) scene; otherwise reported as tier 2 | 2 | design |
| `nextScene()` on a symbol timeline's own timeline | nothing | 1 | source (Ruffle AVM2: no scenes, no-op) |
| `currentFrame` | symbol timelines: `_currentframe`; root scene script: `(_currentframe - S)` | 1 | docs and probe AVM2 (counts within the scene); probe F8 (`_currentframe` is absolute) |
| root `currentFrame` from a symbol timeline, several scenes | `Runtime.sceneFrame(_root, [S…])` | 2 | design |
| `totalFrames`, `framesLoaded` | `_totalframes`, `_framesloaded` (whole clip, all scenes); read-only, a write is reported | 1 | probe F8; docs |
| `currentLabel`, `currentFrameLabel`, `currentScene.name`, `scenes`, `currentLabels` | `Runtime` helpers fed with the label and scene tables at the call site (labels are static, so the tables are exact) | 2 | docs; source (Ruffle AVM2 `movie_clip.rs`) |

**Decision (scene gotos).** On root scene scripts the bare AS2 form is
used, not the absolute frame the survey proposed: both are verified, the
bare form reads like the original, and it stays right in a future
one-time conversion when the user inserts frames. Absolute numbers appear
only where AS2 has no scene-aware form.

### 2.3 Display objects

| AS3 | AS2 emitted | Tier | Evidence |
|---|---|---|---|
| `x y rotation width height visible name mouseX mouseY` | `_x _y _rotation _width _height _visible _name _xmouse _ymouse` | 1 | probe F8 and probe AVM2 (same rounding: twips; rotation 270 reads back -90) |
| `alpha` | write `_alpha = (v) * 100`; `alpha += d` → `_alpha += (d) * 100`; read `(_alpha / 100)` | 1 | probe F8 and probe AVM2 (both 8.8 fixed point: 0.33 reads 0.328125) |
| `scaleX`, `scaleY` | `_xscale`, `_yscale`, ×100 on write, ÷100 on read | 1 | probe F8 |
| which receivers are renamed | instance names of the timeline, `this`/`root`/`parent` chains, `e.target`/`e.currentTarget`, variables typed MovieClip, SimpleButton, Sprite, DisplayObject or TextField. Others stay as written, with a warning when untyped. Typed non-display variables are never renamed (`flash.geom.Point` has `x` and `y` in AS2 too) | 1 | assumed (design) |
| `root`, `this.root` and casts | `_root` | 1 | probe AVM2 (on a scene timeline `root == this`) |
| `parent`, `this.parent` | `_parent` | 1 | probe F8; probe AVM2 |
| `this` | unchanged (section 2.4 makes it the timeline inside listeners) | 1 | probe R; source |
| `obj.buttonMode = b` | `Runtime.buttonMode(obj, b)`. The runtime sets a movie clip's hand cursor to `buttonMode && useHandCursor` whenever it installs a handler | 1 | probe F8 (an AS2 clip with handlers shows the hand by default); docs (AS3 needs `buttonMode`) |
| `useHandCursor` | unchanged | 1 | docs |
| `enabled` | **Implemented:** `obj.enabled = b` is `Runtime.enabled(obj, b)` and a read is `Runtime.isEnabled(obj)`: the runtime keeps AS3's value and leaves AS2's `enabled` on while the object has listeners, which AS3 keeps calling (AS2 calls no handler of a disabled object). A disabled button with listeners then shows its over and down states, which an AS3 one does not (`as3-approx-event`) | 1 | source (Ruffle: AVM2 events are dispatched apart from the AVM1 `enabled` filter; a disabled `Avm2Button` stays in its up state); probe R and probe AVM2 (the twin: clicks on a disabled button and clip ran their listeners in AS3, nothing in AS2) |
| `mouseChildren = false` | dropped: an AS2 clip with mouse handlers already takes its children's mouse events | 1 | assumed (known AVM1 behaviour, not probed) |
| listeners on a container and on its children | error (AS3 bubbling has no AS2 equivalent). **Implemented** for receivers written as names, member paths (`card.spot`), `root`/`parent` and casts, at any depth, a symbol listening on itself counting as its every instance; mouse listeners on a text field are reported (tier 2: an AS2 text field has no mouse handlers) | 1 | probe R and probe AVM2 (the twin: a container reached through a path, a child listening on itself and a text field each lost their listener in AS2) |
| `mouseEnabled = false` | `Runtime.mouseEnabled(obj, false)`: detaches the slots, keeps the lists | 2 | assumed |
| `stage.stageWidth`, `stage.stageHeight`, `stage.focus = t` | `Stage.width`, `Stage.height`, `Selection.setFocus(t)` | 2 | probe F8; docs |
| `stage.frameRate`, `stage.displayState` | reported (tier 3: `Stage["displayState"]` needs Flash Player 9.0.28) | 3 | docs; source (Ruffle's AVM1 has it) |

AS2 clip-buttons also jump by themselves to frames labelled `_up`, `_over`
and `_down`: warn when a listener target's symbol has such labels [docs;
the AS3 side is assumed].

### 2.4 Events

`obj.addEventListener(type, f)` becomes

```
jazari.as3.Runtime.listen(this, obj, "click", f, "f");
```

The first argument is the registering timeline (the `this` of the frame
script, or of the listener that registers), the last is the deduplication
key: the function's declared name, or `null` for a function expression.
The runtime keeps, per target object, one ordered list per AS3 event type
of `{owner, key, fn}` entries, hidden from `for..in` with `ASSetPropFlags`.
On first use it installs a dispatcher in the AS2 slot (`onRelease` …). A
dispatch takes a snapshot of the list, builds `{type, target,
currentTarget}` and calls each entry with `fn.call(owner, evt)`.

| AS3 | AS2 emitted | Tier | Evidence |
|---|---|---|---|
| `addEventListener` with a named function | `Runtime.listen(owner, obj, type, f, "f")`; an entry with the same owner and key keeps its place and gets the new function | 1 | probe AVM2 (a duplicate is ignored, order kept); probe F8 (AS2 re-creates a frame function on every visit, so identity cannot deduplicate); probe F8+R (the helper) |
| with a function expression | key `null`: compared by identity, so it accumulates on every visit, as in AS3 | 1 | probe AVM2 (a new closure each time) |
| `removeEventListener(type, f)` | `Runtime.unlisten(owner, obj, type, f, "f")`; removing the last entry deletes the slot | 1 | probe F8+R (`typeof btn.onRelease` is undefined afterwards) |
| add or remove during a dispatch | snapshot: a removed listener still runs this time, an added one waits for the next event | 1 | probe F8+R; probe AVM2 |
| `this` in a named listener | the owner timeline, through `fn.call` | 1 | probe R (prototype); probe F8 (`this` in `onRelease` is the Button object) |
| `this` in a function-expression listener | the owner; warning when used (AS3 gives the global object) | 1 | probe AVM2 |
| `"click"`/`MouseEvent.CLICK`, `MOUSE_UP` | slot `onRelease`; on one release, mouseUp listeners run before click listeners | 1 | docs (order); probe F8+R (the dispatcher's order) |
| `MOUSE_DOWN` | `onPress` | 1 | source (Ruffle `avm1_button.rs`, `events.rs`) |
| `ROLL_OVER`, `MOUSE_OVER` / `ROLL_OUT`, `MOUSE_OUT` | `onRollOver` / `onRollOut`; the runtime also fills `onDragOver`/`onDragOut`, which AS2 fires instead while the mouse button is held. **Implemented:** rollOver before mouseOver, mouseOut before rollOut, as AS3 dispatches them | 1 | source (Ruffle `interactive.rs`, and its tests `focus_events_mouse_basic` and `focus_events_mouse_same_object`, whose expected output is recorded from Flash Player) |
| approximations | AS3 mouseUp fires when the press began elsewhere, AS2 `onRelease` needs the press on the object (warning on `MOUSE_UP`); mouseOver/out of children do not reach the parent | 1 | source; assumed |
| event fields `type`, `target`, `currentTarget` | the runtime object; `.name` read through them becomes `._name`. `e.target` is the listening object, not the innermost child: warning when the target's symbol has nested clips and `e.target` is read | 1 | probe AVM2 (target is the inner child); probe F8 (`target == btn`) |
| a listener on an instance that is not on that frame | the runtime ignores it; static warning (AS3 throws TypeError #1009 and skips the rest of the frame script). **Implemented** faithfully (1.4): when the throw is certain (a top-level call, store or update whose receiver chain starts at the absent instance), that statement and every later top-level statement of the script are wrapped in `if (false) { … }`, function declarations stay at the top level (they are methods in AS3), the typed frame variables they declare keep their default values (guards in front of the `if`), the scripts of the layers below on the same frame are skipped too (Animate compiles one frame's scripts into one method, top layer first), and the warning says so; other uses keep the plain warning | 1 | probe F8 (AS2 is silent); docs; source (Ruffle `container.rs`, `remove_child_from_render_list`, sets a removed timeline child's property to null, as Flash Player does) |
| `stageX/Y`, `localX/Y`, `shiftKey/ctrlKey/altKey` on mouse events | `_root._xmouse`, `obj._xmouse`, `Key.isDown(16/17/18)` | 2 | assumed |
| `hasEventListener(type)` | `Runtime.has(obj, type)` | 2 | design |
| `ENTER_FRAME` on a timeline or clip | `Runtime.listen(…, "enterFrame", …)` into `onEnterFrame` (movie clips only; a button target is reported) | 2 | source (Ruffle `frame_lifecycle.rs`: AS3 runs it before frame scripts, AVM1 elsewhere) |
| stage `KEY_DOWN`/`KEY_UP`, `keyCode`, `charCode`, `Keyboard.LEFT` | one `Key` listener in the runtime; event `{keyCode: Key.getCode(), charCode: Key.getAscii(), shiftKey, ctrlKey, altKey}`; key constants become numbers (the same codes) | 2 | docs |
| stage `MOUSE_DOWN`/`MOUSE_UP`/`MOUSE_MOVE` | `Mouse.addListener` | 2 | docs |
| `Timer`, `TimerEvent.TIMER`/`TIMER_COMPLETE`, `currentCount`, `setTimeout` | `Runtime.Timer` on `setInterval`/`clearInterval` | 2 | docs; probe F8 (`setTimeout` exists in Flash Player 8) |
| `dispatchEvent(new MouseEvent(t))` | `Runtime.dispatch(obj, t)` | 2 | design |
| `DOUBLE_CLICK`, `MOUSE_WHEEL`, `MOUSE_MOVE` on objects, `ADDED_TO_STAGE`, loader events | reported | 3/out | design |

**Decision (deduplication key).** Entries are keyed by owner and name, as
in the architecture prototype. The semantics helper keyed by name alone,
which would merge two handlers of the same name from different timelines;
the private lesson has such names on different timelines [sample].

**Decision (`this`).** The dispatcher calls `fn.call(owner, evt)` and
`this` is not rewritten; the semantics report's alias (`__jz_tl`) is not
needed. A plain call of a timeline function already gets that timeline as
`this` [probe R: `f()`, `g()` calling `f()`, and a clip's own function all
see their timeline; source: Ruffle `scope.rs` calls a variable found on a
scope object with that object as `this`]. Flash 8 agrees in every case
tried (section 8, question 10). **Implemented:** the owner passed to
`listen` is the timeline the listener function belongs to: the
registering timeline for a bare name, and `mc` with key `"f"` for `mc.f`
(AS3's method closure has `this == mc`), also written through casts,
`as` or `this.` (`MovieClip(parent).f` is owned by `_parent`).

### 2.5 Links and other APIs

| AS3 | AS2 emitted | Tier | Evidence |
|---|---|---|---|
| `navigateToURL(new URLRequest(u))` | `getURL(u, "_blank")` | 1 | docs (the AS3 default window opens a new one; AS2 `getURL` without a window uses the current one); source (Ruffle passes an empty target) |
| with a window `w` | `getURL(u, w)` | 1 | docs |
| `var r:URLRequest = new URLRequest(u); navigateToURL(r);` | `var r = {url: u}; getURL(r.url, "_blank");` | 1 | sample (3 such handlers); design |
| `URLRequest.method`, `.data` | reported | 3 | design |
| `SoundMixer.stopAll()` | `stopAllSounds()` | 1 | docs |
| `Math.*` | unchanged, except `Math.min`/`max` with three or more arguments, which are nested | 1 | probe F8 (only two arguments are used) |
| `Array.indexOf/forEach/map/filter/some/every`, `String.replace/match/search`, `Number.toFixed` | `Runtime` helpers; `RegExp` reported | 2 | probe F8 (none exist in Flash Player 8) |
| `Number(s)`, `parseInt(s)` | `Runtime.num(s)` (AS3 rules: `""` is 0, trailing spaces allowed, no octal); `parseInt(s, 10)`. **`num` exists** (typed stores, 2.1); the calls are still reported | 2 | probe F8+R (`Number("")` NaN, `Number("010")` 8); probe AVM2 (0 and 10) |
| `String(n)`, numbers shown as text | unchanged, warning (AVM1 prints 15 significant digits) | 2 | probe F8; probe AVM2 |
| `TextField`: `text`, `htmlText`, `border`, `selectable`, `maxChars`, `restrict` … | same names; `appendText(s)` → `t.replaceText(t.length, t.length, s)`; `setTextFormat(f, b, e)` → `setTextFormat(b, e, f)`; `defaultTextFormat = f` → `setNewTextFormat(f)`; `scrollV`/`maxScrollV` → `scroll`/`maxscroll`; `TextFieldAutoSize.LEFT` → `"left"` | 2 | probe F8 |
| `startDrag(lock, rect)`, `stopDrag()`, `hitTestObject(o)`, `hitTestPoint(x, y, s)`, `dropTarget` | `startDrag(lock, l, t, r, b)`, `stopDrag()`, `hitTest(o)`, `hitTest(x, y, s)`, `eval(_droptarget)` | 2 | docs; source (Ruffle AVM1 `movie_clip.rs`) |
| `Mouse.hide()`, `Mouse.show()` | unchanged | 2 | docs |
| `SharedObject.getLocal`, `.data`, `.flush()` | unchanged | 3 | docs |

### 2.6 The frame-script model

| AS3 behaviour | Translation | Tier | Evidence |
|---|---|---|---|
| Frame functions are methods of the timeline class: they exist on every frame and keep their identity | an AS2 frame function exists only after its frame ran, is re-created on each run, and is never defined when a goto skips its frame. Tier 1: warning when a function is referenced on a frame other than its own. Tier 2: hoisted to the timeline's frame 1 | 1/2 | source (the ABC of an Animate-published SWF, structure only); probe F8+R; probe R (synthesis: a function on a frame skipped by `gotoAndStop` is undefined) |
| Two frames of one timeline declare the same function | error | 1 | assumed (AS3 compile error 1021; not checked in Animate) |
| Frame variables are slots set once per instance; initialisers run each time | declaration-site defaults (2.1); a use before the declaring frame: warning (tier 1), hoisted declaration (tier 2) | 1/2 | probe AVM2; probe F8 |
| A goto in a frame script is deferred to the script's end; only the last counts | AS2 moves at once and queues the target frame's script, even when the playhead moves on. Unchanged, with a warning when one path of a frame script has two gotos (`as3-goto-twice`), and when frame-level code after a goto stops or plays the timeline or reads its `currentFrame` (`as3-goto-deferred`, **implemented**) | 1 | source (Ruffle `goto_frame`); probe AVM2; probe F8 (a queued script ran with the playhead elsewhere) |
| A goto in a listener runs the target frame's script inside the call | AS2 runs it after the handler returns. Unchanged; documented | 1 | probe AVM2; probe F8 |
| The parent's frame script runs before its children's frame-1 scripts; placed instances exist when the script runs | the same | — | probe F8 |
| Stale `<Actionscript>` on instances of an AS3 document | cleared, warning | 1 | assumed (AS3 has no `on()`) |
| Scripts in button and graphic symbol timelines | ignored; warning for buttons | 1 | assumed |

### 2.7 Pitfalls

1. Rascal accepts AS2 that Flash 8 rejects or compiles differently:
   `const`, `:void`, `.on` members, function declarations in blocks,
   `Boolean(x)` (null), `new X().m()`, `int(<literal>)` (saturating). The
   translator emits none of them, and a linter over its output checks it
   (section 6.3). [probe F8+R]
2. Never emit `_root.gotoAndPlay("S", n)`: the scene becomes a frame label
   and nothing moves. [probe F8+R]
3. AS3 `nextScene()` plays, Al-Jazari's AS2 `nextScene()` stops, and on
   the last scene it restarts the movie. [source, probe R]
4. `this` in an AS2 `onRelease` handler is the Button or the clip, not the
   timeline; the dispatcher fixes it. [probe F8]
5. An AS2 slot holds one function. Translated AS3 never assigns
   `obj.onRelease = f` directly; a later one-time conversion may, where
   exactly one listener exists (section 5). [design]
6. AS2 re-creates frame functions on every visit, so deduplication goes by
   owner and name. [probe F8]
7. A member name that is an AS2 keyword breaks the whole frame script in
   Flash 8 (`__jz.on` caused all seven errors of one probe build). Runtime
   method names are checked against the keyword list. [probe F8]
8. A function or variable declared on a frame the playhead has not run, or
   skipped with a goto, does not exist in AS2. [probe R]
9. Typed frame variables start as undefined in AS2: `count++` gives NaN
   without the default. [probe F8]
10. Goto timing differs in frame scripts and in listeners (2.6).
11. String to number: `Number("")` is NaN, `"010"` is 8, trailing spaces
    give NaN. AS2's arithmetic, comparisons and equality convert their
    operands the same way (`5 - ""` and `5 * null` are NaN, AS3 gives 5
    and 0; 2.8). The translator converts typed stores, a unary plus, a
    used `v++`, and the operands its types prove strings or `null` (2.1);
    untyped operands stay (9.4). [probe F8+R]
12. `>>>` returns a signed result in SWF 8. [probe F8, source]
13. AVM1 labels are case-insensitive and global to a clip, so a label in
    two scenes is ambiguous until resolved to a frame number. [probe F8]
14. `for..in` over an AVM1 array runs backwards. [probe F8]
15. An AS2 clip-button shows the hand cursor, swallows its children's mouse
    events and jumps to `_up`/`_over`/`_down` labels. [probe F8, docs]
16. A missing instance throws #1009 in AS3 and is silent in AS2: the
    translation is more forgiving than the original, so it is reported
    statically. [probe F8, docs]
17. The lesson pattern "each keyframe adds a different handler to the same
    persisting button" accumulates in AS3: every click runs all handlers
    registered so far, in registration order, and the last goto wins;
    revisiting a frame does not move its handler to the end. The runtime
    reproduces this exactly. Whether the lesson behaves as its author
    intended in Flash Player is unknown (section 8). [probe AVM2 for the
    list rules; sample for the pattern]
18. Rascal and Flash 8 both compile `a >= b` as `Less2`, `Not` and
    `a <= b` as `Greater`, `Not`, which are true when either side is NaN
    (`charCodeAt` past the end of a string, a failed conversion); the
    runtime tests ranges with `>` and `<`, and the translator writes a
    user's `<=` and `>=` as `(a > b === false)` and `(a < b === false)`
    unless both sides are never NaN. `<` and `>` give undefined then: in a
    test that is false, as in AS3; where the value is used the translator
    writes `!!(a < b)`. [probe R (a loop that never ended while writing
    `Runtime.num`); source (both disassemblies of `rt-convert`); probe
    F8+R (2.1, `rt-operands`)]
19. Both compilers compile a unary plus to nothing and push the old value
    of `v++` as it was, so `+"5" + 1` and `(w++) + 1` with `w = "5"` are
    `"51"`. [probe F8+R]
20. Both compilers fold `!` of a constant string with SWF 6's rule (the
    string read as a number: `!"x"` is true), although a SWF 7 or later
    player is true for any non-empty string at run time; Flash 8 folds the
    whole constant expression. Rascal is left as it is, since it matches
    Flash 8 for AS2 documents. [probe F8+R]
21. Flash Player 8 sorts `""` after every other string: `"" < "abc"` and
    `"" < " "` are false, `"abc" < ""` is true. Ruffle's AVM1 sorts it
    first, as AS3 does; the other pairs tried agree (prefixes, case,
    non-ASCII code units). The runtime orders two strings by their code
    units itself, and the translator compares two strings through it
    unless both are non-empty constants. Plain AS2 documents still order
    `""` differently in Ruffle and in Flash Player 8 (a preview
    difference, not the translator's). [probe F8+R: `rt-operands`, the
    `S` lines]

### 2.8 Operand conversions: the facts

The runtime fixture `rt-operands` (`tools/oracle/fixtures/as3-runtime`)
applies every binary operator to every pair of 13 values (`0`, `12`,
NaN, `""`, `"12"`, `" 12 "`, `"012"`, `"abc"`, null, undefined, true,
false, `[12]`), every unary operator to each, and compares 13 pairs of
strings. Its AS2 ran in Flash Player 8 (compiled by Flash 8 and by
Al-Jazari) and in Ruffle's AVM1; the same program in AS3 (`as3-1.as`)
ran in the AS3 twin. Of the 169 pairs per binary operator, the cells
where Flash Player 8 differs from AS3 (`build.py facts rt-operands` lists
each one) [probe F8+R, probe AVM2]:

| operator | cells | AS2 reads otherwise than AS3 |
|---|---|---|
| `+` | 24 | null when no string is joined (`null + 12` is NaN, AS3 12; `null + null` NaN, AS3 0; `null + true` NaN, AS3 1); an object (`[12] + 0` NaN, AS3 `"120"`). Strings join alike (numbers in them get 15 digits in AS2) |
| `-` `*` `/` `%` | 74, 71, 58, 40 | `""` and null (NaN, AS3 0), `" 12 "` (NaN, AS3 12), `"012"` (10, AS3 12), an object (NaN, AS3 its number). Numbers, NaN, `"12"`, `"abc"`, undefined and booleans alike |
| `<` `>` | 104, 104 | the conversions of `-`; a NaN side gives undefined (AS3 false); an object is never ordered (AS3 compares its `toString()`); `""` sorts after every other string (Flash Player 8 only) |
| `<=` `>=` | 85, 85 | the same, and a NaN side gives true (compiled as `!(a > b)`; AS3 false) |
| `==` `!=` | 13, 13 | a string next to a number or a boolean is read as `Number()` reads it (`"" == 0`, `" 12 " == 12`, `"012" == 12`, `"" == false` are false; AS3 true); an object next to a primitive is never equal (`[12] == 12`; AS3 true); NaN equals NaN. null and undefined alike: `null == undefined` is true, `null == 0` false, and `x == undefined` gives the same in both for every value |
| `===` `!==` | 1, 1 | NaN equals NaN |
| `&` `\|` `^` `<<` `>>` `>>>` | 21, 61, 64, 48, 32, 32 | `" 12 "` (0, AS3 12), `"012"` (10), an object (0); `""` and null give 0 in both |
| `&&` `\|\|` | 0 | none |
| unary `-`, `~` | 5, 3 of 13 | as `-` and the bitwise operators |
| unary `!` | 0 of 13 | none |
| unary `+`, the value of `v++` and `v--` | 10 of 13 | nothing is converted (2.7, pitfall 19) |
| what `++` and `--` store | 5 of 13 | as `-` |

Ruffle's AVM1 gives Flash Player 8's cells except on the 20 lines of
strings compared with `""` and 3 of the 13 string pairs (pitfall 21). The
fixture's `R` lines run the same pairs through the translation's helpers
(`plus`, `num`, `equals`, `less`, `greater`, `lessEq`, `greaterEq`): 234
lines, equal to the twin's AS3 lines in Flash Player 8 and in Ruffle.

## 3. Architecture

### 3.1 Chosen: a translator crate in front of the AS2 pipeline

A new crate, `crates/jazari-as3` (Unlicense, no registry dependencies),
holds:

1. a lexer for AS3 tokens (regex literal versus division by context, `...`,
   `::`, `.<`, `@`, E4X starts, hex and exponent numbers), with trivia
   (white space, comments) attached to tokens;
2. a hand-written recursive-descent parser for the whole AS3 frame-script
   grammar (statements, ASI, `for each`, `const`, `is`/`as`, `Vector.<T>`,
   `ns::x`; `package` and `class` recognised only to be rejected), with byte
   spans on every node and recovery at statement level (`;`, a statement
   boundary newline, `}`);
3. lowering rules, each with tests, run over the syntax tree and the
   timeline context; each rule emits edits that replace token runs and
   reuse the original argument text;
4. per script: AS2 text, a line map, a status per line and diagnostics;
5. the AS2 runtime class, embedded as source.

The existing pipeline (Rascal behind `jazari-as2`, then `jazari-publish`)
compiles the AS2 text unchanged.

Why this option:

- The AS2 is real text. The UI can show it next to the AS3, and a later
  one-time conversion is the same output. Only token runs change, so
  comments, Arabic strings and layout survive. [probe R: prototype]
- Line numbers stay the same, so Rascal's positions map back for free and
  a side-by-side view lines up row for row.
- Vendored Rascal is untouched; Ruffle's AVM1 playerglobal, which Rascal
  also builds, stays byte-identical. [source: PATCHES.md policy]
- Recovery, several errors per script, exact spans and AS3 vocabulary are
  under our control.
- The translator sees the document model: instance kinds, labels, scenes.
- It is a pure function: fast unit tests without Ruffle.
- No new third-party dependency.

Costs: two parsers to maintain; AS3 grammar corners (ASI restricted
productions, regex versus division, `Vector.<T>`, E4X) must at least be
recognised; a translator bug shows up as a Rascal error on generated text,
reported as an internal translation error at the AS3 line; columns inside
rewritten spans are approximate.

Size: about 6 to 8 thousand lines with tests for tier 1, the UI included
(section 7). [assumed, from the prototype]

### 3.2 Rejected options

**AS3 dialect inside vendored Rascal.** One parse from AS3 to bytecode,
positions for free, and Rascal's resolver and code generator reused. But
Rascal's syntax tree is private and its parser has no error recovery, so
one syntax error fails the whole script; it produces no AS2 text (the UI
and a conversion would need a printer from a tree that has lost comments);
it is not upstreamable and turns Rascal into a fork, against PATCHES.md's
small-and-additive policy; and every change must keep Ruffle's
playerglobal byte-identical. [source]

**Reusing an existing AS3 parser crate.** `as3_parser` 1.0.25 (Apache-2.0,
May 2024) or its fork `mxmlextrema-as3parser` 1.7.0 (March 2025) would give a
full grammar. But they bring 16 or so dependencies (regex, bigint, serde_json,
the author's own crates), one maintainer, an AST designed for a compiler
rather than for keeping layout, and recovery and span quality that nobody
here has checked. Kept as a spike if the hand-written parser turns out
costly. [docs: crates.io and docs.rs only; not built]

**Thin syntax pass plus a large runtime.** Strip types, swap scene goto
arguments, and let an AS2 runtime install AS3-style properties (`x`,
`visible`, scaled `alpha`) on `MovieClip.prototype` and `Button.prototype`
with `addProperty`. It handles dynamic receivers, but reports almost
nothing statically (against the user's "report precisely"), costs a getter
on every access, collides with timeline variables of the same names, and
`addProperty` on `Button.prototype` under Flash 8 is unverified. Kept only
as a warned fallback idea for receivers that cannot be resolved
statically. [assumed]

**Compiling AS3 as AS2 with a few textual fixes.** Rejected: AS3 that
parses as AS2 misbehaves silently (section 1.1). [probe R]

### 3.3 The runtime class

- `jazari.as3.Runtime`, AS2 source embedded in `jazari-as3` (kept as
  `runtime/Runtime.as` for review and for the Flash 8 oracle).
- Delivered as a class module. `jazari-as2` gains an additive option,
  `CompilerOptions::virtual_classes`, consulted before the disk class
  paths. Rascal records the reference and the existing
  `jazari_publish::script::class_tags` emits a `__Packages` DoInitAction
  before frame 1, only when a script uses the class. The fully qualified
  name is reserved; a user file with that path is shadowed, with a
  diagnostic. [probe R: the prototype ran this path with the class file on
  disk; source]
- DoInitAction runs before frame actions: Ruffle runs it at preload, and a
  child clip's frame-1 script could already use the class in the
  prototype. [source, probe R] Flash 8 places the class module at the end
  of frame 1 and Al-Jazari at its start; in both players and both orders
  the class exists on the first line of root frame 1 and of a child's
  frame 1. [probe F8+R, section 8 question 10]
- Generated calls use the full name, which is verified. An `import` at the
  start of line 1, sharing the line with the script's first statement, with
  short `Runtime.…` calls also works in both compilers and both players.
  [probe F8+R, fixture `rt-import`]
- Tier-1 surface: `listen`, `unlisten`, `buttonMode`; **implemented**
  also `enabled`, `isEnabled` and `rootFrame` (2.2, 2.3), `num` and
  `str` (typed stores, 2.1), and `plus`, `equals`, `less`, `greater`,
  `lessEq` and `greaterEq` (operand conversions, 2.1 and 2.8; `add`,
  `lt`, `gt`, `le` and `ge` are AS2 keywords). Tier 2 adds `has`,
  `dispatch`, `mouseEnabled`, `u32`, `toFixed`, array and string
  helpers, `sceneFrame`, `sceneStep`, `gotoInScene`, label helpers,
  `Timer`, key and stage-mouse listeners. Tables (scene starts, labels) are
  passed at the call site, so the runtime holds no per-document state.
- Hidden properties use the reserved `__jz` prefix.
- Rascal's class prologue ends every namespace step with an unbalanced
  `Pop` (`create_if_not_exists` in
  `vendor/rascal/src/internal/as2_codegen.rs`); Ruffle logs a stack
  underflow and carries on. [source, probe R] **Answered:** Flash 8's
  compiler writes exactly the same prologue, and Flash Player 8 runs it
  (Flash's own classes carry it), so neither fallback (a Rascal patch, or
  the runtime as a frame-1 prelude) is needed. [probe F8+R, section 8
  question 10]

**Decision (delivery).** A class module, as the architecture report
proposed, rather than the semantics report's helper object prepended to
root frame 1: no script gains lines that are not the user's, runtime errors
belong to one tested file, and nothing is emitted when no script needs it.
The semantics helper's verified behaviour (dispatch order, snapshot, slot
removal, keyword-safe names) carries over into the class.

### 3.4 Integration points

1. **Version selection.** `doc.publish.actionscript_version >= 3` selects
   translation; every other value keeps today's AS2 path. [source:
   `jazari-xfl` `PublishSettings`, `jazari-publish/src/movie.rs`]
2. **Lower, publish, remap.** `jazari_as3::lower_document(&Document) ->
   Lowered` makes a lowered copy that changes only:
   - `Frame.script`, which becomes the AS2 text;
   - `SymbolInstance.script`, cleared with a warning;
   - `Linkage.class_name` of AS3 classes, cleared with a warning (AS3
     component linkage is already dropped by the reader at HEAD: source,
     `jazari-xfl/src/reader/document.rs`; the component errors in the
     research runs came from a release binary older than commit 56fc60a);
   - `publish.actionscript_version`, set to 2, so `jazari-publish`'s AS3
     summary (`summarize_as3`) never fires and the translator's own summary
     replaces it.

   Layer and frame structure stay identical, so origins and `frame_map`
   line up. `jazari-publish` is not changed. `Lowered::remap` maps
   release-build diagnostics back to AS3 lines.
3. **jazari-as2.** `virtual_classes` (additive) and an exported `LineIndex`
   so both crates count lines and columns the same way. `Origin` is not
   changed in tier 1: every diagnostic points at an AS3 line, and an
   internal error names the generated line in its text. (The architecture
   report's `Origin.generated` flag can come with the editing milestone.)
4. **jazari-xfl.** Additive `PublishSettings` fields: `DocumentClass`,
   `AS3PackagePaths`, `AS3AutoDeclare`, `AS3Strict`, `AS3ConfigConst`,
   `LibraryPath`; `Linkage.base_class`. A new `Document::scene_table()`
   gives the scene names and first root frames that
   `jazari_publish::script::scene_context` computes today; `jazari-publish`
   switches to it once the workflow now editing that crate has landed, and
   until then a test asserts that both agree.
5. **Timeline context.** Per timeline a `TimelineInfo`: kind (root scenes,
   movie clip, button), the scene table and each script's scene, an
   instance table (name → kind, frame spans, layer; guide layers excluded,
   as they are not published), labels, and the declarations of every frame
   (functions, variables and their types) from a first pass over all
   scripts. The unit of translation is the whole timeline, because AS3
   compiles all scenes of the root into one class.
6. **CLI.** `jazari-cli publish` lowers AS3 documents by itself; `jazari-cli
   dump <doc> --scripts --as2` prints each script's AS3 and AS2 side by side
   with line status and diagnostic codes; `--strict` keeps its meaning.
7. **App.** `OpenDoc` gains `as3: Option<Arc<Lowered>>`, computed in
   `jobs::open_document`. Translator diagnostics go to Output once, at open,
   under a new source "AS3". The Actions and Properties panels change as in
   section 5.
8. **Stage build.** User scripts are omitted from it anyway; the lowered
   copy serves both builds.
9. **Side finding.** The app's compiler leaves the document folder out of
   the class path and the CLI's puts it in (`jazari-app/src/jobs.rs`
   versus `jazari-cli/src/publishing.rs`) [source]. The virtual runtime
   class does not depend on it; the inconsistency should be fixed on its
   own.

### 3.5 Data flow

```
XFL ── jazari_xfl::open ──► Document (AS3 frame scripts)
                               │  publish.actionscript_version >= 3
                               ▼
                 jazari_as3::lower_document
       per timeline: parse every script ─► collect declarations
                     ─► lower each script with TimelineInfo
                               │
       Lowered { doc: AS2 copy, translations, diagnostics }
                               │
       jazari_publish::publish(&lowered.doc, …, compiler + virtual runtime class)
                               │
       PublishOutput ─► Lowered::remap(diagnostics) ─► Output panel / CLI
```

### 3.6 Source maps

- Edits never change the number of line breaks: line breaks inside removed
  tokens are written again at the end of the replacement, and a removed
  import leaves an empty line. A debug assertion and a property test
  enforce it.
- The line map is the identity for every original script. Code hoisted in
  tier 2 is appended after the last line of the frame-1 script, with a
  range map back to its frame and line.
- Columns are exact for the translator's own diagnostics and approximate
  for Rascal errors inside rewritten spans; lines are always exact.
- Each line has a status: verbatim, rewritten, approximated (a warning),
  untranslated (an error).
- Line breaks follow `jazari-as2`'s `LineIndex` (`\n`, `\r\n` and a lone
  `\r`); columns count characters.

### 3.7 Caching

The output is deterministic (ordered maps only). In the read-only
milestone the translation runs once per open, and identical AS2 text keeps
hitting `jazari-as2`'s SHA-256 cache across Test Movie runs. For editing, a
per-timeline cache keyed by (rules version, hash of `TimelineInfo`, hash
of the scripts) re-translates only the edited timeline.

## 4. Diagnostics

**Principle.** The user wrote AS3, so every message speaks AS3 and points
at an AS3 line. The generated AS2 appears only when the translator itself
failed.

**Types.** Inside the crate: `As3Diagnostic { code, severity, span,
message, help }`, with stable kebab-case codes asserted by tests and printed
by `dump --as2`. At the boundary it becomes a `jazari_as2::Diagnostic`
(message plus `; ` plus help), positioned by the shared `LineIndex`
(1-based lines, character columns).

**Severity.**

- Error: the construct cannot be translated, or the translation would
  change behaviour materially. That script is not published, exactly as an
  AS2 compile error is handled today; the publish continues.
- Warning: translated with a documented approximation.
- Info: document-level notes.

**Noise.** Exact equivalents (event constants, annotations, supported
imports, casts) say nothing. An unsupported import is reported at its use,
not at the import. Identical warnings are grouped once per document with a
count, as the Output panel already groups rows.

**Operand conversions** (2.1, 2.8) say nothing either. An operator whose
operands the types prove may be read differently is rewritten exactly
(`Runtime.num`, `Runtime.plus`, `Runtime.equals`, `Runtime.less` …), so
it is an exact equivalent. An operator with an untyped operand is left as
it is, without a warning: almost every line of arithmetic in a lesson has
one (a `*` parameter, an array element, an event field), and a warning on
each would bury the rest; the gap is recorded in 9.4 instead.

**Message shape.** `<the construct as written> <what happens>; <what to
do>`. Examples (own names):

- `error: Scene 1 › layer 'Actions' › frame 20, line 9, column 5:
  removeEventListener with a function expression removes nothing (in AS3
  too); declare the function by name and pass that name`
  (`as3-anon-remove`)
- `warning: Quiz › layer 'Actions' › frame 3, line 4, column 1:
  MouseEvent.MOUSE_UP becomes onRelease, which runs only when the press
  started on the same object` (`as3-approx-event`)
- `error: … line 14, column 2: 'nextBttn' is not an instance name on this
  timeline` (`as3-unknown-instance`)
- `warning: … line 6, column 1: 'nextBtn' is not on this frame; AS3 stops
  this script here with error #1009, the translation carries on`
  (`as3-instance-absent`; **implemented** with two texts: where the throw
  is certain, "… and the translation skips the rest of the script as AS3
  does", see 2.4)
- `error: … line 2, column 34: there is no scene named 'Quizz'`
  (`as3-unknown-scene`)
- `warning: … line 3, column 1: 'resetQuiz' is declared on frame 30 and
  used here on frame 1; it exists only after frame 30 has run`
  (`as3-cross-frame`; tier 2 hoists the function instead)
- `error: PublishSettings.xml: the document class 'Main' is ActionScript 3
  class code and is not translated; frame scripts still run, but its
  members do not exist` (`as3-document-class`)
- `error: … line 7, column 5: internal translation error: the generated
  AS2 (line 7) does not compile: expected ')'; please report this script`
  (`as3-internal`)

Initial codes: `as3-syntax`, `as3-unsupported` (names the construct and its
tier), `as3-unknown-scene`, `as3-unknown-label`, `as3-label-case`,
`as3-unknown-instance`, `as3-instance-absent`, `as3-cross-frame`,
`as3-duplicate-function`, `as3-approx-event`, `as3-anon-this`,
`as3-anon-remove`, `as3-event-target`, `as3-receiver-unknown`,
`as3-goto-twice`, `as3-document-class`, `as3-linkage-class`,
`as3-instance-script-ignored`, `as3-button-script-ignored`,
`as3-internal`. **Implemented** in addition: `as3-unknown-name` (a function
or class that is neither declared nor a known AS3 name),
`as3-container-listener` (listeners on a container and on its child),
`as3-button-labels` (a clip target with `_up`/`_over`/`_down` labels),
`as3-goto-deferred` (code after a frame-script goto that AS3 runs before
it), `as3-idiom` (the AS2-document lint below) and `as3-summary`.

**Summary.** One diagnostic per document replaces today's AS3 summary:
`ActionScript 3: 96 of 98 frame scripts translated to ActionScript 2; 2 are
not published (see below)`.

**Strict mode and auto-declare.** Unknown instance names are errors when
`AS3Strict` is on and warnings otherwise. The meaning of the stored values
(the lesson has `AS3Strict` 2 and `AS3AutoDeclare` 4096) is unconfirmed
[sample, assumed]. **Implemented:** any non-zero `AS3Strict` counts as
strict [assumed].

**AS2 documents.** A lint gives an Info when an AS2 document's script
uses AS3 idioms (`addEventListener` with a mouse event,
`MovieClip(this.root)`, `navigateToURL`), because such code compiles and
does nothing [probe R]. **Implemented** always on, with no switch, in
every AS2 publish of the CLI (`compare` and the golden tests included);
it parses and walks each script on a 16 MiB thread.

**Robustness.** Translation runs inside `catch_unwind` with a nesting
limit, like `jazari-as2`; a panic becomes one `as3-internal` error for that
script. **Implemented:** parsing and translating run on a 16 MiB thread;
a panic in the parser or in the translation of one script is one
`as3-internal` error for it (not published), and a panic in the checks
across scripts leaves every script out, with one `as3-internal` error for
the document. `MAX_NESTING` (128) bounds the parser's recursion and
`MAX_EXPR_DEPTH` (500) the chains it builds in a loop, so a tree is a few
hundred levels deep at most; a longer chain is reported
(`as3-unsupported`). The summary that the CLI prints after a publish
counts a script the compiler rejected as not published; so does the app's
Output summary after every build, its row changed in place.

## 5. UI

### 5.1 Read-only milestone

- **Actions panel header:** the current crumbs, a badge "ActionScript 3.0"
  and a toggle [AS3] [AS2 (generated)] [Side by side]; AS3 by default,
  remembered for the session.
- **One gutter for all views.** Lines are preserved, so side by side needs
  no diff alignment.
- **Gutter marks** from the line status: nothing for verbatim, a faint dot
  for rewritten, an amber triangle for approximated, a red cross for
  untranslated. The exact span is underlined; hovering shows the message
  and its code; clicking selects the Output row.
- **Banner** above a script with errors: "1 line could not be translated;
  this script is not published", with a link to Output.
- **Generated view:** rewritten tokens tinted; removed imports are empty
  lines; an untranslated statement appears as a comment placeholder on its
  line; runtime calls carry a tooltip (AS3 listeners accumulate, AS2
  handler properties replace each other); the text can be copied.
- **Instance scripts** of an AS3 document show with the note "ignored in
  ActionScript 3 documents".
- **Timeline:** a keyframe whose script has a translation error gets a
  small red mark on its script glyph.
- **Properties:** "ActionScript 3.0: frame scripts translated to
  ActionScript 2.0 (n of m)", and the document class, flagged when present.
- **Arabic:** comments and strings are copied verbatim, so the code view's
  shaping works the same in all three views.

### 5.2 Editing later: what is the source of truth?

Al-Jazari cannot save XFL yet (milestone-1 scope), so both answers below
wait for an XFL writer.

**(a) The AS3 text stays the source**, translated live per timeline on
every edit. The file remains an Animate AS3 document; the user's code is
kept; later translator improvements help old files. But the editor needs
AS3 highlighting, hints and Check Syntax; the planned Flash 8-style Script
Assist (an AS2 catalogue) does not fit, so AS3 documents get text mode
only; users write new code in a restricted AS3 subset with surprising
limits; and every publish depends on the translator for ever.

**(b) A one-time conversion**, "Convert document to ActionScript 2…",
writes the AS2 into the scripts and sets `ActionScriptVersion` to 2. One
language in the tool: Script Assist, the Flash 8 documentation and the
Flash 8 oracle all apply, and the publish path is simple again. But the
round trip to Animate is lost (Animate has not published AS2 documents
since Flash Professional CC [docs]), and runtime calls stay in the code unless the conversion writes
idiomatic AS2 where it can (one listener on a button becomes
`btn.onRelease = function (…) {…}`).

Suggested default, for the user to decide: (a) while a document is AS3, in
text mode, with live diagnostics; (b) as an explicit command that saves a
new file and shows a conversion report, never silently on save.

## 6. Test plan

The truth comes in two layers. The AS3 meaning is fixed by hand-written
expectations with references, backed where feasible by Ruffle's AVM2. The
AS2 side is checked against Flash 8, because the generated code is AS2.

### 6.1 Rule tests

Golden text files in `crates/jazari-as3/tests/rules/`, each with
`--- as3`, `--- as2` and `--- diagnostics` (codes, lines, columns). At least
one positive and one negative case per rule: both event-name forms, scene
gotos from root and symbol timelines, labels, casts, `this`, `root`,
`parent`, links, properties, function-expression listeners. All examples
are our own; nothing comes from the private lesson or from Adobe's snippet
text.

### 6.2 Parser tests

Acceptance of the whole frame-script grammar (ASI restricted productions,
regex versus division, `Vector.<T>`, `for each`, `is`/`as`); parse-and-reject
cases with exact messages (package and class, E4X, `ns::x`, `CONFIG::X {}`);
recovery with several errors and correct positions; a nesting and panic
fuzz smoke test.

### 6.3 Invariants over the whole rule corpus

1. The AS2 has exactly the AS3's line count; the map is the identity
   outside hoisted code.
2. Every generated script compiles with `jazari_as2::Compiler`; a Rascal
   error there is a translator bug.
3. Translating twice gives identical bytes.
4. A Flash 8-clean linter finds none of the forms of pitfall 1 and no AS2
   keyword used as a name.

### 6.4 Runtime tests

- `jazari.as3.Runtime` compiles through `compile_classes`.
- Behaviour fixtures in Ruffle: listener order, deduplication by owner and
  key, `fn.call` binding, removal during dispatch, slot deletion, the hand
  cursor rule.
- The same AS2, with the runtime class on Flash 8's class path, built by
  JSFL through `tools/oracle` and run in Flash 8 (taking
  `target/flash8.lock`); traces compared with Ruffle's. This is legitimate
  oracle use (an AS2 question) and also answers: the class prologue's
  stray `Pop`, DoInitAction order, `this` in plain calls and in `fn.call`,
  and the scene bias of computed gotos.

### 6.5 Document fixtures

`tests/fixtures/as3/<name>/`: `xfl/` (PublishSettings with
`ActionScriptVersion` 3), `expected-trace.txt` written by hand, `NOTES.md`
giving the AS3 rule behind each expected line, and an optional `input.txt`
of clicks. The golden harness gains a row kind "expected trace": publish
(with lowering), run N frames, compare the trace. **Implemented** as a test
file of its own, `crates/jazari-cli/tests/as3_golden.rs` (`golden.rs` is
held by another workflow); its table pins the known gaps of the
translation, so that a fix shows up as a failure. The clicks are injected
(6.6); scripted `dispatchEvent` is tier 2 and not used.

First fixtures:

| Fixture | Covers |
|---|---|
| `nav-basic` | `stop`, click handlers in both event-name forms and `evt:*`, numeric gotos, next/previous frame, child clip control |
| `scenes` | scene gotos from root and symbol timelines, next/previous scene including the last scene, labels with and without a scene, a label used in two scenes |
| `listeners` | accumulation across keyframes on a persisting button, re-entry, one handler name on two timelines, removal during dispatch, function-expression listeners |
| `links` | `navigateToURL` inline, through a typed local, with a window; the `getURL` target checked in the disassembly (`dump --swf`) |
| `props` | `visible`, `x`/`y`, `alpha`, `scaleX`, `rotation`, with read-backs |
| `scope` | `this`, `root`, `parent` and casts inside handlers on root and clip timelines |
| `defaults` | typed frame variables, `int` stores, `const`, multi-argument `trace` |
| `unsupported` | only the expected diagnostics (codes, lines, columns) |
| `as2-silent` | the three AS3 lines that compile silently as AS2 (section 1.1), for the lint |

Example, `listeners` (own code). One scene, frames 1 to 3, a button
`nextBtn` spanning all three, clicks at frames 1 and 2:

```
// frame 1
stop();
nextBtn.addEventListener(MouseEvent.CLICK, first);
function first(e:MouseEvent):void { trace("first " + currentFrame); nextFrame(); }
// frame 2
nextBtn.addEventListener("click", second);
function second(e:*):void { trace("second " + currentFrame); }
```

Expected trace: `first 1`, `first 2`, `second 3`. The second click runs
both listeners in registration order; `nextFrame()` inside a listener moves
the playhead at once in both AS3 and AS2, so `second` already sees frame 3.

### 6.6 Clicks

- **Scripted:** fixture code calls `dispatchEvent(new MouseEvent(
  MouseEvent.CLICK))`, translated to `Runtime.dispatch`. Deterministic, and
  runnable by the AS3 oracle too, but it skips the `onRelease` wiring.
- **Injected:** `run_headless` in `jazari-preview` learns to inject mouse
  down and up at an instance's centre at frame N (Ruffle player events).
  This tests the real slots; real clicks were never exercised by any probe
  so far.

### 6.7 AS3 behavioural oracle

Feasible with limits [probe AVM2]:

- `java -cp <ruffle>/tools/asc/asc.jar macromedia.asc.embedding.Main -AS3 -strict
  -import <playerglobal_import.abc> -swf Main,400,300,12 Main.as` compiles a
  one-frame SWF in 2 to 4 seconds. The `.abc` is a Ruffle build output in
  a hashed directory under `target/<profile>/build/ruffle_core-*/out/`, so
  the tool finds it by glob.
- That SWF has no `End` tag (the `swf` crate refuses it, Ruffle plays it);
  a patch step sets the frame count, adds scene and label data and the
  `End` tag. Then `jazari-cli render` runs it in Ruffle's AVM2 and prints
  the trace.
- **Phase 1 (exists):** micro-programs written as a class that calls
  `addFrameScript`, the way Animate compiles frame scripts. They answered
  the listener, scene, default-value and `this` questions above. They have
  no timeline content: instances are created in code.
- **Phase 2 (built, `tools/as3-oracle`; its README has the usage, the
  checks and the limits):** an "AS3 twin" per fixture. Take Al-Jazari's SWF 8
  of the fixture, drop its DoAction tags, set version 10 or later and the
  AS3 flag, add DoABC from the fixture's AS3 compiled into a main-timeline
  class (named instances as public variables, symbol timelines as their own
  classes) and SymbolClass. Then the same clicks run on both sides and the
  traces are diffed line by line.
- **Limits:** Ruffle's AVM2 is an emulator (an unknown scene does not
  throw; `for..in` order is hash-based); no input offscreen (use
  `dispatchEvent`, or the injection of 6.6); timers never fire offscreen;
  gotos inside an AS3 frame script are deferred, so navigation tests run
  from listeners. Java stays a development tool, never a product
  dependency.

### 6.8 Private lesson, opt-in

A test gated on the existing `JAZARI_SAMPLES` convention (section 11 of
`docs/ARCHITECTURE.md`): translate every frame script of every sample
document, assert the error count (target 0 for the lesson) and the code
counts, compile every script through `jazari-as2`, publish, and run N
frames headless with no AVM errors. It prints only counts and codes, never
code, names or strings; detailed output goes under `target/`. Never in CI.

### 6.9 App checks

The three Actions views, gutter marks, click-to-locate from Output, the
"AS3" source badge and the Properties summary, checked with CPU-only
screenshots through the existing hidden developer flags.

## 7. Work plan

Another workflow is editing `jazari-publish`, `jazari-cli/tests` and the
fixtures manifest now. The plan keeps away from those files until it lands.

| Step | Work | Files | Size | Depends on | Parallel lane |
|---|---|---|---|---|---|
| 1 | Crate skeleton, lexer, parser, syntax tree, recovery, parser tests | `crates/jazari-as3/src/{lex,parse,ast}`, tests | 2–2.6k lines | — | A |
| 2 | Runtime class (tier 1) and its Flash 8 oracle run: stray `Pop`, DoInitAction order, `this`, scene bias of computed gotos | `crates/jazari-as3/runtime/Runtime.as`, `tools/oracle/fixtures/as3-runtime/` | 300 lines AS2 + JSFL | — | B |
| 3 | `CompilerOptions::virtual_classes`, exported `LineIndex` | `crates/jazari-as2/src/{lib,backend}.rs` | ~150 lines | — | C |
| 4 | `PublishSettings` AS3 fields, `Linkage.base_class`, `Document::scene_table()` with an agreement test | `crates/jazari-xfl/src/{model,reader/publish.rs}` | ~250 lines | — | D |
| 5 | AS3 oracle tooling, phase 2 (AS3 twin) | `tools/as3-oracle/` | 400–600 lines (Python) | — | E |
| 6 | Mouse injection in headless runs | `crates/jazari-preview/src/` (headless module) | ~150 lines | — | F |
| 7 | Tier-1 lowering rules and golden rule tests; the output linter | `crates/jazari-as3/src/rules/`, `tests/rules/` | 1.5–2k lines | 1, 4 | A |
| 8 | `lower_document`, `TimelineInfo`, `remap`, diagnostics and summary | `crates/jazari-as3/src/{document,diag}.rs` | 500–700 lines | 3, 4, 7 | A |
| 9 | Workspace entry and lock update; CLI `publish` lowering and `dump --as2` | root `Cargo.toml`, `Cargo.lock`, `crates/jazari-cli/src/` | ~200 lines | 8; the other workflow's release of `jazari-cli` | — |
| 10 | Document fixtures and the "expected trace" row kind | `tests/fixtures/as3/`, `crates/jazari-cli/tests/golden.rs` | 9 fixtures, ~300 lines | 2, 6, 9; the other workflow's release of `golden.rs` | — |
| 11 | App: lowering at open, Actions views, Output source, Properties, timeline marks | `crates/jazari-app/src/{jobs.rs,panels/*,output.rs}` | 400–600 lines | 8 | G (after 8) |
| 12 | Private-lesson opt-in test | `crates/jazari-as3/tests/samples.rs` | ~100 lines | 8 | after 8 |
| 13 | Tier 2: hoisting with range maps; `ENTER_FRAME`, keyboard, stage mouse, `Timer`; text and number helpers; label and scene helpers; drag and hit tests; `for each`, defaults and rest, `is`, `uint`; non-ASCII names | `jazari-as3` rules and runtime | 2–3k lines | 10 | split by rule group |
| 14 | Optional Rascal patch 7: `Boolean()`, `new X().m()` precedence, `int()` folding, rejecting `const`, `:void`, `.on` and functions in blocks as Flash 8 does | `vendor/rascal`, `PATCHES.md` | ~300 lines | — | any time |
| 15 | Tier 3 and editing (after the XFL writer and the source-of-truth decision) | — | — | 13 | — |

Lanes A to F touch disjoint files and can run at once. Steps 9 and 10 are
the only ones that touch files the other workflow holds today. Tier 1 is
steps 1 to 12: about 6 to 8 thousand lines with tests [assumed].

## 8. Open questions

Questions marked **[user]** need the user's decision; they are written in
plain words. Answers found after the design are marked **Decided** (the
user, section 1.4) or **Answered** (with the evidence).

1. **[user] Editing: which text is the original?** When editing arrives,
   should an AS3 document keep its AS3 text (translated again at every
   publish), or should Al-Jazari offer only "convert this lesson to AS2 and
   save it as a new file"? Suggested: keep AS3 while the file is AS3, and
   offer the conversion as an explicit command. Both need an XFL writer,
   which does not exist yet. **Decided:** out of scope for this read-only
   milestone; the question stays open for the editing milestone.
2. **[user] A script with one line that cannot be translated:** leave the
   whole script out of the SWF (suggested, the same as an AS2 error today),
   or publish the rest of it without that line? **Decided:** the whole
   script is left out; the publish continues.
3. **[user] Faithful or "intended" behaviour?** When a lesson's AS3 code
   behaves surprisingly in Flash Player (for example, every click running
   all the handlers that earlier frames attached to the same button), should
   Al-Jazari copy that behaviour exactly (suggested), or guess what the
   author meant? A warning can point at the pattern either way.
   **Decided:** faithful to AS3, never a guess of intent.
4. **[user] A helper inside each SWF:** is it acceptable that a published
   SWF 8 contains a small AS2 helper class written by Al-Jazari (a few
   hundred lines of code, only when the lesson uses listeners)?
   **Decided:** acceptable.
5. **[user] Newer-player features:** may a SWF 8 use features that need
   Flash Player 9 or later, such as fullscreen, when the lesson is meant to
   run in Ruffle, or should they be reported as unsupported?
   **Decided:** reported as unsupported.
6. **[user] Arabic in dynamic text:** quiz feedback writes text into dynamic
   fields, which Al-Jazari does not yet render correctly in Arabic. Is that
   on the roadmap?
7. **[user] A second lesson:** a second real AS3 lesson would firm up tiers
   2 and 3, which rest today on one lesson, the snippet catalogue and one
   public project.
8. Does the private lesson's listener pattern (2.7, pitfall 17) give the
   navigation its author intended in Flash Player? Needs click injection
   and the AS3 twin, or a real Flash Player run. **Answered for Ruffle:**
   with injected clicks, Animate's own SWF of the lesson in Ruffle's AVM2
   and the translated SWF 8 in its AVM1 reach the same root frame after
   every frame on every explored click path (section 9.3). By the
   faithfulness decision that is the target; a real Flash Player 9+ run
   was not possible here.
9. Does real Flash Player's AS3 `nextScene()` keep playing, as Ruffle's
   AVM2 does? No Flash Player 9+ is available here. **Answered from
   Ruffle's tests:** `movieclip_next_scene` and `movieclip_prev_scene`
   (expected output recorded from Flash Player, by Ruffle's convention;
   not rerun here) show that it plays from the adjacent scene's first
   frame, and that past the last (or before the first) scene it restarts
   the current scene. The translation follows this (2.2).
10. Rascal's stray class-prologue `Pop` under Flash 8; Flash 8's `this` in
    plain calls; the scene bias of computed gotos (all answered by step 2).
    **Answered** by the runtime's oracle run
    (`tools/oracle/fixtures/as3-runtime/RESULTS.md`; fixtures `rt-listen`,
    `rt-import`, `rt-scope` built both by `jazari-cli` and by Flash 8's
    compiler, and played in Ruffle and in Flash Player 8, WIN 8,0,22,0;
    every trace pair identical):
    - *The `Pop`.* Flash 8's compiler writes the same prologue: each
      package step's `If` jumps to a `Pop` that runs on an empty stack on
      both paths, and the class step's `Pop` is balanced only when the class
      gets defined. Flash Player 8 runs it (Flash's own classes carry it);
      Ruffle logs a stack underflow for both compilers' SWFs. No Rascal
      patch or prelude is needed.
    - *`DoInitAction` order.* Flash 8 puts the `__Packages` module at the
      end of frame 1, after the frame's DoAction and placements; Al-Jazari
      puts it first. In both players and both orders the class exists on
      the first line of root frame 1 and of a child clip's frame 1, and the
      root's frame script runs before the child's.
    - *`this`.* In Flash 8, as in Ruffle: a plain `f()`, `g()` calling
      `f()` and an alias `h()` see the root; `o.m()` sees `o`; `f.call(x)`
      sees `x`; `mc.cf()` sees `mc`; the alias `cf2 = mc.cf` called on the
      root sees the root, not `mc`; a listener called by the runtime sees
      its owner. A bare goto inside a function moves the timeline the
      function was defined on, not `this`.
    - *Scene bias.* Rascal's patch 6 and Flash 8 compile a scene-B script
      to identical bytes: `GotoFrame2` with the scene's first root frame as
      bias, at the top level and inside functions, none in the first scene,
      fixed at compile time. Both players land on the same frames.
    - *`import` with short calls* (3.3) works in both compilers.
11. Do AS3 instances, and so their listeners, ever survive a scene change?
    The publisher keeps nothing across scenes, as Flash 8 does; for Animate
    this is assumed.
12. Which label wins in AS3 when one label name is in several scenes and
    no scene is given? Does Animate refuse two frames declaring the same
    function (error 1021)? Still open. The translation takes the current
    scene's copy, following the documentation (`Scene.labels`,
    `currentLabels` are scene-scoped); Ruffle's AVM2 keeps one label map per
    clip in which the first frame wins, so the AS3 twin disagrees (fixture
    `scenes`, last line).
13. What do `AS3AutoDeclare` and `AS3Strict` values mean, and do
    auto-declared names include guide layers and other scenes? Still open;
    the translation counts any non-zero `AS3Strict` as strict.
14. Do disabled AS3 SimpleButtons still dispatch click, and does a disabled
    AS2 button still block objects beneath it? **Answered for the first
    part from Ruffle** (source: AVM2 events are dispatched apart from the
    AVM1 `enabled` filter; a disabled AVM2 button stays in its up state;
    the twin ran the listeners of a disabled button and clip): yes, and the
    translation follows it (2.3). No Flash Player 9+ was run; the second
    part is still open.
15. How strict should receiver typing be for the property renames: an error
    or a warning for an untyped receiver?
16. Number formatting (15 against 17 digits) and implicit string-to-number
    conversion: are warnings enough, or should text assignments of computed
    numbers go through a helper?
17. AS3 `include "file.as"` in frame scripts: translate the file with its
    own origin (tier 3), or always report it?

## 9. Implementation (tier 1)

Built on 2026-10-31 on the `as3-translator` branch, following the work plan
of section 7; `docs/ARCHITECTURE.md`, section 14, describes the code.

### 9.1 What exists

| Step | Where |
|---|---|
| 1 | `crates/jazari-as3/src/{lex,parse,ast}.rs`; `tests/parser_{accept,reject,recovery,fuzz,samples}.rs` and the corpus in `tests/parser/accept/` (valid AS3: each file compiles with asc.jar) |
| 2 | `crates/jazari-as3/runtime/Runtime.as` and its README; `tools/oracle/fixtures/as3-runtime/` (`RESULTS.md`) |
| 3 | `jazari-as2`: `CompilerOptions::virtual_classes`, `shadowed_classes()`, public `LineIndex` |
| 4 | `jazari-xfl`: the `PublishSettings` AS3 fields, `Linkage::base_class`, `Document::scene_table()`; `crates/jazari-publish/tests/scene_table_agreement.rs` |
| 5 | `tools/as3-oracle/` (the AS3 twin) |
| 6 | `jazari-preview`: `Click`, `RunInput`, `RunStep`, `run_headless_with`, `OffscreenRenderer::render_input`; `jazari-cli render --click --frames-log` |
| 7 | `crates/jazari-as3/src/rules/`, `edit.rs`, `api.rs`, `lint.rs`; 98 golden rule cases in `tests/rules/`; `tests/invariants.rs` |
| 8 | `crates/jazari-as3/src/{document,timeline,diag}.rs`: `lower_document`, `Lowered` (`remap`, `translation`), `add_runtime`, `TimelineInfo`; `tests/document.rs` |
| 9 | the workspace entry; `jazari-cli` `publishing.rs` (`lower`, `publish_with_lowering`) and `as3dump.rs` (`dump --scripts --as2`) |
| 10 | `tests/fixtures/as3/` (the nine fixtures of 6.5) and `crates/jazari-cli/tests/as3_golden.rs` |
| 11 | `jazari-app`: lowering at open, the "AS3" Output source, `panels/actions_as3.rs`, Properties and Timeline marks |
| 12 | `crates/jazari-as3/tests/samples.rs` (with `lowering_samples.rs`) |

### 9.2 Where the implementation departs from the design

- **#1009** (2.4): where AS3 certainly throws, the rest of the frame script
  is skipped as AS3 skips it, instead of carrying on with a warning; the
  private lesson has one such script (without the skip the translation
  would register a listener that Animate never registers).
- **`x == NaN`** (2.1): AS3's answer (`false`, `true`), not `isNaN`.
- **`Boolean(<string literal>)`** (2.1): decided by the translator.
- **`nextScene()`/`prevScene()` at the ends** (2.2): the current scene
  restarts and plays, as in AS3, instead of nothing.
- **Listener owner** (2.4): the timeline the function belongs to; `mc.f`
  is registered with owner `mc` and key `"f"`.
- **Rascal limits found by the mutation test:** a trailing comma in an
  argument list or object literal is reported as `as3-syntax` (asc.jar
  rejects it too); a comma sequence in a `for` initialiser is reported as
  tier 2; a returned `int` store is wrapped whole (`return (v) | 0` does not
  compile); locals named like AS2 special actions (`random`, `length`,
  `print` …, which Rascal compiles as actions whatever the script
  declares) get the `__jz_` prefix, and frame functions of such names are
  called as `this.f()`.
- **Codes** (4): six more than the initial list.
- **After the adversarial reviews** (each with rule cases or tests, and the
  review's probes rerun through the AS3 twin):
  - a computed goto frame that may be a string goes through
    `Runtime.rootFrame` and `_root`'s method form on scenes after the first
    and from symbol timelines (2.2);
  - names an AS2 timeline acts on by itself (`onPress`, `onMouseDown`,
    `_x` …) get the reserved prefix, as keywords do (2.1);
  - literal forms Flash 8 rejects or reads differently are rewritten or
    reported: quoted keys, number keys, array holes, a comma before `]`,
    named function expressions, leading zeros (2.1);
  - `enabled` goes through the runtime (2.3);
  - the #1009 skip keeps typed frame variables' defaults and skips the
    scripts of the layers below on the same frame (2.4);
  - rollOver runs before mouseOver (2.4);
  - the container check follows member paths, `root`/`parent`, casts,
    nesting at any depth and symbols listening on themselves; mouse
    listeners on text fields are reported (2.3);
  - a function declared inside a block at frame level is no timeline
    method (2.1); `totalFrames` and `framesLoaded` are read-only (2.2);
  - U+2028 and U+2029 become spaces in the AS2 (a `//` comment they end
    becomes a `/* */` comment), since AS2 does not end a line there;
  - `as3-goto-deferred` warns about code after a frame-script goto that AS3
    runs before the goto (2.6);
  - `MAX_EXPR_DEPTH` bounds chains, and every walk of a tree in the crate
    runs on a 16 MiB thread (4, Robustness).
- **The "expected trace" rows** (6.5) live in `as3_golden.rs`, not in
  `golden.rs`.
- **Follow-ups after the merge (2026-11-10):**
  - the app's Output summary follows the CLI's rule after every build
    (stage, Test Movie, File > Publish): a translated script that a build's
    compiler rejected counts as not published. The rejections of every
    build of the open document are kept (a stage build compiles no frame
    script, so it cannot clear one), and the summary row changes in place
    (`OpenDoc::as3_summary`, `OutputLog::replace`);
  - a class that fails to compile is left out with the classes that need
    it, and the others are published, as Flash 8 does (oracle, 9.3); the
    runtime class therefore stays when a user class fails, and an error in
    the runtime class itself is still the `as3-internal` error that
    `Lowered::remap` makes of it;
  - stores to `Number`, `String` and `Boolean` variables convert the value
    as AS3 does (2.1), with `Runtime.num` and `Runtime.str` where AS2's own
    conversion differs, and typed parameters are converted when their
    function starts, as `int` ones are;
  - `jazari-publish` takes scene names and starts from
    `Document::scene_table()`.
- **After the reviews of the follow-ups (2026-11-10)** (each with rule
  cases or tests, the reviews' probes rerun through the AS3 twin):
  - a unary plus and the value of a `v++` that may be no number go
    through `Runtime.num` (2.1; both compilers compile a unary plus to
    nothing and keep the old value of `v++` as it was);
  - `<=` and `>=` with a side that may be NaN are written
    `(a > b === false)` and `(a < b === false)`, and a `Boolean` store of
    `<` or `>` is converted (2.1, 2.7 pitfall 18);
  - `!` of a constant string, and a constant string in a `Boolean` store
    or `Boolean()`, are decided by the translator (2.7 pitfall 20);
  - string literals stored into a `Number` are folded as AS3 reads them
    to the last bit (C's `pow` for the power of ten, not the nearest
    double), and only where every player's `Runtime.num` gives the same;
    `String` folds of numbers from 1e21 up keep 15 digits, as the twin
    writes them;
  - a failing class among many no longer makes the publish quadratic:
    each class is checked once on its own (`Compiler::check_class`);
  - the operand conversions of AS2's operators and a null `String` in
    `+` are recorded as gaps (9.4).
- **Operand conversions (2026-11-10, third follow-up).** The facts first:
  the runtime fixture `rt-operands` measured every operator against every
  class of operand in Flash Player 8, Ruffle and the AS3 twin (2.8),
  which also found that Flash Player 8 sorts `""` after every other
  string (2.7, pitfall 21). Then the rules of 2.1 (`rules/operands.rs`):
  operands that the types prove strings or `null` are read as AS3 reads
  numbers, `+` with a `String` variable or `null` goes through
  `Runtime.plus`, two strings are compared by the runtime, `==` of a
  string with a number converts it, `<` and `>` whose value is used give a
  boolean, compound stores and `++` on `String` and `Boolean` variables
  convert alike. Untyped operands and two numbers stay (9.4); no
  diagnostic is added (4).

### 9.3 How it was checked

- The whole workspace builds; `cargo test --workspace` (733 tests after
  the review fixes, golden.rs and as3_golden.rs included), `cargo clippy
  --workspace --all-targets -D warnings` and `cargo fmt --check` pass; the
  mutation test also passed 15,000 rounds on each of two other seeds.
- Runtime class: 11 of 11 trace pairs identical across {Rascal, Flash 8's
  compiler} × {Ruffle, Flash Player 8} (section 8, question 10), again
  after the review fixes added `enabled`, `isEnabled`, `rootFrame` and the
  new over order (`tools/oracle/fixtures/as3-runtime/RESULTS.md`).
- The adversarial reviews' probe documents, rerun through the AS3 twin
  with `--compare`: the computed label gotos, typed defaults after #1009,
  the layers below a #1009, functions in blocks, literal forms, `enabled`,
  handler names, `MovieClip(parent).f` and the over order now give the
  twin's trace, ticks and clicks; the container, text-field and
  number-key probes are reported instead (their scripts are not
  published); the deferred goto is warned. Every rule case added for a
  finding fails on the translator from before the fixes.
- Document fixtures: every trace equals its hand-written AS3 expectation
  except the pinned `listeners` gap below; the twin agrees with the
  expectations, except on the label case of `scenes` (question 12).
- **Follow-ups (2026-11-10).** Typed stores: the fixture `typed-stores`
  (24 lines) gives AS3's trace, which the AS3 twin gives too, and
  `twin.py --compare` finds the translation's run identical; a non-strict
  probe of the literal folds (strict mode rejects such literals) agreed
  with the twin on all 4 lines; rule cases `decl/typed_stores.txt`,
  `typed_compound.txt` and `typed_params.txt` (and `decl/types.txt`, whose
  `Number` parameters are now converted). The runtime fixtures were rerun
  in Flash 8 with the new fixture `rt-convert` (AS2's own `Number()`,
  `String()` and `!!` of 25 values next to `num` and `str`): for all four
  fixtures Ruffle with our SWF, Flash Player 8 with Flash 8's SWF and
  Flash Player 8 with ours give identical traces, the three older ones
  their expected traces, and `num`/`str` give the twin's AS3 values
  (`tools/oracle/fixtures/as3-runtime/RESULTS.md`). Failing classes: in
  the Flash 8 oracle, one class of several with a syntax error or an
  unknown type is reported and left out with the classes that need it
  (a subclass, a class that calls it), the others are published and run,
  and the frame scripts run with the missing class undefined; two classes
  with a static `main` are both published. Al-Jazari's SWFs of the six
  probe documents now print Flash 8's Test Movie lines in Ruffle. The app
  summary: unit tests in `jazari-app` (`workspace.rs`, `output.rs`). The
  scene table: all 38 fixtures with an `xfl/` and the private lesson
  (`.fla` and its extracted XFL) published byte-identical before and after
  the switch, release and stage builds (80 SWFs, SHA-256).
- **The private lesson** (counts and frame numbers only; 1 document, 4
  scenes, 185 root frames, 98 frame scripts): 0 parse errors; 98 of 98
  scripts translated and published, 0 errors, 1 warning
  (`as3-instance-absent`); every generated script compiles with Rascal and
  the runtime class, passes the linter and translates to identical bytes
  twice. Played in Ruffle beside Animate's own SWF (SWF 20, AS3, in the
  AVM2): without clicks both stop on root frame 35 over 305 frames, where
  the untranslated AS2 runs on to 55 (the user's original problem).
  Exploring the navigation breadth-first with injected clicks on the
  buttons of each stop frame found 23 stop frames and 173 click paths;
  37,019 root frames were compared, frame by frame, and 0 paths differ.
  Through the `jazari-cli` binary itself (`publish`, then `render --click
  --frames-log` on both SWFs), the run without clicks and the 173 paths
  gave 174 identical runs out of 174, with 37,324 tick and click lines
  compared. After the follow-ups of 2026-11-10 its 98 frame scripts
  compile to the same bytecode as before (every store to its 3 `String`
  variables is a string the translator recognises), its diagnostics are
  unchanged, and only the runtime class module differs (`num` and `str`).
- **After the reviews of the follow-ups (2026-11-10).** The fixture
  `typed-stores` gained three lines (a unary plus and `v++`, comparisons
  with NaN and undefined, constant strings): 27 lines, which the twin
  prints too, and `twin.py --compare` finds the translation identical
  (before the fixes, the translation differed on those three lines).
  Rule cases `decl/unary_plus.txt`, `decl/compare_nan.txt` and
  `decl/constant_strings.txt`. The Flash 8 oracle compiled the same
  operators as AS2 (Flash 8's compiler and Flash Player 8): `+v + 1` with
  `v = "5"` is `51`, `n = w++` keeps `"5"`, `NaN <= 1` is true,
  `(NaN > 1) === false` is false, and `!"x"` is folded to true at compile
  time; Rascal and Ruffle give the same lines. The reviews' number probes:
  a string folded by the translator and the same string read by
  `Runtime.num` at run time agree on 17 of 17 in Ruffle and in Flash
  Player 8 (7 differed before), and the folds equal the twin's values.
  The private lesson's 98 frame scripts compile to the same bytecode as
  before these fixes.
- **Operand conversions (2026-11-10).** The runtime fixture
  `rt-operands` (533 trace lines: 273 operator lines, 13 unary lines and
  13 string pairs in AS2, then 234 lines through the runtime) was built by
  `build.py all` with Flash 8's compiler and with `jazari-cli`: Flash
  Player 8 gives identical traces for both SWFs, and Ruffle the same
  apart from the 23 lines of `""` against other strings (pitfall 21,
  pinned in `build.py`); the 234 lines through the runtime equal the AS3
  twin's lines in all three. The five runtime fixtures were rerun with
  the new runtime class (`tools/oracle/fixtures/as3-runtime/RESULTS.md`).
  The document fixture `operands` (13 lines, strict mode off) gives the
  twin's trace on every line but 11 (`twin.py --no-strict --compare`;
  before the rules, all of its first 11 lines differed), and line 11 is a
  pinned gap; its translated SWF played in Flash Player 8 (the host movie
  of `build.py`) gives the same 13 lines as in Ruffle. Its line 13 holds
  `Runtime.less`, `greater`, `lessEq` and `greaterEq` to AS3's false for
  a null `String` against `"abc"` (unordered): with any of the four
  giving AS2's reading instead, `as3_golden` fails. Rule cases
  `operands/*.txt` (8) cover every rule with its negative cases
  (numbers, untyped operands, strings that join, tests);
  `decl/typed_compound.txt` changed on three lines (`s += raw` through
  `Runtime.plus`, `s -= 1` and `s *= raw + 1` reading `s` with
  `Runtime.num`). A comparison classifies each of its operands once: a
  review found `((… < s) && t) < s` nested 14 deep taking 227 s to lower
  when each side was classified three or four times (0.4 s before the
  rules); the 31 levels the parser allows now lower in 0.01 s (test
  `nested_comparisons_lower_in_polynomial_time`). The private lesson uses
  no operator outside type annotations: its 98 frame scripts translate to
  byte-identical AS2 with identical diagnostics, and its published SWF
  differs only in the runtime class module (1 of 1,241 tags).

### 9.4 Known gaps and open points

- **A goto in a listener followed by another listener of the same click**
  (2.6): AS3 runs the target frame's script inside the call, AS2 after the
  whole dispatch. Left unchanged by design; pinned in `as3_golden.rs`
  (`listeners`, lines 29 and 30). The lesson does not hit it.
- `jazari-xfl` still prints its import warning that the document uses
  ActionScript 3 and Al-Jazari compiles ActionScript 2, next to the
  translator's summary.
- Typed stores (2.1): the value of `++`/`--` on a `String` or `Boolean`
  variable inside an expression (`t = s++`; as a statement it is
  converted), a value returned from a function declared `Number`,
  `String` or `Boolean`, and stores through a member (`this.n = v`,
  `mc.n = v`) are not converted; `Runtime.str` writes numbers with AS2's
  15 significant digits (AS3 writes the shortest that reads back,
  `0.30000000000000004`).
- `Runtime.num` may differ from AS3 in the last bit for strings of more
  than 15 digits (AS3 counts them exactly), and in Flash Player 8 for
  some powers of ten beyond 10^22 (`"2.5e-300"`, `"7e-23"`, `"1e23"`:
  that player's `Math.pow` differs from C's `pow`, which AS3 in Ruffle and
  `Math.pow` in Ruffle both call). The translator folds only strings that
  every player reads alike, so a literal and a value read at run time
  agree in each player (probe AVM2 and Flash Player 8: 17 of 17).
- **AS2's own conversions in operators** (2.8). Translated where the
  types prove the operands strings or `null` (2.1). Left as they are:
  - untyped operands (`*`, untyped variables, array elements, event
    fields, unknown calls) and objects, typed or not (`Array`, `Object`,
    display objects): `raw - 1` with `raw` `""` is NaN, AS3 -1 (fixture
    `operands`, line 11); converting every operand that may be no number
    would rewrite most arithmetic of a lesson;
  - NaN equal to NaN between two numbers (`x == y`, `x === y`), true in
    AS2: numbers are never converted, and only two NaNs differ;
  - the result of `Runtime.plus` used as an operand (`(s + 1) * 2` with
    `s` `" 1"` reads `" 11"` as NaN in AS2, 11 in AS3);
  - `+=` through a member (`mc.x += s`), and the value of `++` and `--`
    inside an expression on a `String` or `Boolean` variable;
  - numbers joined into strings have AS2's 15 significant digits;
  - Flash Player 8 orders `""` after other strings, Ruffle before them
    (pitfall 21), in plain AS2 documents and in a translated comparison
    with an untyped side; a comparison of two strings the types know goes
    through the runtime and agrees everywhere.
- A failing class is reported, but the frame-script lines that name it get
  no warning (Flash 8 warns at each, "There is no class or package with
  the name …").
- Ruffle keeps a button object across a backward goto when the target frame
  places the same symbol at the same depth (Al-Jazari writes no ratio for
  buttons), with its name and listeners; whether Flash 8's and Animate's
  ratios prevent this is unverified (the `scenes` fixture avoids it).
- **A disabled button with listeners** shows its over and down states in
  the translation (AS2's `enabled` stays on so that the listeners run, as
  in AS3); an AS3 one stays in its up state. Warned (`as3-approx-event`).
- **Code after a frame-script goto** (`stop()`, `play()`, a `currentFrame`
  read) runs before the goto in AS3 and after it in AS2: warned
  (`as3-goto-deferred`), not translated.
- `Runtime.rootFrame` hands a label to AVM1's method form, which finds
  labels whatever their case (AS3 does not) and reads a label with `:` or
  `/` as a path.
- Object literals with keys that are numbers or not AS2 names are reported
  (tier 2), not translated.
- The container check works by symbol: a listener on any instance of a
  symbol counts for every instance of it.
- `as3-goto-twice` takes the maximum over `if`/`switch` branches and counts
  a loop body once.
- The comment placeholder for untranslated statements (5.1) exists in the
  app's generated view only, not in `Translation::as2`.
- The lesson was compared in Ruffle only (both AVMs); no Flash Player 9+ is
  available here, and the expected AS3 traces of the fixtures rest on AS3
  rules plus Ruffle's AVM2.
