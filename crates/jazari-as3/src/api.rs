//! What the translator knows about the ActionScript 3 and ActionScript 2
//! vocabularies: display object members, event types, global functions and
//! classes, and the AS2 reserved words.
//!
//! Each entry says what the translation does with the name: keep it,
//! rename it, scale it, hand it to a rule, or report it with its tier
//! (sections 1.3 and 2 of `docs/research/as3-to-as2.md`).

use crate::diag::Tier;

/// Flash 8's reserved and future reserved words (checked in Flash 8 by the
/// runtime's oracle run). None may be a name in the generated AS2.
pub const AS2_RESERVED: &[&str] = &[
    "add",
    "and",
    "break",
    "case",
    "catch",
    "class",
    "continue",
    "default",
    "delete",
    "do",
    "dynamic",
    "else",
    "eq",
    "extends",
    "false",
    "finally",
    "for",
    "function",
    "ge",
    "get",
    "gt",
    "if",
    "ifFrameLoaded",
    "implements",
    "import",
    "in",
    "instanceof",
    "interface",
    "intrinsic",
    "le",
    "lt",
    "ne",
    "new",
    "not",
    "null",
    "on",
    "onClipEvent",
    "or",
    "private",
    "public",
    "return",
    "set",
    "static",
    "super",
    "switch",
    "tellTarget",
    "this",
    "throw",
    "true",
    "try",
    "typeof",
    "var",
    "void",
    "while",
    "with",
    "abstract",
    "boolean",
    "byte",
    "char",
    "const",
    "debugger",
    "double",
    "enum",
    "export",
    "final",
    "float",
    "goto",
    "int",
    "long",
    "native",
    "package",
    "protected",
    "short",
    "synchronized",
    "throws",
    "transient",
    "volatile",
];

/// The prefix of every name the translator invents; AS3 names may not use
/// it.
pub const RESERVED_PREFIX: &str = "__jz";

/// The runtime class, as generated calls name it.
pub const RUNTIME: &str = "jazari.as3.Runtime";

/// Whether `name` is an AS2 reserved word.
pub fn is_as2_reserved(name: &str) -> bool {
    AS2_RESERVED.contains(&name)
}

/// The AS2 event handlers of movie clips and buttons. AS2 calls a
/// function stored under one of these names on a clip by itself (a frame
/// function `onMouseDown` runs on every mouse press, `onPress` turns the
/// timeline into a button), where AS3 knows no such names.
const AS2_HANDLERS: &[&str] = &[
    "onData",
    "onDragOut",
    "onDragOver",
    "onEnterFrame",
    "onKeyDown",
    "onKeyUp",
    "onKillFocus",
    "onLoad",
    "onMouseDown",
    "onMouseMove",
    "onMouseUp",
    "onPress",
    "onRelease",
    "onReleaseOutside",
    "onRollOut",
    "onRollOver",
    "onSetFocus",
    "onUnload",
];

/// The AS2 properties of movie clips and buttons, and the names AVM1
/// resolves by itself, all written with a leading `_`. A frame variable of
/// such a name would set the property (`var _x` moves the timeline).
const AS2_PROPERTIES: &[&str] = &[
    "_alpha",
    "_currentframe",
    "_droptarget",
    "_focusrect",
    "_framesloaded",
    "_global",
    "_height",
    "_highquality",
    "_lockroot",
    "_name",
    "_parent",
    "_quality",
    "_root",
    "_rotation",
    "_soundbuftime",
    "_target",
    "_totalframes",
    "_url",
    "_visible",
    "_width",
    "_x",
    "_xmouse",
    "_xscale",
    "_y",
    "_ymouse",
    "_yscale",
];

