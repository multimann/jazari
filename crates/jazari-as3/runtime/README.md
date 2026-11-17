# `jazari.as3.Runtime`

The ActionScript 2 class that translated ActionScript 3 frame scripts call
where AS2 cannot express what AS3 does. The design is in
`docs/research/as3-to-as2.md` (sections 2.4, 3.3 and 6.4); the class is
embedded in `jazari-as3` and published as a `__Packages` class module only
when a script uses it.

## Surface

| call | emitted for | what it does |
|---|---|---|
| `listen(owner, obj, type, fn, key)` | `obj.addEventListener(type, fn)` | adds `{owner, key, fn}` to `obj`'s list for `type`; installs the AS2 slot on first use |
| `unlisten(owner, obj, type, fn, key)` | `obj.removeEventListener(type, fn)` | removes the matching entry; deletes the slot when no type it serves has a listener left |
| `buttonMode(obj, b)` | `obj.buttonMode = b` | stores `b` and applies the hand cursor rule |
| `enabled(obj, b)` | `obj.enabled = b` | keeps AS3's value; sets AS2's `enabled` to it, except while `obj` has listeners (AS3 keeps calling them) |
| `isEnabled(obj)` | a read of `obj.enabled` | AS3's value (AS2's when the script never set it) |
| `rootFrame(f, start)` | a computed goto frame that may be a string, for `_root.gotoAnd…(f)` | `start + f` for a number or a string of decimal digits (sign and white space allowed, as AS3 reads it), the string itself (a label) otherwise |
| `num(v)` | a value stored into a `Number` variable or parameter that may be no number | AS3's ToNumber: a string read as AS3 reads it (white space around it, no octal, `0x` with a sign, `Infinity`; blank is 0), null 0, undefined NaN, an object's `valueOf()` or else its `toString()` |
| `str(v)` | a value stored into a `String` variable or parameter that may be no string | null and undefined give null, anything else `String(v)` (numbers with AS2's 15 significant digits) |
| `plus(a, b)` | `a + b` with a `String` variable or `null` on one side and no string that is never null on the other (`add` is an AS2 keyword) | AS3's `+`: a string on either side (after `valueOf()`, or `toString()` when that gives no primitive; a `Date` gives its `toString()`) joins them, anything else adds them as `num` reads them (null is 0) |
| `equals(a, b)` | `a == b` (`!equals` for `!=`) of a `String` variable with a number or a boolean | AS3's `==`: null equals undefined and nothing else, a string next to a number is read as `num` reads it, a boolean as 0 or 1, an object as its primitive, NaN equals nothing |
| `less(a, b)`, `greater(a, b)`, `lessEq(a, b)`, `greaterEq(a, b)` | `<`, `>`, `<=`, `>=` of two strings one of which may be `""` or null (`lt`, `gt`, `le` and `ge` are AS2 keywords) | AS3's comparison: two strings compared code unit by code unit (Flash Player 8 sorts `""` after every other string), anything else as numbers read by `num`; false when a side reads as NaN |
| `dispatch(obj, type)` | `obj.dispatchEvent(new MouseEvent(type))` (tier 2) | runs `obj`'s listeners of one type; also the body of every slot |

`owner` is the registering timeline (`this` of the frame script), `key` the
listener's declared name, or `null` for a function expression. Generated
calls use the fully qualified name; `import jazari.as3.Runtime;` with short
calls also works in both compilers (fixture `rt-import`).

## Rules (faithful to AS3)

- One ordered list per target and AS3 event type. A listener is found again
  by identity, or for a named listener by owner and key (AS2 re-creates a
  frame function each time its frame runs): it keeps its place and gets the
  new function.
- A dispatch runs a snapshot of the list as `fn.call(owner, evt)` with
  `evt = {type, target, currentTarget}`. A listener removed meanwhile still
  runs; one added meanwhile waits for the next event.
- Slots: `click` and `mouseUp` share `onRelease` (mouseUp first, each type a
  dispatch of its own); `mouseDown` is `onPress`; `rollOver`/`mouseOver`
  fill `onRollOver` and `onDragOver` (rollOver first); `mouseOut`/`rollOut`
  fill `onRollOut` and `onDragOut` (mouseOut first). These are AS3's
  orders (Ruffle's tests `focus_events_mouse_basic` and
  `focus_events_mouse_same_object`, whose expected output is recorded from
  Flash Player).
- Movie clips show the hand cursor only when `buttonMode && useHandCursor`.
  Buttons keep their own `useHandCursor`.
- A missing target, a function that does not exist yet and an unknown event
  type are ignored.
- `enabled`: AS3 calls the listeners of a disabled button or clip, AS2 no
  handler of a disabled one; so AS2's `enabled` stays on while the object
  has listeners, and goes back to the AS3 value when the last one is
  removed. A disabled button with listeners then shows its over and down
  states, which an AS3 one does not (the translator warns).

Stored on targets, hidden from `for..in` with `ASSetPropFlags`: `__jzL` (the
lists), `__jzBM` (buttonMode), `__jzUH` (AS3 useHandCursor), `__jzHW` (the
value last written to `useHandCursor`), `__jzEn` (AS3 enabled), the slot
functions (marked with `__jzSlot`), and a clip's `useHandCursor` and
`enabled`, which the runtime's writes turn into own properties.

## Known limits

- The translator leaves `useHandCursor` writes unchanged. A script that sets
  `useHandCursor = true` on a clip whose `buttonMode` is false shows the
  hand until the runtime next applies the rule; one that writes the very
  value the runtime wrote last is not noticed. A clip with `buttonMode` but
  no mouse listener shows no hand (AS2 shows it only on clips with handlers).
- `evt` has no methods (`stopPropagation`, `toString`); `target` is the
  listening object, not the innermost child.
- `plus` writes numbers in a joined string as AS2 does (15 significant
  digits). The operators' helpers read a movie clip's primitive through
  AVM1's `valueOf` and `toString` (a path such as `_level0.mc`), where AS3
  gives `[object MovieClip]`; an object whose `valueOf` and `toString`
  both give objects compares unequal and unordered (AS3 throws).
- `num` sums up to 15 digits exactly and scales them once by
  `Math.pow(10, k)`, as AS3 does with C's `pow`; with more digits AS3
  counts exactly and `num` may differ in the last bit. Beyond 10^22 the
  power is the player's own: Ruffle's equals AS3's, Flash Player 8's
  differs in the last bit for some exponents (`"2.5e-300"`, `"1e23"`), so
  the translator folds only strings every player reads alike. `str`
  writes numbers as AS2 does (`0.1 + 0.2` is `0.3`, AS3 writes
  `0.30000000000000004`).

## Flash 8 rules kept

No `const`, no `:void`, no AS2 keyword as a name (the member and local names
were checked against Flash 8's reserved and future reserved words), no
function declared inside a block, no `Boolean(x)`, no `new X().m()`, no
`int(<literal>)`; the slot functions capture no variables; static members
have no initialisers (Rascal accepts constants only). A digit test is
written `c > 47 && c < 58`: AVM1 compiles `c >= 48` as `!(c < 48)`, which
is true for NaN, and `charCodeAt` past the end of a string is NaN. Two
strings are ordered by their code units, never by AVM1's `<`, which in
Flash Player 8 sorts `""` after every other string (fixture
`rt-operands`).

## Evidence

`tools/oracle/fixtures/as3-runtime/` builds behaviour fixtures both ways
(jazari-cli with Ruffle, and Flash 8's compiler and player) and plays our SWF
in Flash Player 8 too; `RESULTS.md` there records the runs and the answers to
the spec's open questions on the class prologue, `DoInitAction` order,
`this` and the scene bias of computed gotos.
