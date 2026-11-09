# listeners

AS3 listener lists: accumulation across keyframes on a persisting button,
re-entry, one handler name on two timelines, removal and addition during a
dispatch, a function-expression listener, and a goto in a listener that is
followed by another listener. Our own code, written for this fixture.

## Document

One scene, 4 frames, ActionScript 3 (strict).

| layer | content |
|---|---|
| `actions` | frame 1: `stop()`; `nextBtn` → `advance` (`nextFrame()`), `backBtn` → `rewind` (`gotoAndStop(1)`), `addBtn` → `report`, then `addBtn` → a function expression; frame 2: `addBtn` → `step` (string `"click"`, `e:*`); frame 3: `addBtn` → `prune`, then `late`, and `nextBtn` → `after`; frame 4: `trace("frame " + currentFrame)` |
| `buttons` | frames 1-4: `nextBtn` (10,10), `backBtn` (105,10), `addBtn` (200,10) |
| `pad` | frames 1-4: clip `pad` (symbol `Pad`) at (10,100) holding `padBtn` at its (0,0) |

`Pad`'s frame 1 adds `hook` to `padBtn`; `hook` adds `Pad`'s own `report`
to the root's `addBtn` (`MovieClip(parent).addBtn`). So `addBtn` can hold two
functions named `report`, one per timeline. `prune` removes `late` and the
root's `report` and adds `extra`.

Up to the last click, the listeners that move the playhead (`advance`,
`rewind`) are alone on their button and the frames they reach only register
listeners, so the moment a target frame's script runs does not show. The
last click is the case where it does: `nextBtn` then holds `advance` and
`after`.

## Clicks (`input.txt`) and run

12 clicks, 14 frames. Clicks 2, 4, 8 and 9 move the playhead and print
nothing.

## Expected trace and the AS3 rule behind each line

| # | lines | rule |
|---|---|---|
| 1-2 | `report on 1`, `expression on 1` | Listeners run in the order they were added. A function expression sees the timeline's `currentFrame` through its scope. |
| 3-5 | `report on 2`, `expression on 2`, `step on 2` | Frame 2 added `step`; listeners added on earlier frames stay on the persisting button: they accumulate. |
| 6-9 | `report on 1`, `expression on 1`, `step on 1`, `expression on 1` | `rewind` re-entered frame 1, whose script ran again. `report` was already registered (the same method of the same timeline) and keeps its place; the function expression is a new closure, so a second entry is added at the end. `step` stays. |
| 10 | `hook` | `Pad`'s listener adds `Pad`'s `report` to `addBtn`. |
| 11-15 | ... `report in pad` | Two functions named `report` on two timelines are two listeners; `Pad`'s runs last, with `name` being the clip's instance name. |
| 16-22 | `report on 3` ... `prune`, `late on 3` | Frame 3 added `prune` and `late`. During the dispatch `prune` removes `late` and the root's `report` and adds `extra`: the dispatch works on a copy of the list, so `late` still runs this time and `extra` does not. |
| 23-28 | `expression on 3` ... `prune`, `extra on 3` | The next click: the root's `report` and `late` are gone, `Pad`'s `report` stays (removal names the root's function), `extra` runs at the end. `prune` adds `extra` again, which is ignored. |
| 29-30 | `frame 4`, `after on 4` | `advance` runs first: `nextFrame()` in a listener runs frame 4's script inside the call. Then `after` runs and sees frame 4. |

## Known gap of the translation (asserted in `as3_golden.rs`)

Lines 29 and 30 come out swapped: `after on 4`, then `frame 4`. In AS2 a goto
in a handler moves the playhead at once but queues the target frame's
script, which runs after the handler returns, here after the runtime's
dispatcher has called every listener. Section 2.6 of
`docs/research/as3-to-as2.md` leaves gotos in listeners unchanged and
documents this difference; the fixture makes it visible. (The AS3 twin's
self-test document `listeners` shows the same swap.)

## Checks

- `crates/jazari-cli/tests/as3_golden.rs`: the translation's trace equals
  this file with the gap above. The translation keys listeners by owner and
  name (`jazari.as3.Runtime.listen(this, addBtn, "click", report,
  "report")`), so the root's and `Pad`'s `report` are two entries, and
  re-entry keeps one. It warns (`as3-cross-frame`) that frame 3 uses
  `report` from frame 1; the script is still published.
- AS3 twin (Ruffle's AVM2): the same 30 lines. Compared with the
  translation, the root frames after every frame and click are the same and
  only lines 29 and 30 trade places.