/// Whether `name` means something to an AS2 timeline by itself: an event
/// handler slot, a clip property, or `_root`, `_global`, `_levelN`.
pub fn is_as2_timeline_name(name: &str) -> bool {
    AS2_HANDLERS.contains(&name)
        || AS2_PROPERTIES.contains(&name)
        || name
            .strip_prefix("_level")
            .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

/// The AS2 spelling of an AS3 identifier: names that are AS2 reserved
/// words get the reserved prefix (`and` becomes `__jz_and`), and so do the
/// names an AS2 timeline acts on by itself (`onPress`, `_x`), at the
/// declaration, at every use and as members, so that they keep their AS3
/// meaning (a plain function or variable).
pub fn as2_name(name: &str) -> Option<String> {
    (is_as2_reserved(name) || is_as2_timeline_name(name))
        .then(|| format!("{RESERVED_PREFIX}_{name}"))
}

/// The global functions that Rascal (like Flash) compiles to dedicated
/// actions when called by a bare name, whatever the script declares; the
/// match ignores case.
const AS2_SPECIAL_FUNCTIONS: &[&str] = &[
    "call",
    "chr",
    "duplicatemovieclip",
    "eval",
    "fscommand",
    "getproperty",
    "gettimer",
    "geturl",
    "getversion",
    "gotoandplay",
    "gotoandstop",
    "int",
    "length",
    "loadmovie",
    "loadmovienum",
    "loadvariables",
    "loadvariablesnum",
    "mbchr",
    "mblength",
    "mbord",
    "mbsubstring",
    "nextframe",
    "nextscene",
    "number",
    "ord",
    "play",
    "prevframe",
    "prevscene",
    "print",
    "printasbitmap",
    "printasbitmapnum",
    "printnum",
    "random",
    "removemovieclip",
    "setproperty",
    "startdrag",
    "stop",
    "stopallsounds",
    "stopdrag",
    "string",
    "substring",
    "targetpath",
    "togglehighquality",
    "trace",
    "unloadmovie",
    "unloadmovienum",
];

/// Whether a bare call of `name` compiles to one of AS2's dedicated
/// actions (`random(n)`, `length(s)` …) instead of calling a function of
/// that name.
pub fn is_as2_special(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    AS2_SPECIAL_FUNCTIONS.contains(&lower.as_str())
}

/// The AS2 spelling of a local name (a parameter, or a variable or
/// function declared inside a function): reserved words, and the names of
/// AS2's dedicated actions, get the reserved prefix. Locals are never
/// reached as members, so the rename is safe.
pub fn as2_local_name(name: &str) -> Option<String> {
    (is_as2_reserved(name) || is_as2_special(name)).then(|| format!("{RESERVED_PREFIX}_{name}"))
}

/// What a member of a display object becomes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Member {
    /// Renamed, same value (`x` is `_x`).
    Rename(&'static str),
    /// Renamed and scaled by 100 (`alpha` is `_alpha / 100`).
    Scaled(&'static str),
    /// Read-only and renamed (`mouseX` is `_xmouse`).
    ReadOnly(&'static str),
    /// `currentFrame`: `_currentframe`, counted within the scene on the
    /// root.
    CurrentFrame,
    /// `buttonMode`: through the runtime.
    ButtonMode,
    /// `mouseChildren`: dropped.
    MouseChildren,
    /// `enabled`: through the runtime. AS3 keeps calling the listeners of
    /// a disabled object, AS2 calls no handler of a disabled one.
    Enabled,
    /// `root`: `_root`.
    Root,
    /// `parent`: `_parent`.
    Parent,
    /// A timeline method (stop, play, the gotos).
    Nav(Nav),
    /// `addEventListener`.
    Listen,
    /// `removeEventListener`.
    Unlisten,
    /// The same name in AS2 (`useHandCursor`, `tabIndex` …).
    Same,
    /// Not translated.
    Unsupported(Tier),
}

/// The timeline methods.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Nav {
    /// `stop()`.
    Stop,
    /// `play()`.
    Play,
    /// `gotoAndStop(frame, scene)`.
    GotoAndStop,
    /// `gotoAndPlay(frame, scene)`.
    GotoAndPlay,
    /// `nextFrame()`.
    NextFrame,
    /// `prevFrame()`.
    PrevFrame,
    /// `nextScene()`.
    NextScene,
    /// `prevScene()`.
    PrevScene,
}

impl Nav {
    /// Whether the method moves the playhead.
    pub fn is_goto(self) -> bool {
        !matches!(self, Nav::Stop | Nav::Play)
    }
}

/// What `name` is as a member of a display object (or as a bare name on a
/// timeline), when the translator knows it.
pub fn display_member(name: &str) -> Option<Member> {
    use Member::*;
    Some(match name {
        "x" => Rename("_x"),
        "y" => Rename("_y"),
        "rotation" => Rename("_rotation"),
        "width" => Rename("_width"),
        "height" => Rename("_height"),
        "visible" => Rename("_visible"),
        "name" => Rename("_name"),
        "totalFrames" => ReadOnly("_totalframes"),
        "framesLoaded" => ReadOnly("_framesloaded"),
        "focusRect" => Rename("_focusrect"),
        "mouseX" => ReadOnly("_xmouse"),
        "mouseY" => ReadOnly("_ymouse"),
        "alpha" => Scaled("_alpha"),
        "scaleX" => Scaled("_xscale"),
        "scaleY" => Scaled("_yscale"),
        "currentFrame" => CurrentFrame,
        "buttonMode" => ButtonMode,
        "mouseChildren" => MouseChildren,
        "root" => Root,
        "parent" => Parent,
        "stop" => Nav(self::Nav::Stop),
        "play" => Nav(self::Nav::Play),
        "gotoAndStop" => Nav(self::Nav::GotoAndStop),
        "gotoAndPlay" => Nav(self::Nav::GotoAndPlay),
        "nextFrame" => Nav(self::Nav::NextFrame),
        "prevFrame" => Nav(self::Nav::PrevFrame),
        "nextScene" => Nav(self::Nav::NextScene),
        "prevScene" => Nav(self::Nav::PrevScene),
        "addEventListener" => Listen,
        "removeEventListener" => Unlisten,
        "enabled" => Enabled,
        "useHandCursor" | "tabEnabled" | "tabIndex" | "tabChildren" | "cacheAsBitmap"
        | "blendMode" | "opaqueBackground" | "hitArea" | "trackAsMenu" => Same,
        "currentLabel" | "currentFrameLabel" | "currentScene" | "scenes" | "currentLabels"
        | "mouseEnabled" | "stage" | "text" | "htmlText" | "textColor" | "dropTarget"
        | "hitTestObject" | "hitTestPoint" | "startDrag" | "stopDrag" | "dispatchEvent"
        | "hasEventListener" | "willTrigger" | "appendText" | "setTextFormat"
        | "defaultTextFormat" | "scrollV" | "maxScrollV" | "restrict" | "maxChars"
        | "selectable" | "border" | "background" | "autoSize" | "wordWrap" | "multiline" => {
            Unsupported(Tier::Two)
        }
        "filters"
        | "transform"
        | "soundTransform"
        | "doubleClickEnabled"
        | "mask"
        | "scrollRect"
        | "scale9Grid"
        | "localToGlobal"
        | "globalToLocal"
        | "getBounds"
        | "getRect"
        | "accessibilityProperties"
        | "contextMenu" => Unsupported(Tier::Three),
        "addChild"
        | "addChildAt"
        | "removeChild"
        | "removeChildAt"
        | "removeChildren"
        | "getChildAt"
        | "getChildByName"
        | "getChildIndex"
        | "setChildIndex"
        | "swapChildren"
        | "swapChildrenAt"
        | "contains"
        | "numChildren"
        | "graphics"
        | "loaderInfo"
        | "addFrameScript"
        | "upState"
        | "overState"
        | "downState"
        | "hitTestState"
        | "cacheAsBitmapMatrix" => Unsupported(Tier::Out),
        "z" | "rotationX" | "rotationY" | "rotationZ" | "scaleZ" | "transformationPoint" => {
            Unsupported(Tier::Player(10))
        }
        _ => return None,
    })
}

/// A mouse or other event type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EventType {
    /// The AS3 event string (`"click"`).
    pub name: &'static str,
    /// The AS3 constant (`MouseEvent.CLICK`).
    pub constant: &'static str,
    /// `None` when translated; otherwise the tier that will.
    pub tier: Option<Tier>,
}

const EVENTS: &[(&str, &str, &str, Option<Tier>)] = &[
    ("MouseEvent", "CLICK", "click", None),
    ("MouseEvent", "MOUSE_DOWN", "mouseDown", None),
    ("MouseEvent", "MOUSE_UP", "mouseUp", None),
    ("MouseEvent", "MOUSE_OVER", "mouseOver", None),
    ("MouseEvent", "MOUSE_OUT", "mouseOut", None),
    ("MouseEvent", "ROLL_OVER", "rollOver", None),
    ("MouseEvent", "ROLL_OUT", "rollOut", None),
    (
        "MouseEvent",
        "DOUBLE_CLICK",
        "doubleClick",
        Some(Tier::Three),
    ),
    ("MouseEvent", "MOUSE_WHEEL", "mouseWheel", Some(Tier::Three)),
    ("MouseEvent", "MOUSE_MOVE", "mouseMove", Some(Tier::Three)),
    (
        "MouseEvent",
        "RIGHT_CLICK",
        "rightClick",
        Some(Tier::Player(11)),
    ),
    (
        "MouseEvent",
        "RIGHT_MOUSE_DOWN",
        "rightMouseDown",
        Some(Tier::Player(11)),
    ),
    (
        "MouseEvent",
        "RIGHT_MOUSE_UP",
        "rightMouseUp",
        Some(Tier::Player(11)),
    ),
    (
        "MouseEvent",
        "MIDDLE_CLICK",
        "middleClick",
        Some(Tier::Player(11)),
    ),
    ("Event", "ENTER_FRAME", "enterFrame", Some(Tier::Two)),
    ("Event", "EXIT_FRAME", "exitFrame", Some(Tier::Player(10))),
    (
        "Event",
        "FRAME_CONSTRUCTED",
        "frameConstructed",
        Some(Tier::Player(10)),
    ),
    ("Event", "ADDED_TO_STAGE", "addedToStage", Some(Tier::Out)),
    (
        "Event",
        "REMOVED_FROM_STAGE",
        "removedFromStage",
        Some(Tier::Out),
    ),
    ("Event", "ADDED", "added", Some(Tier::Out)),
    ("Event", "REMOVED", "removed", Some(Tier::Out)),
    ("Event", "COMPLETE", "complete", Some(Tier::Three)),
    ("Event", "CHANGE", "change", Some(Tier::Two)),
    ("Event", "RESIZE", "resize", Some(Tier::Two)),
    (
        "Event",
        "SOUND_COMPLETE",
        "soundComplete",
        Some(Tier::Three),
    ),
    ("KeyboardEvent", "KEY_DOWN", "keyDown", Some(Tier::Two)),
    ("KeyboardEvent", "KEY_UP", "keyUp", Some(Tier::Two)),
    ("TimerEvent", "TIMER", "timer", Some(Tier::Two)),
    (
        "TimerEvent",
        "TIMER_COMPLETE",
        "timerComplete",
        Some(Tier::Two),
    ),
    ("FocusEvent", "FOCUS_IN", "focusIn", Some(Tier::Three)),
    ("FocusEvent", "FOCUS_OUT", "focusOut", Some(Tier::Three)),
    ("TextEvent", "TEXT_INPUT", "textInput", Some(Tier::Three)),
    ("TextEvent", "LINK", "link", Some(Tier::Three)),
];

/// The event type of the constant `class.constant`.
pub fn event_constant(class: &str, constant: &str) -> Option<EventType> {
    EVENTS
        .iter()
        .find(|(c, k, _, _)| *c == class && *k == constant)
        .map(|&(_, constant, name, tier)| EventType {
            name,
            constant,
            tier,
        })
}

/// The event type spelled `name` in a string (`"click"`).
pub fn event_name(name: &str) -> Option<EventType> {
    EVENTS
        .iter()
        .find(|(_, _, n, _)| *n == name)
        .map(|&(_, constant, name, tier)| EventType {
            name,
            constant,
            tier,
        })
}

/// Whether `class` is one of the event classes whose constants are event
/// types.
pub fn is_event_class(class: &str) -> bool {
    matches!(
        class,
        "MouseEvent" | "Event" | "KeyboardEvent" | "TimerEvent" | "FocusEvent" | "TextEvent"
    )
}

/// What a global name (a bare name nothing in the script declares) is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Global {
    /// A function or value with the same meaning in AS2 (`isNaN`, `Math`,
    /// `NaN` …).
    Same,
    /// A class whose instances and static members are the same in AS2
    /// (`Array`, `Object`, `Date`, `Error` …).
    SameClass,
    /// A display class: `MovieClip(x)` and `x as MovieClip` are casts.
    DisplayClass,
    /// An event class (its constants are event types).
    EventClass,
    /// A function or class with a rule of its own (`trace`, `int`,
    /// `Boolean`, `navigateToURL`, `URLRequest`, `SoundMixer`).
    Rule,
    /// Not translated.
    Unsupported(Tier),
}

