# nav-basic

Stop, click handlers in both event-name forms, numeric gotos, next and
previous frame, and control of a child clip. Our own code, written for this
fixture.

## Document

One scene, `Scene 1`, 6 frames, 400 x 300 px, 12 fps, ActionScript 3
(strict).

| layer | content |
|---|---|
| `actions` | frame 1: `stop()`, six listeners and their functions; frames 2, 3, 5: `trace("frame " + currentFrame)`; frames 4 and 6: `stop()` and a trace |
| `buttons` | frames 1-6: `nextBtn` (10,10), `backBtn` (105,10), `jumpBtn` (200,10), `playBtn` (295,10), `doorBtn` (10,60), `shutBtn` (105,60); 80 x 40 each |
| `door` | frames 1-6: movie clip `door` (symbol `Door`, 4 frames; frame 1 `stop()`, frame 4 `stop()` and `trace("door open")`) |

Listeners: `nextBtn` and `jumpBtn` and `doorBtn` with `MouseEvent.CLICK`,
the others with the string `"click"`; handler parameters typed
`MouseEvent`, or `*` (`evt:*`).

## Clicks (`input.txt`) and run

17 clicks at the button centres, 22 frames. A click comes after the frame
named and before the next one.

## Expected trace and the AS3 rule behind each line

| # | line | rule |
|---|---|---|
| 1 | `frame 1` | Frame 1's script runs once the frame is entered; `currentFrame` is 1. `stop()` holds the playhead there. |
| 2-3 | `next from 1`, `frame 2` | `nextFrame()` in a listener moves at once and runs frame 2's script inside the call, after the line traced before it; it also stops. |
| 4-5 | `next from 2`, `frame 3` | The same from frame 2. |
| 6-7 | `back from 3`, `frame 2` | `prevFrame()` moves back one frame and stops; frame 2's script runs again on re-entry. |
| 8-9 | `jump from 2`, `frame 5` | `gotoAndStop(5)` with a literal frame. |
| 10-11 | `back from 5`, `frame 4 stops` | Frame 4's script runs on arrival. |
| 12-15 | `play from 4`, `frame 2`, `frame 3`, `frame 4 stops` | `gotoAndPlay(2)` runs frame 2's script inside the call and plays: frame 3 on the next frame, then frame 4, whose `stop()` ends the play. |
| 16-21 | `back from 4`, `frame 3`, `back from 3`, `frame 2`, `back from 2`, `frame 1` | Back to frame 1, whose script runs again: it adds the same named listeners again. |
| 22-23 | `next from 1`, `frame 2` | One line only: adding a listener that is already registered (the same method of the same timeline) does nothing in AS3, so re-entering frame 1 did not double it. |
| 24 | `door at 1` | `door.currentFrame` is the child's own frame; `door.play()` starts it. |
| 25 | `door open` | Three frames later the child reaches its frame 4, whose script stops it and traces. |
| 26 | `shut at 4` | `door.gotoAndStop(1)` sends the child back (its frame 1 script, `stop()`, prints nothing). |
| 27-28 | `door at 1`, `door open` | The child plays again from frame 1. |

The listeners move the playhead as their last statement, so AS3's rule (the
target frame's script runs inside the goto) and AS2's (it runs after the
handler returns) give the same order here.

## Checks

- `crates/jazari-cli/tests/as3_golden.rs` (translation, Ruffle's AVM1, real
  clicks): the trace equals this file; the CLI test also publishes and
  clicks through it with the `jazari-cli` binary.
- AS3 twin (`tools/as3-oracle/twin.py --expect --compare`, Ruffle's AVM2):
  the same 28 lines, and the twin and the translation give the same root
  frame after every frame and click (63 lines compared).
