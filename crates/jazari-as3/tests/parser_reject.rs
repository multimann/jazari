//! Rejection: class code, namespaces, conditional compilation and E4X are
//! recognised and reported as `as3-unsupported` with the construct named;
//! invalid text is `as3-syntax`. Messages and positions are exact, and the
//! statements around a rejected one still parse.

#[path = "parser/common.rs"]
mod common;

use common::{check_invariants, diagnostics, sexpr};
use jazari_as3::{Construct, MAX_NESTING, ParseCode, parse};

/// The diagnostics of `src` as `line:column code message`.
fn diags(src: &str) -> Vec<String> {
    let parse = parse(src);
    check_invariants(&parse);
    diagnostics(&parse)
}

/// The single diagnostic of `src`: its construct, its text and its line.
fn rejected(src: &str) -> (Option<Construct>, String, String) {
    let parse = parse(src);
    check_invariants(&parse);
    let d = match parse.diagnostics() {
        [d] => d,
        other => panic!("{src:?}: expected one diagnostic, got {other:?}"),
    };
    assert_eq!(d.code == ParseCode::Unsupported, d.construct.is_some());
    (
        d.construct,
        parse.text(d.span).to_owned(),
        diagnostics(&parse).remove(0),
    )
}

#[test]
fn class_code_is_rejected_whole() {
    let (construct, text, line) = rejected(
        "stop();\npackage com.example.quiz {\n\timport flash.display.MovieClip;\n\tpublic class Q extends MovieClip {\n\t\tpublic function Q() { super(); }\n\t}\n}\nplay();",
    );
    assert_eq!(construct, Some(Construct::Package));
    assert_eq!(text, "package com.example.quiz");
    assert_eq!(
        line,
        "2:1 as3-unsupported a package block is ActionScript 3 class code, which is not \
         translated; only frame-script code is"
    );
    assert_eq!(
        sexpr(&parse("stop();\npackage {\n}\nplay();")),
        "(call stop) (error) (call play)"
    );

    let (construct, text, line) = rejected(
        "class Ball extends MovieClip implements IShape\n{\n\tprivate var speed:int = 2;\n}\ntrace(1);",
    );
    assert_eq!(construct, Some(Construct::Class));
    assert_eq!(text, "class Ball extends MovieClip implements IShape");
    assert_eq!(
        line,
        "1:1 as3-unsupported a class definition is ActionScript 3 class code, which is not \
         translated; only frame-script code is"
    );

    let (construct, text, line) = rejected("interface IShape { function area():Number; }");
    assert_eq!(construct, Some(Construct::Interface));
    assert_eq!(text, "interface IShape");
    assert_eq!(
        line,
        "1:1 as3-unsupported an interface definition is ActionScript 3 class code, which is \
         not translated; only frame-script code is"
    );
}

#[test]
fn namespaces_are_rejected() {
    let (construct, text, line) =
        rejected("namespace quiz = \"http://example.org/quiz\";\nstop();");
    assert_eq!(construct, Some(Construct::NamespaceDeclaration));
    assert_eq!(text, "namespace quiz");
    assert_eq!(
        line,
        "1:1 as3-unsupported a namespace declaration is not supported: namespaces are out of \
         scope"
    );

    let (construct, text, line) = rejected("use namespace quiz;");
    assert_eq!(construct, Some(Construct::UseNamespace));
    assert_eq!(text, "use namespace");
    assert_eq!(
        line,
        "1:1 as3-unsupported 'use namespace' is not supported: namespaces are out of scope"
    );

    let (construct, text, line) = rejected("score = quiz::points + 1;");
    assert_eq!(construct, Some(Construct::QualifiedName));
    assert_eq!(text, "quiz::points");
    assert_eq!(
        line,
        "1:9 as3-unsupported the namespace-qualified name 'quiz::points' is not supported: \
         namespaces are out of scope"
    );
    assert_eq!(
        sexpr(&parse("score = quiz::points + 1;")),
        "(= score (+ (error \"quiz::points\") 1))"
    );

    let (_, text, _) = rejected("x = board.quiz::cell[2];");
    assert_eq!(text, "board.quiz::cell");
    let (_, text, _) = rejected("x = quiz::[\"key\"];");
    assert_eq!(text, "quiz::[\"key\"]");
}

