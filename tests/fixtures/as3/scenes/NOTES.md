# scenes

Scene gotos from root and symbol timelines, next and previous scene
including the last scene, labels with and without a scene, and a label
used in two scenes. Our own code, written for this fixture.

## Document

Three scenes, 400 x 300 px, 12 fps, ActionScript 3 (strict). Root frames:
`Intro` 1-3, `Middle` 4-7, `Finale` 8-11.

| scene | frames (scene-relative) | buttons (frames 1 to the end of the scene) |
|---|---|---|
| `Intro` | 1: `stop()`, listeners; 2 (label `info`): trace; 3: trace | `infoBtn` (10,10) `gotoAndStop("info")`; `nextSceneBtn` (105,10) `nextScene()`; `toFinaleBtn` (200,10) `MovieClip(this.root).gotoAndStop(1, "Finale")` |
| `Middle` | 1, 2: trace; 3 (label `point`): `stop()`, listeners; 4: trace | `prevSceneBtn` (10,10) `prevScene()`; `relayBtn` (105,10) `relay.play()`; clips `navigator` (200,60) and `relay` (300,150) |
| `Finale` | 1: `stop()`, listeners; 2 (label `point`): `stop()`, trace; 3: trace; 4 (label `end`): `stop()`, trace | `backOneBtn` (10,10) `prevScene()`; `lastBtn` (105,10) `nextScene()`; `samePointBtn` (200,10) `gotoAndStop("point")`; `middlePointBtn` (295,10) `gotoAndStop(where, "Middle")` with `where` the `String` `"point"` |

Symbols: `Navigator` holds `homeBtn` (at 0,0, so 200,60 on the stage); its
frame 1 adds a listener that calls `MovieClip(root).gotoAndPlay(2,
"Intro")`. `Relay` stops on frame 1; its frame 3 script traces and calls
`MovieClip(root).gotoAndStop(1, "Finale")`. Both are placed in `Middle`
only, so the translation can turn their root gotos into absolute frames.

Each scene uses its own button symbol. Ruffle (both AVMs) keeps a button
across a backward goto when the target frame places the same symbol at the
same depth, with its old instance name and listeners; separate symbols keep
this fixture about scripts.

## Clicks (`input.txt`) and run

11 clicks, 25 frames.

## Expected trace and the AS3 rule behind each line

| # | line | rule |
|---|---|---|
| 1 | `intro 1` | `currentFrame` counts within the scene. |
| 2-3 | `to info`, `info, frame 2` | A label without a scene, unique on the timeline. |
| 4-7 | `next scene`, `middle 1`, `middle 2`, `middle point 3` | `nextScene()` goes to the next scene's frame 1 and plays, until `Middle`'s frame 3 stops. |
| 8-10 | `relay go`, `relay ends`, `finale 1` | A child clip plays; its frame 3 script sends the root to a scene with a number (from a symbol timeline). A goto in a frame script takes effect when the script ends, then the target frame's script runs. |
| 11-12 | `next scene from the last scene`, `finale point 2` | On the last scene `nextScene()` restarts the current scene and plays (Ruffle's AVM2; Ruffle's own test `movieclip_next_scene`, whose expected output comes from Flash Player, shows the same). Here the playhead is already on `Finale`'s frame 1, so its script does not run again; the next frame is frame 2, which stops. |
| 13-16 | `previous scene from finale`, `middle 1`, `middle 2`, `middle point 3` | `prevScene()` goes to the previous scene's frame 1 and plays. |
| 17-18 | `previous scene`, `intro 1` | The same from `Middle`; `Intro`'s frame 1 stops. |
| 19-20 | `to finale`, `finale 1` | A scene goto from a root listener, through `MovieClip(this.root)`. |
| 21-22 | `point in middle`, `middle point 3` | A label with a scene goes to that scene's copy of the label. Here the label is held in a `String` variable: the bare AS2 goto `gotoAndStop("Middle", where)` would add `Middle`'s scene bias (3) to the label's root frame (6) and land on `Finale`'s `point` (root frame 9, as the translation before this case did), so the translation goes through `_root`'s method form and `Runtime.rootFrame`. Arriving on frame 3 skips frames 1 and 2, but frame 3 registers `Middle`'s listeners itself, and the clips placed from frame 1 are created with their frame 1 scripts. |
| 23-28 | `home`, `info, frame 2`, `intro end`, `middle 1`, `middle 2`, `middle point 3` | A scene goto from a listener on a symbol timeline: root frame 2, playing through `Intro`'s end into `Middle`. |
| 29-31 | `relay go`, `relay ends`, `finale 1` | As 8-10. |
| 32-33 | `point in this scene`, `finale point 2` | A label in two scenes, without a scene: the current scene's copy (`Finale` frame 2). |

## `nextScene()` on the last scene

The translation first emitted nothing here (the design note's first rule,
"nothing otherwise"), and line 12 was missing. It now writes AS3's
behaviour, `gotoAndPlay(1)` in the current scene: `gotoAndPlay("Finale", 1)`
in AS2, which also leaves the frame script alone when the playhead is
already on that frame. The same holds for `prevScene()` on the first scene.

## Checks

- `crates/jazari-cli/tests/as3_golden.rs`: the translation's trace equals
  this file; the CLI test publishes and clicks through it with the binary.
- AS3 twin (Ruffle's AVM2): lines 1-32 agree. Line 33 differs: the twin
  goes to `Middle`'s `point` (root frame 6) and prints `middle point 3`.
  Ruffle keeps one label map per clip in which the first frame of a label
  wins (`core/src/display_object/movie_clip.rs`, `frame_label_to_number`
  and `scene_and_frame_labels`), and `goto_frame` looks labels up there
  even when a scene is given (it would even throw #2109 for
  `gotoAndStop("point", "Finale")`, since the first `point` is not in
  `Finale`). AS3 itself scopes labels by scene (`Scene.labels`,
  `currentLabels` lists the current scene's), so this file follows the
  translation's rule, the current scene's copy. This rests on the
  documentation, not on a Flash Player run (open question 12 of
  `docs/research/as3-to-as2.md`).
- Twin against the translation (`twin.py --compare`, after the
  `nextScene()` fix): every trace, click and tick line agrees up to the last
  click; only the line-33 case above differs (root frame 6 in the twin, 9 in
  the translation).