/// What the global `name` is, when the translator knows it.
pub fn global(name: &str) -> Option<Global> {
    use Global::*;
    Some(match name {
        "isNaN" | "isFinite" | "parseFloat" | "escape" | "unescape" | "Math" | "NaN"
        | "Infinity" | "undefined" => Same,
        "Array" | "Object" | "Date" | "Error" | "Function" => SameClass,
        "MovieClip"
        | "SimpleButton"
        | "Sprite"
        | "DisplayObject"
        | "DisplayObjectContainer"
        | "InteractiveObject"
        | "TextField" => DisplayClass,
        "MouseEvent" | "Event" | "KeyboardEvent" | "TimerEvent" | "FocusEvent" | "TextEvent" => {
            EventClass
        }
        "trace" | "int" | "Boolean" | "navigateToURL" | "URLRequest" | "SoundMixer" => Rule,
        "String" | "Number" | "parseInt" | "uint" | "getTimer" | "setTimeout" | "setInterval"
        | "clearTimeout" | "clearInterval" | "Timer" | "Keyboard" | "Mouse" | "Stage"
        | "TextFormat" | "TextFieldAutoSize" | "TextFieldType" => Unsupported(Tier::Two),
        "sendToURL" | "fscommand" | "encodeURI" | "encodeURIComponent" | "decodeURI"
        | "decodeURIComponent" | "Sound" | "SoundChannel" | "SoundTransform" | "Loader"
        | "URLLoader" | "URLVariables" | "URLRequestMethod" | "SharedObject" | "Point"
        | "Rectangle" | "Matrix" | "ColorTransform" | "Transform" | "Tween"
        | "TransitionManager" | "BlurFilter" | "GlowFilter" | "DropShadowFilter"
        | "BevelFilter" | "ColorMatrixFilter" | "ExternalInterface" | "Capabilities" | "System"
        | "Security" | "StageDisplayState" | "StageScaleMode" | "StageAlign" | "Video"
        | "NetConnection" | "NetStream" | "Camera" | "Microphone" | "ContextMenu"
        | "ContextMenuItem" | "Bitmap" | "BitmapData" | "Shape" | "Graphics" | "Font"
        | "StyleSheet" => Unsupported(Tier::Three),
        "Dictionary"
        | "RegExp"
        | "ByteArray"
        | "Vector"
        | "XML"
        | "XMLList"
        | "Proxy"
        | "Namespace"
        | "QName"
        | "getDefinitionByName"
        | "getQualifiedClassName"
        | "getQualifiedSuperclassName"
        | "describeType"
        | "ApplicationDomain"
        | "LoaderInfo"
        | "Class"
        | "EventDispatcher"
        | "IEventDispatcher"
        | "Scene"
        | "FrameLabel" => Unsupported(Tier::Out),
        "JSON" => Unsupported(Tier::Player(11)),
        _ => return None,
    })
}