#[test]
fn conditional_compilation_is_rejected_and_its_body_parsed() {
    let src = "CONFIG::DEBUG {\n\ttrace(\"debug build\");\n}\nstop();";
    let (construct, text, line) = rejected(src);
    assert_eq!(construct, Some(Construct::ConditionalCompilation));
    assert_eq!(text, "CONFIG::DEBUG");
    assert_eq!(
        line,
        "1:1 as3-unsupported 'CONFIG::DEBUG' (conditional compilation) is not supported; \
         remove the condition and keep or delete the code it guards"
    );
    assert_eq!(
        sexpr(&parse(src)),
        "{(call trace \"debug build\")} (call stop)"
    );
    // The guarded code still reports its own errors.
    assert_eq!(
        diags("CONFIG::RELEASE function f():void {\n\tvar = 1;\n}"),
        vec![
            "1:1 as3-unsupported 'CONFIG::RELEASE' (conditional compilation) is not supported; \
             remove the condition and keep or delete the code it guards",
            "2:6 as3-syntax expected a name but found '='",
        ]
    );
}

#[test]
fn e4x_is_rejected() {
    let src = "var menu:XML = <menu id=\"m\"><item label=\"{title}\"/><!-- x --></menu>;\nstop();";
    let (construct, text, line) = rejected(src);
    assert_eq!(construct, Some(Construct::XmlLiteral));
    assert_eq!(
        text,
        "<menu id=\"m\"><item label=\"{title}\"/><!-- x --></menu>"
    );
    assert_eq!(
        line,
        "1:16 as3-unsupported an E4X literal is not supported: E4X is out of scope"
    );
    assert_eq!(sexpr(&parse(src)).split(' ').next_back(), Some("stop)"));

    let cases = [
        (
            "id = menu.@id;",
            Construct::XmlAttribute,
            "menu.@id",
            "1:6 as3-unsupported the E4X attribute access 'menu.@id' is not supported: E4X is out of scope",
        ),
        (
            "all = menu..item;",
            Construct::XmlDescendants,
            "menu..item",
            "1:7 as3-unsupported the E4X descendant access 'menu..item' is not supported: E4X is out of scope",
        ),
        (
            "some = menu.item.(@id == \"2\");",
            Construct::XmlFilter,
            "menu.item.(@id == \"2\")",
            "1:8 as3-unsupported the E4X filter 'menu.item.(@id == \"2\")' is not supported: E4X is out of scope",
        ),
        (
            "x = @label;",
            Construct::XmlAttribute,
            "@label",
            "1:5 as3-unsupported the E4X attribute access '@label' is not supported: E4X is out of scope",
        ),
        (
            "var list:XMLList = <><a/><b/></>;",
            Construct::XmlLiteral,
            "<><a/><b/></>",
            "1:20 as3-unsupported an E4X literal is not supported: E4X is out of scope",
        ),
        (
            "default xml namespace = ns;",
            Construct::DefaultXmlNamespace,
            "default xml namespace",
            "1:1 as3-unsupported 'default xml namespace' is not supported: E4X is out of scope",
        ),
    ];
    for (src, construct, text, line) in cases {
        assert_eq!(
            rejected(src),
            (Some(construct), text.into(), line.into()),
            "{src}"
        );
    }
    // A chain of E4X accessors is reported once.
    let (construct, text, _) = rejected("x = doc..item.@id.length();");
    assert_eq!(construct, Some(Construct::XmlDescendants));
    assert_eq!(text, "doc..item");
}

#[test]
fn class_member_attributes_and_accessors_are_rejected() {
    let (construct, text, line) = rejected("private var count:int = 0;");
    assert_eq!(construct, Some(Construct::Attribute));
    assert_eq!(text, "private");
    assert_eq!(
        line,
        "1:1 as3-unsupported the attribute 'private' belongs to class code and is not \
         supported in a frame script; remove it"
    );
    // What the attribute wraps is kept.
    assert_eq!(
        sexpr(&parse("private var count:int = 0;")),
        "(var count:int=0)"
    );
    assert_eq!(
        diags("override protected function reset():void {}\nstatic const K = 1;"),
        vec![
            "1:1 as3-unsupported the attribute 'override' belongs to class code and is not \
             supported in a frame script; remove it",
            "1:10 as3-unsupported the attribute 'protected' belongs to class code and is not \
             supported in a frame script; remove it",
            "2:1 as3-unsupported the attribute 'static' belongs to class code and is not \
             supported in a frame script; remove it",
        ]
    );
    // `static` alone is a name.
    assert!(parse("static = 1; final(2);").is_ok());

    let (construct, text, line) = rejected("function get total():int { return 3; }");
    assert_eq!(construct, Some(Construct::Accessor));
    assert_eq!(text, "get total");
    assert_eq!(
        line,
        "1:10 as3-unsupported the accessor 'function get total' is class code and is not \
         supported in a frame script; use a plain function"
    );
}

