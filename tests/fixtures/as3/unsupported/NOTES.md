# unsupported

What the translation reports, where, and what it still publishes. The
comparison is of diagnostics: codes, lines and columns
(`expected-diagnostics.txt`). Our own code, written for this fixture.

## Document

One scene, 2 frames (frame 2 labelled `intro`), ActionScript 3 (strict).

| layer | frame 1 script | translated? |
|---|---|---|
| `actions` | `stop()`, a trace, `okBtn.addEventListener(MouseEvent.MOUSE_UP, released)` | yes, with a warning |
| `more` | eleven lines that cannot be translated, then a trace | no |
| `broken` | two syntax errors, then a trace | no |
| `buttons` | `okBtn` (10,10), with an AS2 `on (release)` script on the instance | the instance script is dropped |

The button symbol `OK Button` also has a frame script on its Up frame
(`stop()`), which is dropped.

## Expected diagnostics

The first section is what the translation says about the document as a
whole, as `jazari-cli publish` prints it; the second has one line per
diagnostic of a frame script: place, AS3 line and column (in characters),
severity and code.

| line of the script (`more`) | construct | code | why |
|---|---|---|---|
| 1, column 19 | `new Timer(1000)` | `as3-unsupported` | timers are tier 2 |
| 2, columns 1 and 10 | `addChild(new MovieClip())` | `as3-unsupported` (twice) | display-list programming is never translated |
| 3, column 1 | `stage.displayState = …` | `as3-unsupported` | `stage` is tier 2 |
| 4, column 16 | `gotoAndStop(1, "Nowhere")` | `as3-unknown-scene` | no such scene (AS3 throws an ArgumentError) |
| 5, column 1; 6, column 1 | the second and third goto of the script | `as3-goto-twice` (warnings) | AS3 keeps only the last move of a frame script; AS2 moves at once each time |
| 5, column 13 | `gotoAndStop("missing")` | `as3-unknown-label` | no such label (AS3 error #2109) |
| 6, column 13 | `gotoAndStop("Intro")` | `as3-label-case` | AS3 labels are case-sensitive: `Intro` is not `intro` |
| 7, column 1 | `ghostBtn.visible = false` | `as3-unknown-instance` | no such instance, an error in strict mode |
| 8, column 45 | `removeEventListener` with a function expression | `as3-anon-remove` | it removes nothing, in AS3 too |
| 9, column 7 | `okBtn.z = 10` | `as3-unsupported` | 3D properties need Flash Player 10 |
| 10, columns 1 and 15 | `dispatchEvent(new MouseEvent(MouseEvent.CLICK))` | `as3-unsupported` (twice) | scripted events are tier 2 (so the fixtures use injected clicks) |
| 11, column 32 | `new Vector.<int>()` | `as3-unsupported` | `Vector` is tier 3 |

`broken`: `var a = ;` (line 1, column 9) and a missing `)` (line 2, column
24) are `as3-syntax` errors; the parser recovers after each statement.

`actions`: `MouseEvent.MOUSE_UP` (line 5, column 24) is `as3-approx-event`, a
warning: AS2's `onRelease` fires only when the press started on the same
object.

## Clicks (`input.txt`), run and expected trace

1 click on `okBtn`, 3 frames.

| # | line | rule |
|---|---|---|
| 1 | `frame 1 is published` | A script with errors is left out of the SWF and the publish continues (the user's decision); the clean script of the same frame runs. |
| 2 | `released, approximated by onRelease` | The `mouseUp` listener runs on the release of a click. |

Nothing of `more` or `broken` runs. This trace is the translation's
behaviour, not AS3's: Animate refuses to publish a document with compile
errors (the syntax errors, the unknown instance in strict mode), so there is
no AS3 run to compare, and the AS3 twin cannot be built for this document
(asc.jar stops at `broken`).

## Checks

- `as3_golden.rs`, `unsupported_constructs_are_reported_at_their_place`:
  the diagnostics equal `expected-diagnostics.txt`, and the scripts of
  `more` and `broken` are not published; `fixtures_give_the_expected_traces`
  runs the trace; the CLI test checks that `publish --strict` exits with 1
  here and that `dump --as2` shows the line statuses and codes.