/// Whether a type annotation names a display class, so that variables of
/// that type are display objects whose members are renamed.
pub fn is_display_type(name: &str) -> bool {
    global(name) == Some(Global::DisplayClass)
}

/// Methods of AS3 arrays that Flash Player 8 lacks (tier 2 helpers).
pub fn is_array_only_method(name: &str) -> bool {
    matches!(
        name,
        "forEach" | "map" | "filter" | "some" | "every" | "indexOf" | "lastIndexOf"
    )
}

/// Methods every AS3 receiver may have that Flash Player 8 lacks, whatever
/// the receiver (no AS2 class has them).
pub fn is_unknown_everywhere_method(name: &str) -> bool {
    matches!(
        name,
        "forEach"
            | "map"
            | "filter"
            | "some"
            | "every"
            | "toFixed"
            | "toPrecision"
            | "toExponential"
    )
}

/// String methods of AS3 that take regular expressions and are missing in
/// Flash Player 8.
pub fn is_regex_string_method(name: &str) -> bool {
    matches!(name, "replace" | "match" | "search")
}

/// Accessor properties of AS3 `Date` that AS2 has only as methods.
pub fn is_date_accessor(name: &str) -> bool {
    matches!(
        name,
        "fullYear"
            | "month"
            | "date"
            | "day"
            | "hours"
            | "minutes"
            | "seconds"
            | "milliseconds"
            | "time"
            | "timezoneOffset"
            | "fullYearUTC"
            | "monthUTC"
            | "dateUTC"
            | "dayUTC"
            | "hoursUTC"
            | "minutesUTC"
            | "secondsUTC"
            | "millisecondsUTC"
    )
}

