# scope

`this`, `root`, `parent` and the casts `MovieClip(…)`, `Object(…)` and `as
MovieClip` in frame scripts and listeners on the root and on a clip
timeline. Our own code, written for this fixture.

## Document

One scene, 2 frames, ActionScript 3 (strict).

| timeline | script |
|---|---|
| root, frame 1 | `stop()`; frame variable `title` = `"root"`; a trace; `whoBtn` → `who`; a frame function `describe()` returning `"described by " + this.title` |
| root, frame 2 | `trace("root frame " + currentFrame + ": " + (this == root))` |
| `Holder` (clip `holder` at (150,100)), frame 1 | `stop()`; frame variable `title` = `"holder"`; a trace; its `innerBtn` (at its (0,0)) → `inner`, which traces, calls `MovieClip(root).describe()` and sends its parent to frame 2 |

`whoBtn` is at (10,10).

## Clicks (`input.txt`) and run

2 clicks, 4 frames.

## Expected trace and the AS3 rule behind each line

| # | line | rule |
|---|---|---|
| 1 | `root script: true, root` | On the root timeline `this` is the root; a frame variable is a property of the timeline (`this.title`). |
| 2 | `clip script: holder, true` | The parent's frame script runs before the frame 1 script of a child placed on the same frame (Ruffle's AVM2 shows this order in the twin, and Flash 8 for AS2: section 2.6 of the design note). In a clip's script `this` is the clip and `parent` is the root. |
| 3 | `root handler: true, root, root` | In a listener declared on the root, `this` is still the root: frame functions are methods of the timeline. `MovieClip(root)` reaches the same object. |
| 4 | `clip handler: holder, holder, true` | In a listener declared on the clip, `this` is the clip, and an unqualified `title` is the clip's own variable. |
| 5 | `casts: root, root, root` | `MovieClip(parent)`, `Object(root)` and `root as MovieClip` all give the root. |
| 6 | `described by root` | A root frame function called from the clip runs with the root as `this`. |
| 7 | `root frame 2: true` | `MovieClip(this.parent).gotoAndStop(2)` moves the root (the last statement of the listener); root frame 2's script runs. |

The translation keeps `this` and calls listeners with their owner timeline
as `this` (`fn.call(owner, event)`), turns `root` into `_root`, `parent`
into `_parent` and drops the casts.

## Checks

- `as3_golden.rs`: the translation's trace equals this file.
- AS3 twin (Ruffle's AVM2): the same 7 lines and the same root frames as the
  translation.
