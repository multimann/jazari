//! Diagnostics of the translation: stable codes, severities and the
//! conversion to the AS2 front-end's [`Diagnostic`].
//!
//! Every message speaks ActionScript 3 and points at an AS3 span: the user
//! wrote AS3, so the generated AS2 appears in a message only when the
//! translator itself failed (`as3-internal`). Messages take the shape
//! `<the construct as written> <what happens>`, with an optional help
//! (`<what to do>`) appended after `; ` at the boundary.
//!
//! See `docs/research/as3-to-as2.md`, section 4.

use std::fmt;

use jazari_as2::{Diagnostic, LineIndex, Origin, Severity};

use crate::Span;

/// The stable code of an [`As3Diagnostic`], printed by tools and asserted
/// by tests. New codes may be added; existing ones never change meaning.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Code {
    /// `as3-syntax`: the text is not valid ActionScript 3.
    Syntax,
    /// `as3-unsupported`: a construct outside the translated tiers; the
    /// message names it and its tier.
    Unsupported,
    /// `as3-unknown-scene`: a scene name that the document does not have.
    UnknownScene,
    /// `as3-unknown-label`: a frame label that the timeline does not have.
    UnknownLabel,
    /// `as3-label-case`: a label that matches only when case is ignored.
    LabelCase,
    /// `as3-unknown-instance`: a name used as a display object that is no
    /// instance of the timeline and no declared variable.
    UnknownInstance,
    /// `as3-instance-absent`: an instance of the timeline that is not on
    /// the frame where the script uses it.
    InstanceAbsent,
    /// `as3-cross-frame`: a frame function or variable used on another
    /// frame than the one declaring it.
    CrossFrame,
    /// `as3-duplicate-function`: two frames of one timeline declare the
    /// same function.
    DuplicateFunction,
    /// `as3-approx-event`: a mouse event whose AS2 slot fires in slightly
    /// different situations.
    ApproxEvent,
    /// `as3-anon-this`: `this` inside a function-expression listener.
    AnonThis,
    /// `as3-anon-remove`: `removeEventListener` with a function expression.
    AnonRemove,
    /// `as3-event-target`: `event.target` read on a listener whose target
    /// has nested clips.
    EventTarget,
    /// `as3-receiver-unknown`: a display property on a receiver whose type
    /// the translator cannot tell.
    ReceiverUnknown,
    /// `as3-goto-twice`: one path of a frame script moves the playhead
    /// twice.
    GotoTwice,
    /// `as3-goto-deferred`: frame-level code after a goto stops or plays
    /// the timeline or reads its `currentFrame`, which AS3 does before the
    /// goto (it moves the playhead when the frame script ends).
    GotoDeferred,
    /// `as3-document-class`: the document class is AS3 class code.
    DocumentClass,
    /// `as3-linkage-class`: a symbol's linkage class is AS3 class code.
    LinkageClass,
    /// `as3-instance-script-ignored`: an `on()`/`onClipEvent()` script on
    /// an instance of an AS3 document.
    InstanceScriptIgnored,
    /// `as3-button-script-ignored`: a frame script inside a button symbol.
    ButtonScriptIgnored,
    /// `as3-unknown-name`: a function or class that is neither declared nor
    /// a known ActionScript 3 name.
    UnknownName,
    /// `as3-container-listener`: mouse listeners on a container and on one
    /// of its children (AS3 bubbling has no AS2 equivalent).
    ContainerListener,
    /// `as3-button-labels`: a movie clip listener target whose symbol has
    /// the `_up`, `_over` or `_down` labels AS2 clip-buttons jump to.
    ButtonLabels,
    /// `as3-idiom`: an AS3 idiom in a script of an ActionScript 2
    /// document, which compiles as AS2 and does nothing (an info).
    As3Idiom,
    /// `as3-summary`: the document summary of the translation.
    Summary,
    /// `as3-internal`: the translator failed; a bug to report.
    Internal,
}