/// Members of an event object: what the runtime object has, what tier 2
/// adds, and the methods nobody translates yet.
pub fn event_member(name: &str) -> Option<Option<Tier>> {
    Some(match name {
        "type" | "target" | "currentTarget" => None,
        "stageX" | "stageY" | "localX" | "localY" | "shiftKey" | "ctrlKey" | "altKey"
        | "buttonDown" | "keyCode" | "charCode" | "delta" | "relatedObject" => Some(Tier::Two),
        "stopPropagation"
        | "stopImmediatePropagation"
        | "preventDefault"
        | "isDefaultPrevented"
        | "clone"
        | "formatToString"
        | "eventPhase"
        | "bubbles"
        | "cancelable"
        | "updateAfterEvent" => Some(Tier::Three),
        _ => return None,
    })
}

/// The AS3 default value of a variable of type `ty` (the annotation's last
/// segment; `None` for `*`), as AS2 text, or `None` for `undefined`.
pub fn default_value(ty: Option<&str>) -> Option<&'static str> {
    match ty? {
        "int" | "uint" => Some("0"),
        "Number" => Some("NaN"),
        "Boolean" => Some("false"),
        _ => Some("null"),
    }
}

/// ECMAScript ToInt32 of a number, as AS3's `int()` and `| 0` compute it.
pub fn to_int32(value: f64) -> i32 {
    if !value.is_finite() {
        return 0;
    }
    let truncated = value.trunc();
    let modulo = truncated.rem_euclid(4_294_967_296.0);
    if modulo >= 2_147_483_648.0 {
        (modulo - 4_294_967_296.0) as i32
    } else {
        modulo as i32
    }
}

