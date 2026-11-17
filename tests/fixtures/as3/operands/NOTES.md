# operands

Operators whose operands AS2 reads differently from AS3: arithmetic,
bitwise, `+`, comparisons and equality with `String` variables, string
literals and `null`, compound stores, `++` on a `String` and a `Boolean`
variable, strings stored into an `int`, comparisons with NaN whose value is
used, and a sum stored into a `String`. Our own code, written for this
fixture.

## Document

One scene, 1 frame, no buttons, ActionScript 3 with strict mode off
(`AS3Strict` 0): strict mode rejects most of these typed operands
(`n - s` with `s:String`, `s == 0`), so the values are typed variables
holding the strings, `null` and NaN directly. The AS3 twin compiles it
with `--no-strict`.

## Run

No clicks, 2 frames.

## Expected trace and the AS3 rule behind each line

The variables: `blank` is `""`, `padded` `" 12 "`, `octal` `"012"`,
`word` `"abc"`, `none` a `String` left null; `n` is 4, `nan` NaN, `k` 3,
`on` true. AS3 reads `""` and null as 0, `" 12 "` as 12 and `"012"` as
12; AS2 reads them as `Number()` does: NaN, NaN, NaN and 10.

| # | line | rule |
|---|---|---|
| 1 | `arith 4 24 3 2 -12 -13 0 -1` | `n - blank`, `padded * 2`, `octal / 4`, `padded % 5`, `-padded`, `~octal`, `n * none`, `none - 1`: each operand read as AS3 reads numbers. |
| 2 | `literals 4 24 0 5 2.5` | The same with literals: `n - ""`, `"012" * 2`, `n * null`, `-"-5"`, `10 / " 4 "`. |
| 3 | `bitwise 4 13 6 24 1` | `padded & 7`, `octal \| 1`, `padded >> 1`, `padded << 1`, `none \| 1` (null is 0 in both here). |
| 4 | `plus 1 4 3 1 0 null! xnull abc1` | `+` adds null as 0 when no string is joined: `none + 1`, `none + n`, `k + none`, `none + on`, `none + none`; with a string it joins `"null"`: `none + "!"`, `"x" + none`, `word + 1`. |
| 5 | `compare true true false true false true true false true` | `blank < 1`, `padded > 5`, `octal < 12`, `none < 1`, `word < 1` (NaN: false), `blank < word`, `word > blank`, `blank >= word` (`""` sorts first), `k < 4`. |
| 6 | `equal true true true true false true true true true false` | `blank == 0`, `padded == 12`, `octal == 12`, `blank == false`, `none == 0` (null equals no number), `none == null`, `word == "abc"`, `"" == 0`, `n == "4"`, `n == undefined`. |
| 7 | `compound 10 0 1 5 12` | `a -= blank` (a = 10), `m *= none` (m = 2), `c += none` (c = 1), `label += 5` with `label` null (`null + 5` is 5, stored as `"5"`), `count += "2 "` with `count` an int of 1 (`"12 "`, stored as 12). |
| 8 | `update 101 true` | `digits++` with `digits` `"9"` stores `"10"` (so `digits + 1` is `"101"`); `flag++` on false stores true. |
| 9 | `int 12 12` | `var i:int = padded` and `int(octal)`. |
| 10 | `value false false false` | `var gate = nan < 1`, `nan > 1`, `nan < 1 && k > 1`: a comparison with NaN is false. |
| 11 | `left false -1 true` | `nan == nan` is false; `raw - 1` and `raw == 0` with an untyped `raw` of `""`. |
| 12 | `store 11 1` | `var joined:String = none + 1`: the sum is 1, stored as `"1"`, so `joined + 1` is `"11"` and `joined.length` 1. |
| 13 | `order false false false false true true true true` | `none < word`, `none > word`, `none <= word`, `none >= word`: a null `String` against `"abc"` reads as 0 against NaN, so all four are false (AS2's `<=` and `>=` give true there); `none <= blank`, `none >= none` (0 against 0), `blank <= word`, `word >= blank` (`""` sorts first). The four go through `Runtime.less` and its siblings: this line is what holds their unordered case. |

Before the translation knew these rules it traced, in Ruffle (Al-Jazari's
SWF 8 of the first 11 lines of this document, the AS3 twin's `--compare`
run; line 12 came with the rule for sums stored into a `String`, and a
null `String` plus 1 was NaN before):

```
arith NaN NaN 2.5 NaN NaN -11 NaN NaN
literals NaN 20 NaN 5 NaN
bitwise 0 11 0 0 1
plus NaN NaN NaN NaN NaN null! xnull abc1
compare undefined undefined true undefined undefined true true false true
equal false false false false false true true false true false
compound NaN NaN NaN NaN 0
update 11 1
int 0 10
value undefined undefined undefined
left true NaN false
```

In Flash Player 8 that translation would differ once more (not run there;
the facts of the runtime fixture `rt-operands`, its `S` lines): Flash
Player 8 sorts `""` after every other string, so `blank < word`,
`word > blank` and `blank >= word` give false, false and true there,
while Ruffle's AVM1 sorts `""` first, as AS3 does. The translation now
compares two strings with `Runtime.less` and its siblings, which compare
code units themselves.

## Checks

- `as3_golden.rs`: the translation's trace equals this file except line
  11, pinned as a known gap: NaN equal to NaN between two `Number`
  variables (true in AS2; numbers are never converted) and the untyped
  `raw` (left as it is) give `left true NaN false`.
- AS3 twin (Ruffle's AVM2, `--no-strict`): the same 13 lines (`--expect`);
  `--compare` finds the translation identical on every line but 11.
- Flash Player 8: the translated SWF, played through the host movie of
  `tools/oracle/fixtures/as3-runtime/build.py`, prints the same 13 lines
  as in Ruffle (`RESULTS.md` there; line 13 was added and played on
  2026-11-17).
- Line 13 fails `as3_golden` when `Runtime.less`, `greater`, `lessEq` or
  `greaterEq` gives AS2's reading of an unordered pair (`!== false`
  instead of `=== true`, `!== true` instead of `=== false`), one at a
  time.