impl Code {
    /// Every code, in declaration order.
    pub const ALL: &'static [Code] = &[
        Code::Syntax,
        Code::Unsupported,
        Code::UnknownScene,
        Code::UnknownLabel,
        Code::LabelCase,
        Code::UnknownInstance,
        Code::InstanceAbsent,
        Code::CrossFrame,
        Code::DuplicateFunction,
        Code::ApproxEvent,
        Code::AnonThis,
        Code::AnonRemove,
        Code::EventTarget,
        Code::ReceiverUnknown,
        Code::GotoTwice,
        Code::GotoDeferred,
        Code::DocumentClass,
        Code::LinkageClass,
        Code::InstanceScriptIgnored,
        Code::ButtonScriptIgnored,
        Code::UnknownName,
        Code::ContainerListener,
        Code::ButtonLabels,
        Code::As3Idiom,
        Code::Summary,
        Code::Internal,
    ];

    /// The code as printed: `as3-…`.
    pub fn as_str(self) -> &'static str {
        match self {
            Code::Syntax => "as3-syntax",
            Code::Unsupported => "as3-unsupported",
            Code::UnknownScene => "as3-unknown-scene",
            Code::UnknownLabel => "as3-unknown-label",
            Code::LabelCase => "as3-label-case",
            Code::UnknownInstance => "as3-unknown-instance",
            Code::InstanceAbsent => "as3-instance-absent",
            Code::CrossFrame => "as3-cross-frame",
            Code::DuplicateFunction => "as3-duplicate-function",
            Code::ApproxEvent => "as3-approx-event",
            Code::AnonThis => "as3-anon-this",
            Code::AnonRemove => "as3-anon-remove",
            Code::EventTarget => "as3-event-target",
            Code::ReceiverUnknown => "as3-receiver-unknown",
            Code::GotoTwice => "as3-goto-twice",
            Code::GotoDeferred => "as3-goto-deferred",
            Code::DocumentClass => "as3-document-class",
            Code::LinkageClass => "as3-linkage-class",
            Code::InstanceScriptIgnored => "as3-instance-script-ignored",
            Code::ButtonScriptIgnored => "as3-button-script-ignored",
            Code::UnknownName => "as3-unknown-name",
            Code::ContainerListener => "as3-container-listener",
            Code::ButtonLabels => "as3-button-labels",
            Code::As3Idiom => "as3-idiom",
            Code::Summary => "as3-summary",
            Code::Internal => "as3-internal",
        }
    }

    /// The code spelled `text`, if it is one.
    pub fn from_text(text: &str) -> Option<Code> {
        Code::ALL.iter().copied().find(|c| c.as_str() == text)
    }
}

impl fmt::Display for Code {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Where a construct the translator does not handle belongs (section 1.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Tier {
    /// Planned for the next step of the import.
    Two,
    /// Planned for later.
    Three,
    /// Never translated: full ActionScript 3 (classes, display-list
    /// programming, E4X …).
    Out,
    /// Needs a Flash Player newer than 8 (the user's decision: reported).
    Player(u8),
}

impl Tier {
    /// The phrase appended to an `as3-unsupported` message.
    pub fn phrase(self) -> String {
        match self {
            Tier::Two => "is not translated yet (tier 2)".to_owned(),
            Tier::Three => "is not translated yet (tier 3)".to_owned(),
            Tier::Out => "is ActionScript 3 programming that is never translated".to_owned(),
            Tier::Player(v) => {
                format!("needs Flash Player {v} or later and is not translated to SWF 8")
            }
        }
    }
}

/// One diagnostic of a script's translation, positioned in the AS3 text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct As3Diagnostic {
    /// The stable code.
    pub code: Code,
    /// Error (the script is not published), warning (translated with a
    /// documented approximation) or info.
    pub severity: Severity,
    /// The AS3 text it is about (empty for a whole-script note).
    pub span: Span,
    /// What is wrong, in AS3 terms.
    pub message: String,
    /// What to do, when there is something to do.
    pub help: Option<String>,
}

impl As3Diagnostic {
    /// An error.
    pub fn error(code: Code, span: Span, message: impl Into<String>) -> Self {
        Self {
            code,
            severity: Severity::Error,
            span,
            message: message.into(),
            help: None,
        }
    }

    /// A warning.
    pub fn warning(code: Code, span: Span, message: impl Into<String>) -> Self {
        Self {
            severity: Severity::Warning,
            ..Self::error(code, span, message)
        }
    }

    /// The same diagnostic with a help text.
    pub fn with_help(mut self, help: impl Into<String>) -> Self {
        self.help = Some(help.into());
        self
    }

    /// The message with the help appended, as shown at the boundary.
    pub fn full_message(&self) -> String {
        match &self.help {
            Some(help) => format!("{}; {help}", self.message),
            None => self.message.clone(),
        }
    }

    /// The boundary form: positioned by `index` (the AS3 text of the
    /// script), located by `origin`.
    pub fn to_diagnostic(&self, index: &LineIndex<'_>, origin: &Origin) -> Diagnostic {
        let (line, column) = index.position(self.span.start);
        Diagnostic {
            severity: self.severity,
            message: self.full_message(),
            origin: origin.clone(),
            line,
            column,
        }
    }
}

/// A short quote of AS3 source for a message: the text of `span`, cut at
/// the first line break (as the lexer has them: `\n`, `\r`, U+2028 and
/// U+2029) and to 60 characters.
pub(crate) fn quote(src: &str, span: Span) -> String {
    let text = span.text(src);
    let line = text
        .split(['\n', '\r', '\u{2028}', '\u{2029}'])
        .next()
        .unwrap_or("");
    let mut out: String = line.chars().take(60).collect();
    if out.len() < text.len() {
        out.push('…');
    }
    out
}