/// Whether `c` is white space around a number to AS3 (avmplus's list, which
/// leaves out U+00A0).
fn as3_space(c: char) -> bool {
    matches!(
        c,
        ' ' | '\t'..='\r' | '\u{2000}'..='\u{200b}' | '\u{2028}' | '\u{2029}' | '\u{205f}' | '\u{3000}'
    )
}

/// AS3's `Number(s)` of a string literal stored into a `Number`, when
/// `jazari.as3.Runtime.num` gives the same value at run time in every
/// player, so that the translator may fold it ([`read_number`]): `None`
/// for more than 15 digits, or a power of ten beyond 10^22 (`"1e-24"`,
/// `"1.5e23"`), which each player computes with its own `Math.pow`.
pub fn string_to_number_folded(s: &str) -> Option<f64> {
    let (value, everywhere) = read_number(s);
    everywhere.then_some(value)
}

/// AS3's `Number(s)` of a string: white space around it, a sign, decimal
/// digits with a point and an exponent, `Infinity`, or `0x` and
/// hexadecimal digits; blank is 0, anything else NaN. Read from Ruffle's
/// AVM2 (`string_to_f64`, then `string_to_int` for hexadecimal), and
/// checked with the AS3 twin. The value is not the nearest double in
/// general: with 15 digits or fewer they are summed as an integer and
/// scaled once by a power of ten from C's `pow` (Ruffle's `powi` is `pow`
/// on Windows), which is inexact beyond 10^22 (`"1e-24"` is not the
/// literal `1e-24`); with more, the digits are counted exactly.
/// `jazari.as3.Runtime.num` reads a string the same way at run time, with
/// the player's `Math.pow` (C's `pow` in Ruffle; Flash Player 8's differs
/// in the last bit for some exponents beyond 10^22), and sums more than
/// 15 digits as a double. The flag says whether every player's
/// `Runtime.num` gives this value.
fn read_number(s: &str) -> (f64, bool) {
    let s = s.trim_start_matches(as3_space);
    if s.is_empty() {
        return (0.0, true);
    }
    let (negative, body) = match s.as_bytes()[0] {
        b'-' => (true, &s[1..]),
        b'+' => (false, &s[1..]),
        _ => (false, s),
    };
    let signed = |v: f64| if negative { -v } else { v };
    let ends = |rest: &str| {
        let rest = rest.trim_start_matches(as3_space);
        rest.is_empty() || rest.starts_with('\0')
    };
    if let Some(hex) = body.strip_prefix("0x").or_else(|| body.strip_prefix("0X")) {
        let end = hex
            .find(|c: char| !c.is_ascii_hexdigit())
            .unwrap_or(hex.len());
        if end == 0 || !ends(&hex[end..]) {
            return (f64::NAN, true);
        }
        let value = hex[..end]
            .chars()
            .filter_map(|c| c.to_digit(16))
            .fold(0.0, |v, d| v * 16.0 + f64::from(d));
        return (signed(value), true);
    }
    let bytes = body.as_bytes();
    let mut i = 0;
    let digits = |i: &mut usize| {
        let start = *i;
        while *i < bytes.len() && bytes[*i].is_ascii_digit() {
            *i += 1;
        }
        *i - start
    };
    let mut count = digits(&mut i);
    if bytes.get(i) == Some(&b'.') {
        i += 1;
        count += digits(&mut i);
    }
    if count == 0 {
        let rest = body[i..].trim_start_matches(as3_space);
        let value = match rest.strip_prefix("Infinity") {
            Some(after) if after.is_empty() || after.starts_with(as3_space) => {
                signed(f64::INFINITY)
            }
            _ => f64::NAN,
        };
        return (value, true);
    }
    let mantissa = &body[..i];
    let mut exponent: i32 = 0;
    if matches!(bytes.get(i), Some(b'e' | b'E')) {
        i += 1;
        let down = bytes.get(i) == Some(&b'-');
        if matches!(bytes.get(i), Some(b'-' | b'+')) {
            i += 1;
            if down && i == bytes.len() {
                return (f64::NAN, true);
            }
        }
        while let Some(d) = bytes.get(i).filter(|b| b.is_ascii_digit()) {
            exponent = exponent.wrapping_mul(10).wrapping_add(i32::from(d - b'0'));
            i += 1;
        }
        if down {
            exponent = exponent.wrapping_neg();
        }
    }
    if !ends(&body[i..]) {
        return (f64::NAN, true);
    }
    let (whole, fraction) = mantissa.split_once('.').unwrap_or((mantissa, ""));
    let all = format!("{whole}{fraction}");
    let mut exponent = exponent.saturating_sub(fraction.len() as i32);
    let everywhere = count <= 15 && (-22..=22).contains(&exponent);
    let mut value = if count > 15 {
        // The digits as an exact integer, times a positive power of ten,
        // rounded once.
        let scaled = if exponent > 0 {
            format!("{all}e{exponent}")
        } else {
            all
        };
        scaled.parse::<f64>().unwrap_or(f64::NAN)
    } else {
        let sum = all.bytes().fold(0.0, |v, d| v * 10.0 + f64::from(d - b'0'));
        if exponent > 0 {
            sum * pow10(exponent)
        } else {
            sum
        }
    };
    if exponent < 0 {
        if exponent < -307 {
            value /= pow10(-(exponent + 307));
            exponent = -307;
        }
        value /= pow10(-exponent);
    }
    (signed(value), everywhere)
}

