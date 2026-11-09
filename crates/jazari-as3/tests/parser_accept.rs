//! Acceptance: the corpus under `tests/parser/accept/` (our own snippet-style
//! scripts, each also compiled by Ruffle's `asc.jar` as AS3 when it was
//! written) parses without a diagnostic, and the tree has the shapes AS3
//! gives the grammar's corners.

#[path = "parser/common.rs"]
mod common;

use std::path::Path;

use common::{check_invariants, diagnostics, sexpr};
use jazari_as3::ast::{ExprKind, StmtKind};
use jazari_as3::lex::TokenKind;
use jazari_as3::parse;

fn corpus() -> Vec<(String, String)> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/parser/accept");
    let mut files: Vec<_> = std::fs::read_dir(&dir)
        .expect("the acceptance corpus")
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "as"))
        .collect();
    files.sort();
    files
        .into_iter()
        .map(|p| {
            let name = p.file_name().unwrap().to_string_lossy().into_owned();
            (name, std::fs::read_to_string(&p).unwrap())
        })
        .collect()
}

/// Parses `src`, asserts it is clean, and returns its S-expressions.
fn ok(src: &str) -> String {
    let parse = parse(src);
    check_invariants(&parse);
    assert!(
        parse.is_ok(),
        "{src:?}:\n{}",
        diagnostics(&parse).join("\n")
    );
    sexpr(&parse)
}

#[test]
fn the_corpus_parses_without_diagnostics() {
    let corpus = corpus();
    assert!(corpus.len() >= 9, "corpus files: {}", corpus.len());
    for (name, src) in &corpus {
        let parse = parse(src);
        check_invariants(&parse);
        assert!(parse.is_ok(), "{name}:\n{}", diagnostics(&parse).join("\n"));
        assert!(!parse.script().body.is_empty(), "{name}");
    }
}

#[test]
fn line_break_styles_and_a_bom_do_not_change_the_tree() {
    for (name, src) in corpus() {
        let reference = ok(&src);
        let crlf = src.replace('\n', "\r\n");
        let cr = src.replace('\n', "\r");
        let bom = format!("\u{feff}{src}");
        for (style, text) in [("CRLF", crlf), ("CR", cr), ("BOM", bom)] {
            assert_eq!(ok(&text), reference, "{name} with {style}");
        }
    }
}

#[test]
fn every_byte_is_kept_by_the_tokens() {
    for (name, src) in corpus() {
        let parse = parse(&src);
        let mut rebuilt = String::new();
        for t in parse.tokens() {
            rebuilt.push_str(t.leading.text(&src));
            rebuilt.push_str(t.text(&src));
        }
        assert_eq!(rebuilt, src, "{name}");
    }
}

#[test]
fn arabic_text_is_byte_exact() {
    let src = "var عنوان:String = \"دورة الماء: تبخّر × تكاثف\"; // تعليق\ntrace(عنوان);";
    let parse = parse(src);
    assert!(parse.is_ok(), "{:?}", diagnostics(&parse));
    let StmtKind::Var(decl) = &parse.script().body[0].kind else {
        panic!("a var statement");
    };
    let d = &decl.decls[0];
    assert_eq!(d.name.name, "عنوان");
    assert_eq!(parse.text_of(&d.name), "عنوان");
    let init = d.init.as_ref().unwrap();
    assert_eq!(
        init.kind,
        ExprKind::String("دورة الماء: تبخّر × تكاثف".into())
    );
    assert_eq!(parse.text_of(init), "\"دورة الماء: تبخّر × تكاثف\"");
    let comment: Vec<_> = parse.tokens()[7]
        .trivia(src)
        .map(|t| t.span.text(src))
        .collect();
    assert_eq!(parse.text(parse.tokens()[7].span), "trace");
    assert_eq!(comment, vec![" ", "// تعليق", "\n"]);
    // Harakat continue an identifier.
    assert_eq!(ok("var تَحِيَّة = 1;"), "(var تَحِيَّة=1)");
}

