# props

Display properties written and read back: `x`, `y`, `alpha`, `scaleX`,
`width`, `height`, `rotation`, `visible`, and the basic event object
(`type`, `target`, `currentTarget`). Our own code, written for this fixture.

## Document

One scene, 1 frame, ActionScript 3 (strict). Clip `box` (symbol `Box`, an
80 x 40 rectangle with its registration point at the top left) at
(100,100); button `fadeBtn` at (10,10). The frame script changes `box` and
traces with several arguments (AS3 joins them with spaces); a click on
`fadeBtn` changes the button through the event object and changes `box`
again.

## Clicks (`input.txt`) and run

1 click, 3 frames.

## Expected trace and the AS3 rule behind each line

| # | line | rule |
|---|---|---|
| 1 | `start 100 100 true 1 0 1` | The placed values: position from the matrix, visible, `alpha` 1 (not AS2's 100), rotation 0, `scaleX` 1 (not 100). |
| 2 | `moved 150.5 80` | Positions are kept in twips, so 150.5 reads back exactly; `y -= 20` reads and writes. |
| 3 | `alpha 0.328125` | `alpha` is stored in 8.8 fixed point: 0.33 × 256 = 84.48 is kept as 84, which reads 84 / 256. |
| 4 | `alpha 0.578125` | 0.328125 + 0.25 = 0.578125 = 148 / 256, exact. |
| 5 | `scale 1.5 120 40` | `scaleX` 1.5 reads 1.5; `width` follows the scale (80 × 1.5), `height` does not change. |
| 6 | `rotation -90` | Rotation reads back in (-180, 180]: 270 is -90. |
| 7 | `visible false` | |
| 8 | `click fadeBtn 0.5` | `e.type` is `click`; `e.target` and `e.currentTarget` are the button (a button has no children); `alpha` written through `currentTarget`. |
| 9 | `box true 160.5` | The listener shows `box` again and moves it 10 pixels; `x` keeps the half pixel. |

The translator renames the properties (`_x`, `_y`, `_visible`,
`_rotation`, `_width`, `_height`, `_name`) and scales `alpha` and `scaleX`
by 100 on write and read; AS2's `_alpha` uses the same 8.8 storage, so lines
3 and 4 come out the same.

## Checks

- `as3_golden.rs`: the translation's trace equals this file.
- AS3 twin (Ruffle's AVM2): the same 9 lines and the same root frames as the
  translation.
