# typed-stores

Stores to variables typed `Number`, `String` and `Boolean`: AS3 converts
the stored value to the variable's type, AS2 stores it as it is.
Declarations with an initialiser, `=`, compound assignments, typed
parameters and a frame variable stored from a function; then a unary plus,
the value of `v++`, comparisons with NaN and undefined, and constant
strings stored into a `Boolean`. Our own code, written for this fixture.

## Document

One scene, 1 frame, no buttons, ActionScript 3 (strict). The values reach
the typed variables through `*` (an array element, a `*` variable or
parameter), as strict mode allows; a literal of another type would be a
compile error there (the translator's folding of literals is covered by
the rule cases `decl/typed_stores.txt` and `decl/typed_compound.txt`).

## Run

No clicks, 2 frames.

## Expected trace and the AS3 rule behind each line

Lines 1 to 20: `i`, then the value of `raw[i]` stored into a `Number`
(`var n:Number = v`), into a `String` (`s = v` after `var s:String;`,
shown in brackets, `<null>` for null) and into a `Boolean`.

| # | value | Number | String | Boolean | rule |
|---|---|---|---|---|---|
| 1 | `""` | 0 | `[]` | false | A blank string is 0. |
| 2 | `" 12 "` | 12 | `[ 12 ]` | true | White space around the digits is skipped. |
| 3 | `" 010"` | 10 | `[ 010]` | true | No octal: a leading zero is a decimal digit. |
| 4 | `"0x1A"` | 26 | `[0x1A]` | true | `0x` reads hexadecimal. |
| 5 | `"-0x10"` | -16 | `[-0x10]` | true | A sign before `0x` is allowed. |
| 6 | `"+1.5e3"` | 1500 | `[+1.5e3]` | true | Sign, point and exponent. |
| 7 | `".5"` | 0.5 | `[.5]` | true | |
| 8 | `"5."` | 5 | `[5.]` | true | |
| 9 | `"-Infinity"` | -Infinity | `[-Infinity]` | true | |
| 10 | `"abc"` | NaN | `[abc]` | true | Not a number. Any non-empty string is true. |
| 11 | `"12abc"` | NaN | `[12abc]` | true | Trailing garbage gives NaN. |
| 12 | `"0x"` | NaN | `[0x]` | true | No hexadecimal digit. |
| 13 | `null` | 0 | `<null>` | false | null is 0 in a Number and stays null in a String. |
| 14 | `undefined` | NaN | `<null>` | false | undefined becomes null in a String. |
| 15 | `NaN` | NaN | `[NaN]` | false | |
| 16 | `true` | 1 | `[true]` | true | |
| 17 | `false` | 0 | `[false]` | false | |
| 18 | `[7]` | 7 | `[7]` | true | An object gives its `valueOf()`, here itself, so its `toString()`, `"7"`. |
| 19 | `"0"` | 0 | `[0]` | true | |
| 20 | `0.25` | 0.25 | `[0.25]` | true | |

| # | line | rule |
|---|---|---|
| 21 | `params 12 true false` | Arguments are converted to the parameter types: `" 12 "` to 12, `true` to `"true"`, `""` to false. |
| 22 | `params 0 <null> false` | null to each. |
| 23 | `compound 14 15 n3 true` | `total += five` with `five = "5"` is `1 + "5"`, `"15"`, stored as 15; `-= 1` gives 14 (so `total + 1` is 15, not `"141"`); `word += 3` is `"n3"`; `on = five` is true. |
| 24 | `from a function 25 50` | A store to the frame variable `total` from a function: `"  2.5e1  "` is 25. |
| 25 | `plus 6 6 6 7` | A unary plus converts to a number (`+pv` with `pv = "5"` is 5), and so does the value of `pv++` (the old value, 5); `pv` is then 6. Flash 8 and Rascal compile a unary plus to nothing and keep the old value of `pv++` as it was, so the translation traced `plus 51 51 6 7` before it converted them. |
| 26 | `compare false false false 0 true false` | A comparison with NaN or undefined is false, `<=` and `>=` included, also in an `if` (`gate` stays 0). AVM1's `<` gives undefined there, and `a <= b`, compiled as `!(a > b)`, true: the translation traced `compare undefined true true 2 true true` before it wrote them NaN-safe. |
| 27 | `constants true true false true true` | Any non-empty string is true, also a constant one: `"a" + "b"`, `"0" + ""`, `!"x"`, `Boolean("n" + 1)` and `!("" + "")`. Flash 8 and Rascal fold `!` of a constant string with SWF 6 rules (a string that is no number is false), so the translation traced `constants false false true false true` before it decided them itself. |

Plain AS2 differs on almost every line: it stores `""`, `" 12 "`, null,
undefined and the strings as they are (line 1 traced `0  [] ` and line 23
`compound 14 15 n3 5` before the translation converted stores).

## Checks

- `as3_golden.rs`: the translation's trace equals this file.
- AS3 twin (Ruffle's AVM2): the same 27 lines; `twin.py --compare` gives
  the same trace for the translation.
