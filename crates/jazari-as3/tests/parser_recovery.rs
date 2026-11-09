//! Recovery: a broken statement reports one diagnostic at the token where it
//! stopped making sense, and parsing resumes at the next statement, so one
//! script reports all its broken statements with their true positions.

#[path = "parser/common.rs"]
mod common;

use common::{check_invariants, diagnostics, sexpr};
use jazari_as3::parse;

/// The diagnostics (`line:column code message`) and the tree of `src`.
fn run(src: &str) -> (Vec<String>, String) {
    let parse = parse(src);
    check_invariants(&parse);
    (diagnostics(&parse), sexpr(&parse))
}

#[test]
fn several_broken_statements_in_one_script() {
    let src = "stop();
var = 1;
trace(\"ok\");
gotoAndStop(3));
function f(e:MouseEvent):void {
\tx = ;
\ty = 2;
}
btn.addEventListener(\"click\" f);
play();";
    let (diags, tree) = run(src);
    assert_eq!(
        diags,
        vec![
            "2:5 as3-syntax expected a name but found '='",
            "4:15 as3-syntax expected ';' or a line break but found ')'",
            "6:6 as3-syntax expected an expression but found ';'",
            "9:30 as3-syntax expected ')' but found 'f'",
        ]
    );
    assert_eq!(
        tree,
        "(call stop) (error) (call trace \"ok\") (call gotoAndStop 3) \
         (function f (e:MouseEvent):void {(error) (= y 2)}) (error) (call play)"
    );
}

#[test]
fn an_error_inside_a_listener_function_keeps_the_call() {
    let src = "btn.addEventListener(MouseEvent.CLICK, function (e:MouseEvent):void {
\tgotoAndStop(;
\ttrace(\"still here\");
});
next();";
    let (diags, tree) = run(src);
    assert_eq!(
        diags,
        vec!["2:14 as3-syntax expected an expression but found ';'"]
    );
    assert_eq!(
        tree,
        "(call (. btn addEventListener) (. MouseEvent CLICK) \
         (function (e:MouseEvent):void {(error) (call trace \"still here\")})) (call next)"
    );
}

#[test]
fn unclosed_brackets_end_at_the_next_statement() {
    let src = "trace(\"a\";
var b = 2;
if (b) {
\tstop(
}
play();";
    let (diags, tree) = run(src);
    assert_eq!(
        diags,
        vec![
            "1:10 as3-syntax expected ')' but found ';'",
            "5:1 as3-syntax expected an expression but found '}'",
        ]
    );
    assert_eq!(tree, "(error) (var b=2) (if b {(error)} -) (call play)");
}

#[test]
fn a_broken_header_skips_its_whole_statement() {
    let src = "for (i = 0; i < 3 i++) {\n\ttrace(i);\n\tstop();\n}\nplay();";
    let (diags, tree) = run(src);
    assert_eq!(diags, vec!["1:19 as3-syntax expected ';' but found 'i'"]);
    assert_eq!(tree, "(error) (call play)");
}

#[test]
fn consecutive_lines() {
    let (diags, tree) = run("a = ;\nb = ;\nc = 1;");
    assert_eq!(
        diags,
        vec![
            "1:5 as3-syntax expected an expression but found ';'",
            "2:5 as3-syntax expected an expression but found ';'",
        ]
    );
    assert_eq!(tree, "(error) (error) (= c 1)");
    // Without semicolons, the line break ends the broken statement.
    let (diags, tree) = run("a = *\nb = 2\nc = )\nd = 4");
    assert_eq!(
        diags,
        vec![
            "1:5 as3-syntax expected an expression but found '*'",
            "3:5 as3-syntax expected an expression but found ')'",
        ]
    );
    assert_eq!(tree, "(error) (= b 2) (error) (= d 4)");
}

#[test]
fn switch_clauses_recover_separately() {
    let src = "switch (n) {
\tcase 1:
\t\tx = ;
\t\tbreak;
\tcase 2
\t\ty();
\tdefault:
\t\tz();
}
done();";
    let (diags, tree) = run(src);
    assert_eq!(
        diags,
        vec![
            "3:7 as3-syntax expected an expression but found ';'",
            "6:3 as3-syntax expected ':' but found 'y'",
        ]
    );
    assert!(tree.contains("(case 1 (error) (break))"), "{tree}");
    assert!(tree.ends_with("(default (call z))) (call done)"), "{tree}");
}

#[test]
fn lexical_errors_end_their_statement() {
    let (diags, tree) = run("var s = \"abc;\ntrace(s);");
    assert_eq!(
        diags,
        vec![
            "1:9 as3-syntax unterminated string literal; close it with the same quote on the same line"
        ]
    );
    assert_eq!(tree, "(error) (call trace s)");
    let (diags, tree) = run("a = 1 # 2;\nb = 3;");
    assert_eq!(diags, vec!["1:7 as3-syntax unexpected character '#'"]);
    assert_eq!(tree, "(= a 1) (= b 3)");
}

#[test]
fn the_end_of_the_script() {
    let (diags, tree) = run("function f() {\n\tstop();\n\n// trailing comment\n");
    assert_eq!(
        diags,
        vec!["2:9 as3-syntax expected '}' but found the end of the script"]
    );
    assert_eq!(tree, "(error)");
    let (diags, _) = run("x = [1, 2");
    assert_eq!(
        diags,
        vec!["1:10 as3-syntax expected ']' but found the end of the script"]
    );
}

#[test]
fn columns_count_characters_and_lines_follow_every_break_style() {
    let (diags, _) = run("var نص = \"مرحبا\" +;");
    assert_eq!(
        diags,
        vec!["1:19 as3-syntax expected an expression but found ';'"]
    );
    for brk in ["\n", "\r\n", "\r"] {
        let src = format!("a = 1;{brk}// تعليق{brk}b = ;{brk}c = );");
        let (diags, tree) = run(&src);
        assert_eq!(
            diags,
            vec![
                "3:5 as3-syntax expected an expression but found ';'",
                "4:5 as3-syntax expected an expression but found ')'",
            ],
            "{brk:?}"
        );
        assert_eq!(tree, "(= a 1) (error) (error)");
    }
}

#[test]
fn rejected_constructs_do_not_hide_later_errors() {
    let src = "private var a = 1;\nvar x:XML = <a/>;\nb = ;\nquiz::c = 2;\nd();";
    let (diags, tree) = run(src);
    assert_eq!(
        diags,
        vec![
            "1:1 as3-unsupported the attribute 'private' belongs to class code and is not \
             supported in a frame script; remove it",
            "2:13 as3-unsupported an E4X literal is not supported: E4X is out of scope",
            "3:5 as3-syntax expected an expression but found ';'",
            "4:1 as3-unsupported the namespace-qualified name 'quiz::c' is not supported: \
             namespaces are out of scope",
        ]
    );
    assert_eq!(
        tree,
        "(var a=1) (var x:XML=(error \"<a/>\")) (error) (= (error \"quiz::c\") 2) (call d)"
    );
}