/// 10 to the power `n`, as C's `pow` gives it (exact up to 10^22).
fn pow10(n: i32) -> f64 {
    10f64.powf(f64::from(n))
}

/// AS3's `String(n)` of a number, as Ruffle's AVM2 writes it: plain
/// digits from 1e-6 up to 1e21, the shortest that read back the same,
/// and an exponent outside (`1e+21`, `1.5e-7`). From 1e21 up the digits
/// are cut to 15 significant ones (`1.23456789012345e+29`), as Flash does.
pub fn number_to_string(n: f64) -> String {
    if n.is_nan() {
        return "NaN".to_owned();
    }
    if n.is_infinite() {
        return if n > 0.0 { "Infinity" } else { "-Infinity" }.to_owned();
    }
    if n == 0.0 {
        return "0".to_owned();
    }
    let sign = if n < 0.0 { "-" } else { "" };
    let n = n.abs();
    if (0.000_001..1e21).contains(&n) {
        return format!("{sign}{n}");
    }
    let sci = format!("{n:e}");
    let (mantissa, exponent) = sci.split_once('e').unwrap_or((&sci, "0"));
    let exponent: i32 = exponent.parse().unwrap_or(0);
    let mut mantissa = mantissa.to_owned();
    if exponent > 0 {
        // Two values next to the largest double, which Flash writes so.
        if [0x7fe0_0000_0000_0000, 0x7fd0_0000_0000_0000].contains(&n.to_bits()) {
            return format!("{sign}1e+308");
        }
        mantissa.truncate(16);
    }
    let exp_sign = if exponent < 0 { "-" } else { "+" };
    format!("{sign}{mantissa}e{exp_sign}{}", exponent.abs())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strings_read_as_as3_numbers() {
        let cases: &[(&str, f64)] = &[
            ("", 0.0),
            ("  \t", 0.0),
            (" 12 ", 12.0),
            (" 010", 10.0),
            ("0x1A", 26.0),
            ("-0x10", -16.0),
            (" 0X1a ", 26.0),
            ("+1.5e3", 1500.0),
            (".5", 0.5),
            ("5.", 5.0),
            ("2.5e-1", 0.25),
            ("1e", 1.0),
            ("-Infinity", f64::NEG_INFINITY),
            ("Infinity ", f64::INFINITY),
            ("12\0x", 12.0),
        ];
        for (s, want) in cases {
            assert_eq!(read_number(s).0, *want, "{s:?}");
        }
        for s in [
            "abc",
            "12abc",
            "0x",
            "0xg",
            "1e-",
            ".",
            "-",
            "Infinityx",
            "infinity",
            "1 2",
            "\u{a0}5",
            "--5",
        ] {
            assert!(read_number(s).0.is_nan(), "{s:?}");
        }
    }

    #[test]
    fn strings_read_to_the_last_bit_as_the_as3_twin_reads_them() {
        // The twin's trace of `var n:Number = v` (Ruffle's AVM2), which
        // writes the shortest text that reads back the same. With 15
        // digits or fewer the scaling by a power of ten is not the nearest
        // double beyond 10^22; with more, the digits count exactly.
        let cases: &[(&str, f64)] = &[
            ("1e-24", 1.000_000_000_000_000_1e-24),
            ("1e-30", 9.999_999_999_999_999e-31),
            ("4.7e-30", 4.700_000_000_000_000_4e-30),
            ("2.5e-300", 2.5e-300),
            ("1e-320", 1e-320),
            ("123456789e-40", 1.234_567_89e-32),
            ("1.5e-7", 1.5e-7),
            ("9e22", 9e22),
            ("1e25", 1e25),
            ("7e-23", 7e-23),
            ("3.14159e-250", 3.14159e-250),
            ("0.1e-5", 0.000_001),
            ("12345678901234567890", 12_345_678_901_234_567_000.0),
            ("1234567890123456789e-30", 1.234_567_890_123_456_7e-12),
            ("2e-308", 2.000_000_000_000_000_3e-308),
            ("1e40", 1e40),
            ("5e-324", 5e-324),
            ("8.25e-17", 8.25e-17),
            ("1.15", 1.15),
            ("1e22", 1e22),
            ("1e-22", 1e-22),
        ];
        for (s, want) in cases {
            assert_eq!(read_number(s).0.to_bits(), want.to_bits(), "{s:?}");
        }
        // Written as 1.00000000000000e+23; its thirtieth part shows the bits.
        assert_eq!(read_number("1e23").0 / 1e30, 1.000_000_000_000_000_1e-7);
    }

    #[test]
    fn only_strings_every_player_reads_alike_are_folded() {
        for (s, want) in [
            ("12", 12.0),
            (" 0x1A ", 26.0),
            (" 010", 10.0),
            ("1.5e3", 1500.0),
            ("1e22", 1e22),
            ("1e-22", 1e-22),
            ("1234.5e-21", 1.2345e-18),
            ("123456789012345", 123_456_789_012_345.0),
            ("-Infinity", f64::NEG_INFINITY),
        ] {
            assert_eq!(string_to_number_folded(s), Some(want), "{s:?}");
        }
        assert!(string_to_number_folded("abc").is_some_and(f64::is_nan));
        for s in ["1e23", "1e-24", "1.5e-23", "4.7e-30", "1234567890123456"] {
            assert_eq!(string_to_number_folded(s), None, "{s:?}");
        }
    }

    #[test]
    fn numbers_write_as_as3_strings() {
        let cases: &[(f64, &str)] = &[
            (5.0, "5"),
            (-0.5, "-0.5"),
            (0.1 + 0.2, "0.30000000000000004"),
            (1e21, "1e+21"),
            (123_456_789_012_345_680_000.0, "123456789012345680000"),
            (1.5e-7, "1.5e-7"),
            (0.000_001, "0.000001"),
            (-0.0, "0"),
            (f64::NAN, "NaN"),
            (f64::NEG_INFINITY, "-Infinity"),
            // From 1e21 up, 15 significant digits, cut (the AS3 twin).
            (
                123_456_789_012_345_678_901_234_567_890.0,
                "1.23456789012345e+29",
            ),
            (read_number("1e23").0, "1.00000000000000e+23"),
            (-1.5e300, "-1.5e+300"),
            (f64::from_bits(0x7fe0_0000_0000_0000), "1e+308"),
        ];
        for (n, want) in cases {
            assert_eq!(number_to_string(*n), *want, "{n}");
        }
    }

    #[test]
    fn int32_wraps_like_as3() {
        assert_eq!(to_int32(3.7), 3);
        assert_eq!(to_int32(-3.7), -3);
        assert_eq!(to_int32(3_000_000_000.0), -1_294_967_296);
        assert_eq!(to_int32(f64::NAN), 0);
        assert_eq!(to_int32(4_294_967_296.0 + 5.0), 5);
    }

    #[test]
    fn reserved_names_get_the_prefix() {
        assert_eq!(as2_name("and").as_deref(), Some("__jz_and"));
        assert_eq!(as2_name("on").as_deref(), Some("__jz_on"));
        assert_eq!(as2_name("score"), None);
    }

    #[test]
    fn timeline_names_get_the_prefix() {
        assert_eq!(as2_name("onPress").as_deref(), Some("__jz_onPress"));
        assert_eq!(
            as2_name("onEnterFrame").as_deref(),
            Some("__jz_onEnterFrame")
        );
        assert_eq!(as2_name("_x").as_deref(), Some("__jz__x"));
        assert_eq!(as2_name("_level0").as_deref(), Some("__jz__level0"));
        assert_eq!(as2_name("_level"), None);
        assert_eq!(as2_name("onPressed"), None);
        assert_eq!(as2_name("_score"), None);
    }
}
