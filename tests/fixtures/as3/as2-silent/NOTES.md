# as2-silent

The three AS3 lines of section 1.1 of `docs/research/as3-to-as2.md` that
compile as ActionScript 2 without an error and then do nothing: a scene goto
through `MovieClip(this.root)`, `visible = false`, and `addEventListener`.
The document is published twice: as the ActionScript 3 document it is
(translated), and forced to ActionScript 2 (the old behaviour, and the
`as3-idiom` lint). Our own code, written for this fixture.

The scripts are written so that they also compile as AS2: no `import`, no
`int`, `*` or event types (`function again(e:Object):void`).

## Document

Two scenes, ActionScript 3 (strict). Root frames: `Start` 1-2, `Second`
3-5.

| scene, frame | script |
|---|---|
| `Start` 1 | `hideMe.visible = false;` and a trace (`hideMe`: an 80 x 40 red clip at (150,100)) |
| `Start` 2 | a trace, then `MovieClip(this.root).gotoAndPlay(2, "Second");` |
| `Second` 1, 2 | a trace each |
| `Second` 3 | `stop()`, a trace, `goBtn.addEventListener(MouseEvent.CLICK, again)`; `again` traces and calls `gotoAndStop(2)` |

`goBtn` (10,10) is on all of `Second`.

## Clicks (`input.txt`) and run

2 clicks on `goBtn`, after frames 4 and 6; 8 frames.

## Expected trace (`expected-trace.txt`, AS3) and the rule behind each line

| # | line | rule |
|---|---|---|
| 1 | `start 1, hidden true` | `visible` is a display property. |
| 2 | `start 2` | |
| 3 | `second 2` | `gotoAndPlay(2, "Second")` goes to frame 2 of `Second` (root frame 4) when the frame script ends, skipping `Second`'s frame 1. |
| 4 | `second 3` | Playing on; frame 3 stops and adds the listener. |
| 5-6 | `again`, `second 2` | The click runs the listener; `gotoAndStop(2)` counts within the current scene. |
| 7 | `again` | The second click: already on frame 2, so the goto does not run its script again. |

## Plain ActionScript 2 (`expected-as2-trace.txt`)

The same document with `ActionScriptVersion` 2 publishes with no error and
gives:

| # | line | what happened |
|---|---|---|
| 1 | `start 1, hidden true` | `hideMe.visible = false` only created a property named `visible` (the trace reads it back); the clip is still drawn. |
| 2 | `start 2` | |
| 3 | `second 1` | `MovieClip(this.root)` is a cast of `this.root`, which AS2 does not have: the cast gives null and the goto does nothing, so the movie plays on into `Second`'s frame 1. |
| 4-5 | `second 2`, `second 3` | |

The clicks print nothing: `addEventListener` does nothing in AS2. This is
the user's original complaint in small: the movie runs on instead of
waiting for the buttons.

The lint (`as3-idiom` infos, printed by `jazari-cli publish` for AS2
documents) notes `MovieClip(this.root)` (`Start` frame 2, line 2, column 1)
and the `addEventListener` with a `MouseEvent` constant (`Second` frame 3,
line 3, column 1). It does not note `visible = false`, which AS2 code may
use as a property of its own, nor `addEventListener` with the string
`"click"`, which AS2 components also have.

## Checks

- `as3_golden.rs`: the translation's trace equals `expected-trace.txt`;
  `as3_lines_compile_silently_as_as2` publishes the AS2 variant (no error),
  checks its trace, the two lint notes, and the pixel at the centre of
  `hideMe` on frame 1: white in the translation, red in plain AS2.
- AS3 twin (Ruffle's AVM2): the same 7 lines and the same root frames as the
  translation (17 lines compared).