#[test]
fn strings_decode_their_escapes() {
    assert_eq!(
        ok(r#"s = "a\tb\nc\u0041\x42\\\"\'\q\0";"#),
        r#"(= s "a\tb\ncAB\\\"'q\0")"#
    );
    assert_eq!(ok("s = 'it\\'s';"), r#"(= s "it's")"#);
    // An escaped line break continues the literal.
    assert_eq!(ok("s = \"one\\\ntwo\";"), r#"(= s "onetwo")"#);
    // A bad escape keeps the letter; a lone surrogate becomes U+FFFD.
    assert_eq!(ok(r#"s = "\u00G1\ud800";"#), "(= s \"u00G1\u{fffd}\")");
}

#[test]
fn numbers() {
    assert_eq!(
        ok("n = [0x1F, 0XaB, 1.5, .5, 5., 1e3, 1.5E-3, 2e+2, 010];"),
        "(= n [31 171 1.5 0.5 5 1000 0.0015 200 10])"
    );
}

#[test]
fn semicolon_insertion() {
    // A line break ends a statement only where the next token cannot
    // continue it.
    assert_eq!(ok("a = b\n+ c"), "(= a (+ b c))");
    assert_eq!(ok("a = b\n(c)"), "(= a (call b c))");
    assert_eq!(ok("a = b\n[0]"), "(= a ([] b 0))");
    assert_eq!(ok("a = b\n.c"), "(= a (. b c))");
    // Restricted productions: no line break before postfix ++/-- or after
    // return, break and continue.
    assert_eq!(ok("a\n++b"), "a (pre++ b)");
    assert_eq!(ok("x\n++\nx"), "x (pre++ x)");
    assert_eq!(ok("a++\nb"), "(post++ a) b");
    assert_eq!(
        ok("function f() { return\n5 }"),
        "(function f () {(return) 5})"
    );
    assert_eq!(
        ok("l: while (1) { break\nl }"),
        "(label l (while 1 {(break) l}))"
    );
    assert_eq!(
        ok("l: while (1) { continue l }"),
        "(label l (while 1 {(continue l)}))"
    );
    // Before `}`, `else` and the end of the script.
    assert_eq!(ok("{ a = 1 }"), "{(= a 1)}");
    assert_eq!(ok("if (a) b = 1 else b = 2"), "(if a (= b 1) (= b 2))");
    assert_eq!(ok("stop()"), "(call stop)");
    // A block comment with a line break counts as one.
    assert_eq!(ok("a /*\n*/ b"), "a b");
    assert_eq!(ok("a = 1; /* x */ b = 2"), "(= a 1) (= b 2)");
}

#[test]
fn regex_or_division_follows_the_grammar() {
    // After an operand, `/` divides, even across a line break.
    assert_eq!(
        ok("a = b\n/re/g.test(s)"),
        "(= a (/ (/ b re) (call (. g test) s)))"
    );
    assert_eq!(ok("x = a / b / c"), "(= x (/ (/ a b) c))");
    assert_eq!(ok("x = (a) / 2"), "(= x (/ (paren a) 2))");
    assert_eq!(ok("x = a[0] / 2"), "(= x (/ ([] a 0) 2))");
    assert_eq!(ok("x /= 2"), "(/= x 2)");
    // Where an operand is expected, `/` starts a literal.
    assert_eq!(ok("x = /a\\/b[/]c/gi"), "(= x /a\\/b[/]c/gi)");
    assert_eq!(ok("f(/a/, /b/)"), "(call f /a/ /b/)");
    assert_eq!(ok("x = t ? /y/ : /n/"), "(= x (? t /y/ /n/))");
    assert_eq!(ok("x = [/a/]"), "(= x [/a/])");
    assert_eq!(ok("x = !/a/.test(s)"), "(= x (! (call (. /a/ test) s)))");
    assert_eq!(ok("x = /=/"), "(= x /=/)");
    // At the start of a statement, even after `)` or `}`. (ASC 1.0's lexer
    // guesses division after `)` and `}` and rejects these two; the grammar
    // has an operand there, and accepting more than a compiler is harmless.)
    assert_eq!(ok("/a/.test(s)"), "(call (. /a/ test) s)");
    assert_eq!(ok("if (x) /a/.exec(s)"), "(if x (call (. /a/ exec) s) -)");
    assert_eq!(ok("{} /a/.exec(s)"), "{} (call (. /a/ exec) s)");
}

#[test]
fn new_binds_like_as3() {
    assert_eq!(ok("new X().m()"), "(call (. (new X) m))");
    assert_eq!(ok("new a.b[c](1)"), "(new ([] (. a b) c) 1)");
    assert_eq!(ok("new X()()"), "(call (new X))");
    assert_eq!(ok("new X"), "(new-noargs X)");
    assert_eq!(ok("new X.Y"), "(new-noargs (. X Y))");
    assert_eq!(ok("new new X()()"), "(new (new X))");
    assert_eq!(ok("new (f())()"), "(new (paren (call f)))");
    assert_eq!(ok("new X().y.z"), "(. (. (new X) y) z)");
}

#[test]
fn vectors_and_type_annotations() {
    assert_eq!(
        ok("var v:Vector.<int> = new Vector.<int>();"),
        "(var v:Vector.<int>=(new (.< Vector int)))"
    );
    assert_eq!(
        ok("var g:Vector.<Vector.<String>> = new Vector.<Vector.<String>>;"),
        "(var g:Vector.<Vector.<String>>=(new-noargs (.< Vector Vector.<String>)))"
    );
    assert_eq!(
        ok("var d:Vector.<Vector.<Vector.<int>>>=null;"),
        "(var d:Vector.<Vector.<Vector.<int>>>=null)"
    );
    assert_eq!(
        ok("var w = new <String>[\"a\", \"b\"];"),
        r#"(var w=(vector String "a" "b"))"#
    );
    assert_eq!(
        ok("var e = new <Vector.<int>>[];"),
        "(var e=(vector Vector.<int>))"
    );
    assert_eq!(
        ok("var p:flash.geom.Point, q:*, f:Function;"),
        "(var p:flash.geom.Point q:* f:Function)"
    );
    assert_eq!(
        ok("function f(a:int, b:* = null, ...rest):void {}"),
        "(function f (a:int b:*=null ...rest):void {})"
    );
    assert_eq!(ok("x = v as Vector.<int>"), "(= x (as v (.< Vector int)))");
}

#[test]
fn operators_and_precedence() {
    assert_eq!(ok("x = a + b * c"), "(= x (+ a (* b c)))");
    assert_eq!(ok("x = a - b - c"), "(= x (- (- a b) c))");
    assert_eq!(
        ok("x = a || b && c | d ^ e & f"),
        "(= x (|| a (&& b (| c (^ d (& e f))))))"
    );
    assert_eq!(ok("x = a == b < c << d"), "(= x (== a (< b (<< c d))))");
    assert_eq!(ok("x = a is B && c as D"), "(= x (&& (is a B) (as c D)))");
    assert_eq!(ok("x = !a instanceof B"), "(= x (instanceof (! a) B))");
    assert_eq!(
        ok("x = typeof a == \"string\""),
        "(= x (== (typeof a) \"string\"))"
    );
    assert_eq!(ok("delete o[k]; void 0"), "(delete ([] o k)) (void 0)");
    assert_eq!(ok("a = b = c += 1"), "(= a (= b (+= c 1)))");
    assert_eq!(ok("x = a ? b : c ? d : e"), "(= x (? a b (? c d e)))");
    assert_eq!(ok("x = a ? b = 1 : c = 2"), "(= x (? a (= b 1) (= c 2)))");
    assert_eq!(
        ok("t &&= u; t ||= v; t >>>= 1"),
        "(&&= t u) (||= t v) (>>>= t 1)"
    );
    assert_eq!(ok("x = a-- - --b"), "(= x (- (post-- a) (pre-- b)))");
    assert_eq!(ok("x = - -a + + +b"), "(= x (+ (- (- a)) (+ (+ b))))");
    assert_eq!(ok("x = (a, b)"), "(= x (paren (, a b)))");
    assert_eq!(ok("x = \"k\" in o"), "(= x (in \"k\" o))");
    assert_eq!(ok("this.score++"), "(post++ (. this score))");
    assert_eq!(ok("(a) = 1"), "(= (paren a) 1)");
}

#[test]
fn literals() {
    assert_eq!(ok("a = [, 1, , 2, ]"), "(= a [_ 1 _ 2])");
    assert_eq!(
        ok("o = {a: 1, \"b c\": 2, 3: 4, default: 5, if: f}"),
        "(= o {a:1 \"b c\":2 3:4 default:5 if:f})"
    );
    // AS3 compilers reject this trailing comma; accepting it is harmless.
    assert_eq!(ok("o = {a: 1,}"), "(= o {a:1})");
    assert_eq!(
        ok("x = null; y = true; z = this; s = super.f()"),
        "(= x null) (= y true) (= z this) (= s (call (. super f)))"
    );
    assert_eq!(
        ok("f = function () {}; g = function named(x) { return x; }"),
        "(= f (function () {})) (= g (function named (x) {(return x)}))"
    );
    // Reserved words as property names after a dot and as keys (ASC 1.0
    // takes only some of them; accepting all is harmless).
    assert_eq!(
        ok("o.default = o.class + o.delete"),
        "(= (. o default) (+ (. o class) (. o delete)))"
    );
}

#[test]
fn statements() {
    assert_eq!(
        ok("for (var i:int = 0, n = 3; i < n; i++) ;"),
        "(for (var i:int=0 n=3) (< i n) (post++ i) (;))"
    );
    assert_eq!(ok("for (;;) break"), "(for - - - (break))");
    assert_eq!(ok("for (k in o) f(k)"), "(for-in k o (call f k))");
    assert_eq!(
        ok("for (var k:String in o) {}"),
        "(for-in (var k:String) o {})"
    );
    assert_eq!(
        ok("for each (var v in a) f(v)"),
        "(for-each (var v) a (call f v))"
    );
    assert_eq!(ok("for each (o.v in a) {}"), "(for-each (. o v) a {})");
    // `in` inside parentheses of a for head is the operator.
    assert_eq!(
        ok("for (var b = (\"x\" in o); b; ) {}"),
        "(for (var b=(paren (in \"x\" o))) b - {})"
    );
    assert_eq!(
        ok("switch (n) { case 1: case 2: f(); break; default: g() }"),
        "(switch n (case 1 ) (case 2 (call f) (break)) (default (call g)))"
    );
    assert_eq!(ok("switch (n) {}"), "(switch n )");
    assert_eq!(
        ok("try { a() } catch (e:Error) { b() } catch (x) {} finally { c() }"),
        "(try {(call a)} (catch e:Error {(call b)}) (catch x {}) (finally {(call c)}))"
    );
    assert_eq!(ok("do x++; while (x < 3)"), "(do (post++ x) (< x 3))");
    assert_eq!(ok("do x++ while (x < 3)"), "(do (post++ x) (< x 3))");
    assert_eq!(ok("with (mc) { x = 1 }"), "(with mc {(= x 1)})");
    assert_eq!(ok("throw new Error(\"x\")"), "(throw (new Error \"x\"))");
    assert_eq!(
        ok("import flash.events.MouseEvent; import flash.display.*;"),
        "(import flash.events.MouseEvent) (import flash.display.*)"
    );
    assert_eq!(ok("include \"shared.as\""), "(include \"shared.as\")");
    assert_eq!(
        ok("outer: { break outer; }"),
        "(label outer {(break outer)})"
    );
    assert_eq!(ok("{a: 1}"), "{(label a 1)}");
    assert_eq!(ok("; ;"), "(;) (;)");
    // A function expression at the start of a statement.
    assert_eq!(ok("function () {}"), "(function () {})");
}

#[test]
fn contextual_words_are_names() {
    assert_eq!(
        ok(
            "var get, set, each, namespace, include, dynamic, final, native, override, static, to, xml;"
        ),
        "(var get set each namespace include dynamic final native override static to xml)"
    );
    assert_eq!(
        ok("function get() {} get()"),
        "(function get () {}) (call get)"
    );
    assert_eq!(
        ok("each = 1; namespace = 2; include(3)"),
        "(= each 1) (= namespace 2) (call include 3)"
    );
    assert_eq!(
        ok("for each (var each in list) {}"),
        "(for-each (var each) list {})"
    );
}

#[test]
fn spans_and_tokens_of_nodes() {
    let src = "btn.addEventListener(MouseEvent.CLICK, go); // comment\n";
    let parse = parse(src);
    let StmtKind::Expr(call) = &parse.script().body[0].kind else {
        panic!("an expression statement");
    };
    assert_eq!(
        parse.text_of(&parse.script().body[0]),
        "btn.addEventListener(MouseEvent.CLICK, go);"
    );
    assert_eq!(
        parse.text_of(call),
        "btn.addEventListener(MouseEvent.CLICK, go)"
    );
    let ExprKind::Call { callee, args } = &call.kind else {
        panic!("a call");
    };
    assert_eq!(parse.text_of(callee.as_ref()), "btn.addEventListener");
    assert_eq!(parse.text_of(args), "(MouseEvent.CLICK, go)");
    assert_eq!(parse.text_of(&args.list[0]), "MouseEvent.CLICK");
    let texts: Vec<_> = parse
        .tokens_in(args.list[0].span)
        .iter()
        .map(|t| parse.text(t.span))
        .collect();
    assert_eq!(texts, vec!["MouseEvent", ".", "CLICK"]);
    let eof = parse.tokens().last().unwrap();
    assert_eq!(eof.kind, TokenKind::Eof);
    assert_eq!(parse.text(eof.leading), " // comment\n");
}
