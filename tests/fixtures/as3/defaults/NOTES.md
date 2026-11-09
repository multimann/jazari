# defaults

Typed frame variables and their AS3 defaults, `int` stores and `int()`,
`const`, `Boolean()`, `x == NaN`, `trace` with several arguments, and frame
variables on re-entry. Our own code, written for this fixture.

## Document

One scene, 3 frames, no buttons, ActionScript 3 (strict). Frame 1 runs once;
frames 2 and 3 loop until a counter reaches 3 (frame 3 calls
`gotoAndPlay(2)` as its last statement, or stops).

## Run

No clicks, 6 frames.

## Expected trace and the AS3 rule behind each line

| # | line | rule |
|---|---|---|
| 1 | `defaults 0 NaN null false null undefined null` | A typed variable without an initialiser starts at its type's default: `int` 0, `Number` NaN, `String` null, `Boolean` false, `Object` null, `*` undefined, `Array` null. `trace` joins its arguments with spaces. |
| 2 | `int division 3 -3` | A store to an `int` truncates toward zero: 7 / 2 is 3, -7 / 2 is -3. |
| 3 | `int stores 9` | Compound stores truncate too: 3 + 0.75 is 3, then 3 × 3. |
| 4 | `wrapped -1294967296 -2 12 1` | `int` wraps modulo 2^32: 3000000000 is -1294967296, `int(4294967297)` is 1; `int(-2.9)` is -2, `int("12")` is 12. |
| 5 | `limit 10` | `const` values. |
| 6 | `sum 5 4` | Each `trace` argument is evaluated on its own: `2 + 3` is 5, not `"2" + "3"`. |
| 7 | `booleans false true false true` | `Boolean(0)` is false, `Boolean("a")` is true (a non-empty string); `ratio == NaN` is false (NaN equals nothing), `isNaN(ratio)` true. |
| 8 | `pass 1 1` | Frame 2: `var count:int;` has no initialiser, so it does not reset when the frame runs again; `var visits:int = 0;` does. |
| 9-10 | `pass 2 1`, `pass 3 1` | Frame 3's `gotoAndPlay(2)` takes effect when its script ends; frame 2's script runs again in the same frame. |
| 11 | `done after 3 passes` | |

## `Boolean()` of a string literal

The translator writes `Boolean(x)` as `!!(x)`, which is right at run time
(Flash Player 7 and later take a non-empty string as true). For a string
literal, though, Rascal folds `!!("a")` at compile time with SWF 6 rules,
where a string is converted to a number: `"a"` gives NaN, so false
(`vendor/rascal/src/internal/as2/hir/constant_folder.rs`, `as_bool`). Line 7
came out as `booleans false false false true` until the translator decided
`Boolean(<string literal>)` itself: it now writes `true` for a non-empty
string and `false` for `""`. A variable holding `"a"` was never affected.

## Checks

- `as3_golden.rs`: the translation's trace equals this file.
- AS3 twin (Ruffle's AVM2): the same 11 lines, line 7 included. Compared
  with the translation, only line 7 differed before the fix; now all 11
  agree.