#[test]
fn syntax_errors_have_exact_messages() {
    let cases = [
        ("var = 5;", "1:5 as3-syntax expected a name but found '='"),
        (
            "stop(;",
            "1:6 as3-syntax expected an expression but found ';'",
        ),
        (
            "a = 1 b = 2",
            "1:7 as3-syntax expected ';' or a line break but found 'b'",
        ),
        (
            "gotoAndStop(3))",
            "1:15 as3-syntax expected ';' or a line break but found ')'",
        ),
        (
            "s = \"open\ntrace(s);",
            "1:5 as3-syntax unterminated string literal; close it with the same quote on the same line",
        ),
        (
            "stop(); /* never closed",
            "1:9 as3-syntax unterminated comment; close it with '*/'",
        ),
        (
            "r = /abc\n",
            "1:5 as3-syntax unterminated regular expression literal; close it with '/' on the same line",
        ),
        (
            "#include \"lib.as\"",
            "1:1 as3-syntax unexpected character '#'",
        ),
        (
            "x = 1 \u{7} y",
            "1:7 as3-syntax unexpected character U+0007",
        ),
        (
            "throw\nnew Error();",
            "1:1 as3-syntax expected an expression after 'throw' on the same line",
        ),
        (
            "stop();\n}",
            "2:1 as3-syntax unexpected '}': no block is open",
        ),
        (
            "1 = 2;",
            "1:1 as3-syntax the left side of '=' cannot be assigned to",
        ),
        (
            "f() += 2;",
            "1:1 as3-syntax the left side of '+=' cannot be assigned to",
        ),
        (
            "f()++;",
            "1:1 as3-syntax the operand of '++' cannot be assigned to",
        ),
        (
            "--1;",
            "1:3 as3-syntax the operand of '--' cannot be assigned to",
        ),
        (
            "try { stop(); }",
            "1:16 as3-syntax expected 'catch' or 'finally' but found the end of the script",
        ),
        (
            "for (var a, b in o) {}",
            "1:6 as3-syntax a for-in loop declares exactly one variable",
        ),
        (
            "for (f() in o) {}",
            "1:6 as3-syntax the loop variable of a for-in loop cannot be assigned to",
        ),
        (
            "for each (;;) {}",
            "1:11 as3-syntax expected an expression but found ';'",
        ),
        (
            "if (ready",
            "1:10 as3-syntax expected ')' but found the end of the script",
        ),
        (
            "public;",
            "1:1 as3-syntax expected a statement but found 'public'",
        ),
        (
            "else stop();",
            "1:1 as3-syntax expected a statement but found 'else'",
        ),
        (
            "x = < 3;",
            "1:5 as3-syntax expected an expression but found '<'",
        ),
        (
            "x = (1 + ;",
            "1:10 as3-syntax expected an expression but found ';'",
        ),
        (
            "x = a.;",
            "1:7 as3-syntax expected a property name but found ';'",
        ),
        (
            "var v:Vector.<int = null;",
            "1:19 as3-syntax expected '>' but found '='",
        ),
        (
            "switch (n) { f(); case 1: }",
            "1:14 as3-syntax expected 'case', 'default' or '}' but found 'f'",
        ),
        (
            "function (a b) {}",
            "1:13 as3-syntax expected ')' but found 'b'",
        ),
        (
            "function f(...r, b) {}",
            "1:16 as3-syntax expected ')' but found ','",
        ),
        (
            "trace(\"this string is far too long to be shown whole\" \"x\");",
            "1:55 as3-syntax expected ')' but found a string",
        ),
        (
            "x = 1 averyveryveryverylongidentifiername;",
            "1:7 as3-syntax expected ';' or a line break but found 'averyveryveryverylongide…'",
        ),
    ];
    for (src, expected) in cases {
        assert_eq!(diags(src), vec![expected.to_owned()], "{src:?}");
    }
}

#[test]
fn nesting_beyond_the_limit_is_one_error() {
    let deep = format!(
        "x = {}1{};\nstop();",
        "(".repeat(MAX_NESTING * 4),
        ")".repeat(MAX_NESTING * 4)
    );
    let parse = parse(&deep);
    check_invariants(&parse);
    let messages = diagnostics(&parse);
    assert_eq!(messages.len(), 1, "{messages:?}");
    assert!(
        messages[0].ends_with(&format!(
            "as3-syntax the script nests more than {MAX_NESTING} levels deep; split it into smaller functions"
        )),
        "{messages:?}"
    );
    assert_eq!(sexpr(&parse), "(error) (call stop)");
    // Just inside the limit is fine.
    let ok = format!(
        "x = {}1{};",
        "[".repeat(MAX_NESTING / 4),
        "]".repeat(MAX_NESTING / 4)
    );
    assert!(super_parse_ok(&ok));
}

fn super_parse_ok(src: &str) -> bool {
    let parse = parse(src);
    check_invariants(&parse);
    parse.is_ok()
}
