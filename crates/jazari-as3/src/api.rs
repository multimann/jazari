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

#[cfg(test)]
mod tests {
    use super::*;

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
