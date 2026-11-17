//! The classes a script or class names, as Flash 8's compiler counts them.
//!
//! Rascal loads a class file when a script names the class in `new`, a type
//! annotation, a cast, an `import` or a dotted path (`p1.p2.B.hello()`),
//! but reads a bare name (`A.hello()`, `x instanceof A`, `f = A`) as a
//! variable and loads nothing, so the class was never published. Flash 8
//! publishes a class whenever the code names it, and only then (Flash 8
//! oracle, `tools/oracle/fixtures/class-refs`): a static call or property
//! read, the class as a value, `instanceof`, `new`, a cast, a type
//! annotation, a name made available by `import` and then used, a class
//! named only by another published class. A name declared as a local
//! variable hides the class, a member name (`o.A`) is not the class, an
//! `import` that the code never uses publishes nothing, and an unused class
//! on the class path stays out.
//!
//! [`References::scan`] reads those names off the token stream (of a
//! script and of each `#include` file, [`References::merge`]d). A name
//! declared with `var`, `function`, a parameter or `catch` hides a class of
//! the same name in the function it is declared in and the functions inside
//! it, and, declared outside every function, in the whole text. Flash 8
//! agrees where probed: a frame-level `var` hides the class, a local
//! variable or parameter hides it in its function only, so the class named
//! at frame level is published (MANIFEST `class-refs`). Not probed: a use
//! in another function (not hidden here) or before the declaration (hidden
//! here). A wildcard import (`import a.b.*`) is a syntax error in
//! Rascal, while Flash 8 accepts it and publishes the classes of the
//! package that the code names by a bare name; it is not read here.

use crate::CompilerOptions;
use crate::scan::{self, Token, TokenKind};
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Bound;
use std::path::Path;

/// Keywords and literals, which never name a class (`get` and `set` are
/// only keywords after `function`, so they are not here).
const KEYWORDS: &[&str] = &[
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
    "extends",
    "false",
    "finally",
    "for",
    "function",
    "if",
    "implements",
    "import",
    "in",
    "instanceof",
    "interface",
    "intrinsic",
    "new",
    "null",
    "private",
    "public",
    "return",
    "static",
    "super",
    "switch",
    "this",
    "throw",
    "true",
    "try",
    "typeof",
    "undefined",
    "var",
    "void",
    "while",
    "with",
];

/// The names a source text uses, read off its tokens.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct References {
    /// Identifiers used in code: not a member (`o.x`), an object literal
    /// key, a name in an `import`, or a name declared where it is used.
    bare: BTreeSet<String>,
    /// Dotted paths used in code (`a.b.c`), each kept whole and once; a
    /// prefix is found by [`names`](Self::names).
    dotted: BTreeSet<String>,
    /// `import a.b.C;`: `C` to `a.b.C`.
    imports: BTreeMap<String, String>,
}

/// Where the names a text declares count: the whole text (scope 0), or one
/// function, from its `function` keyword to the end of its body.
struct Scope<'a> {
    /// The scope's last token.
    end: usize,
    /// The scope the function stands in.
    parent: usize,
    /// The names declared in it with `var`, `function`, a parameter or
    /// `catch`.
    declared: BTreeSet<&'a str>,
}

impl References {
    /// Scans `src` (a script or a class file).
    pub(crate) fn scan(src: &str) -> Self {
        let tokens = scan::tokenize(src);
        let text = |i: usize| tokens.get(i).map_or("", |t: &Token| t.text(src));
        let is_ident = |i: usize| tokens.get(i).is_some_and(|t| t.kind == TokenKind::Ident);
        let is = |i: usize, c: u8| tokens.get(i).is_some_and(|t| t.is(c));
        let after_dot = |i: usize| i > 0 && is(i - 1, b'.');
        let mut refs = Self::default();
        let mut scopes = vec![Scope {
            end: usize::MAX,
            parent: 0,
            declared: BTreeSet::new(),
        }];
        // The scopes around the current token, innermost last.
        let mut open = vec![0];
        // Each name used, with the innermost scope it is used in.
        let mut used: BTreeSet<(&str, usize)> = BTreeSet::new();
        let mut i = 0;
        while i < tokens.len() {
            while open.len() > 1 && open.last().is_some_and(|&s| scopes[s].end < i) {
                open.pop();
            }
            let scope = open.last().copied().unwrap_or(0);
            if !is_ident(i) || after_dot(i) {
                i += 1;
                continue;
            }
            let name = text(i);
            match name {
                "import" => {
                    let mut path = Vec::new();
                    let mut j = i + 1;
                    while is_ident(j) || is(j, b'*') {
                        path.push(text(j));
                        if !is(j + 1, b'.') {
                            break;
                        }
                        j += 2;
                    }
                    if let Some(&last) = path.last()
                        && last != "*"
                    {
                        refs.imports.insert(last.to_owned(), path.join("."));
                    }
                    i = j + 1;
                    continue;
                }
                "var" => scopes[scope]
                    .declared
                    .extend(var_names(&tokens, src, i + 1)),
                "function" => {
                    let function = function_at(&tokens, src, i + 1);
                    scopes[scope].declared.extend(function.names);
                    if let Some(end) = function.end {
                        open.push(scopes.len());
                        scopes.push(Scope {
                            end,
                            parent: scope,
                            declared: function.params.into_iter().collect(),
                        });
                    }
                }
                "catch" if is(i + 1, b'(') && is_ident(i + 2) => {
                    scopes[scope].declared.insert(text(i + 2));
                }
                _ => {}
            }
            let key = i > 0 && (is(i - 1, b'{') || is(i - 1, b',')) && is(i + 1, b':');
            if !key && !KEYWORDS.contains(&name) {
                used.insert((name, scope));
            }
            if is(i + 1, b'.') && is_ident(i + 2) {
                let mut path = name.to_owned();
                let mut j = i;
                while is(j + 1, b'.') && is_ident(j + 2) {
                    path.push('.');
                    path.push_str(text(j + 2));
                    j += 2;
                }
                refs.dotted.insert(path);
            }
            i += 1;
        }
        refs.bare = used
            .into_iter()
            .filter(|&(name, scope)| !declared(&scopes, scope, name))
            .map(|(name, _)| name.to_owned())
            .collect();
        refs
    }

    /// Adds the names `other` uses (an `#include` file of the script).
    pub(crate) fn merge(&mut self, other: Self) {
        self.bare.extend(other.bare);
        self.dotted.extend(other.dotted);
        self.imports.extend(other.imports);
    }

    /// The class a bare name stands for: the class it was imported as, or
    /// the class of that name in no package.
    fn resolve<'a>(&'a self, name: &'a str) -> &'a str {
        self.imports.get(name).map_or(name, String::as_str)
    }

    /// The classes the text names by a bare name, among those `exists`
    /// accepts.
    pub(crate) fn bare_classes(&self, exists: impl Fn(&str) -> bool) -> BTreeSet<String> {
        self.bare
            .iter()
            .map(|name| self.resolve(name))
            .filter(|fqn| exists(fqn))
            .map(str::to_owned)
            .collect()
    }

    /// Whether the code names class `fqn`: by a bare name (imported or in
    /// no package) or by its dotted path.
    pub(crate) fn names(&self, fqn: &str) -> bool {
        // A dotted path names each of its prefixes of two or more segments.
        let dotted = fqn.contains('.')
            && self
                .dotted
                .range::<str, _>((Bound::Included(fqn), Bound::Unbounded))
                .map_while(|path| path.strip_prefix(fqn))
                .any(|rest| rest.is_empty() || rest.starts_with('.'));
        dotted || self.bare.iter().any(|name| self.resolve(name) == fqn)
    }

    /// The imported classes the code never names ([`names`](Self::names)).
    pub(crate) fn unused_imports(&self) -> impl Iterator<Item = &str> {
        self.imports
            .values()
            .map(String::as_str)
            .filter(|fqn| !self.names(fqn))
    }

    /// `classes` (what Rascal loaded for this text) as Flash 8 counts them:
    /// without the imports the code never uses, with the classes it names
    /// by a bare name.
    pub(crate) fn adjust(&self, classes: &mut BTreeSet<String>, options: &CompilerOptions) {
        for unused in self.unused_imports() {
            classes.remove(unused);
        }
        classes.extend(self.bare_classes(|fqn| class_exists(options, fqn)));
    }
}

/// The names a `var` statement starting at token `from` declares: the first
/// one and every one after a comma outside brackets.
fn var_names<'a>(tokens: &[Token], src: &'a str, from: usize) -> Vec<&'a str> {
    let mut names = Vec::new();
    let mut depth = 0i32;
    let mut expect_name = true;
    for token in &tokens[from.min(tokens.len())..] {
        match token.kind {
            TokenKind::Ident if expect_name && depth == 0 => names.push(token.text(src)),
            TokenKind::Punct(b'(' | b'[' | b'{') => depth += 1,
            TokenKind::Punct(b')' | b']' | b'}') => depth -= 1,
            TokenKind::Punct(b',') if depth == 0 => {
                expect_name = true;
                continue;
            }
            TokenKind::Punct(b';') if depth == 0 => break,
            _ => {}
        }
        if depth < 0 {
            break;
        }
        expect_name = false;
    }
    names
}

/// Whether `name` is declared in scope `scope` or a scope around it.
fn declared(scopes: &[Scope], mut scope: usize, name: &str) -> bool {
    loop {
        if scopes[scope].declared.contains(name) {
            return true;
        }
        if scope == 0 {
            return false;
        }
        scope = scopes[scope].parent;
    }
}

/// A `function` read from the token after its keyword.
struct Function<'a> {
    /// The names it declares where it stands: its name (`get`/`set`
    /// accessors included).
    names: Vec<&'a str>,
    /// Its parameters, declared in its own scope.
    params: Vec<&'a str>,
    /// The last token of its own scope: the end of its body, or of its
    /// parameter list when it has no body (an interface method); `None`
    /// without a parameter list.
    end: Option<usize>,
}

/// The `function` whose name, or parameter list, starts at token `from`.
fn function_at<'a>(tokens: &[Token], src: &'a str, from: usize) -> Function<'a> {
    let is_ident = |i: usize| tokens.get(i).is_some_and(|t| t.kind == TokenKind::Ident);
    let is = |i: usize, c: u8| tokens.get(i).is_some_and(|t| t.is(c));
    let mut function = Function {
        names: Vec::new(),
        params: Vec::new(),
        end: None,
    };
    let mut i = from;
    while is_ident(i) {
        function.names.push(tokens[i].text(src));
        i += 1;
    }
    if !is(i, b'(') {
        return function;
    }
    let close = scan::matching_close(tokens, i).unwrap_or(tokens.len());
    let mut depth = 0;
    for j in i..close {
        match tokens[j].kind {
            TokenKind::Punct(b'(' | b'[' | b'{') => depth += 1,
            TokenKind::Punct(b')' | b']' | b'}') => depth -= 1,
            TokenKind::Ident
                if depth == 1 && (tokens[j - 1].is(b'(') || tokens[j - 1].is(b',')) =>
            {
                function.params.push(tokens[j].text(src));
            }
            _ => {}
        }
    }
    // The body follows the parameter list and its return type, if any.
    let mut body = close + 1;
    if is(body, b':') {
        body += 1;
        while is_ident(body) {
            body += if is(body + 1, b'.') { 2 } else { 1 };
        }
    }
    function.end = Some(if is(body, b'{') {
        scan::matching_close(tokens, body).unwrap_or(tokens.len())
    } else {
        close
    });
    function
}

/// Whether class `fqn` exists: a virtual class, or a file on a class path
/// whose name has the class name's exact case (ActionScript 2 names are
/// case-sensitive, Windows file names are not: a variable `ball` does not
/// name `Ball.as`).
pub(crate) fn class_exists(options: &CompilerOptions, fqn: &str) -> bool {
    if options.virtual_classes.contains_key(fqn) {
        return true;
    }
    let relative = format!("{}.as", fqn.replace('.', "/"));
    options
        .class_paths
        .iter()
        .any(|root| exact_file(&root.join(&relative)))
}

/// Whether `path` is a file whose last component has exactly this case.
fn exact_file(path: &Path) -> bool {
    let (Some(parent), Some(name)) = (path.parent(), path.file_name()) else {
        return false;
    };
    path.is_file()
        && std::fs::read_dir(parent).is_ok_and(|entries| {
            entries
                .filter_map(Result::ok)
                .any(|entry| entry.file_name() == name)
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bare(src: &str) -> Vec<String> {
        References::scan(src).bare.into_iter().collect()
    }

    #[test]
    fn bare_names_exclude_members_keys_and_declarations() {
        assert_eq!(
            bare("trace(A.hello()); trace(o.B); x = {C: 1, d: D}; var E = F;"),
            ["A", "D", "F", "o", "trace", "x"]
        );
        assert_eq!(
            bare("function g(P:Number, q):R { var L = 3, M = h(1, N); return L; }"),
            ["N", "Number", "R", "h"]
        );
        assert_eq!(
            bare("try { } catch (Err) { trace(Err); } c ? T : U; switch (v) { case K: }"),
            ["K", "T", "U", "c", "trace", "v"]
        );
        // Getters and setters declare their property name.
        assert_eq!(bare("function get size():Number { return 1; }"), ["Number"]);
        // Strings and comments name nothing.
        assert_eq!(bare("trace(\"A.hello()\"); // B\n/* C */"), ["trace"]);
    }

    #[test]
    fn imports_resolve_bare_names_and_unused_ones_are_found() {
        let refs = References::scan(
            "import p1.p2.Used;\nimport p1.p2.Unused;\nimport p1.p2.Dotted;\n\
             import p1.p3.*;\ntrace(Used.v); p1.p2.Dotted.f(); o.Unused = 1;",
        );
        assert_eq!(refs.imports.len(), 3);
        assert!(refs.names("p1.p2.Used"));
        assert!(refs.names("p1.p2.Dotted"));
        assert!(!refs.names("p1.p2.Unused"));
        assert_eq!(refs.unused_imports().collect::<Vec<_>>(), ["p1.p2.Unused"]);
        let found = refs.bare_classes(|fqn| fqn.starts_with("p1."));
        assert_eq!(found.into_iter().collect::<Vec<_>>(), ["p1.p2.Used"]);
    }

    #[test]
    fn declarations_hide_classes_only_in_their_function() {
        // A local variable, a parameter or a `catch` name hides the class
        // in its function and the functions inside it; one declared outside
        // every function hides it in the whole text, before the
        // declaration too.
        assert_eq!(
            bare(
                "function m() { var A = 1; return A; } trace(A);\n\
                 function k(B) { return B; }\n\
                 function n(C):Void { function inner() { try { } catch (G) { } return C + G; } }\n\
                 trace(D); var D = 2; try { } catch (E) { } trace(E);\n\
                 var f = function (F) { return F; };"
            ),
            ["A", "Void", "trace"]
        );
        let refs =
            References::scan("import p1.p2.QI; var q = new QI(); function f(QI) { return QI; }");
        assert!(refs.names("p1.p2.QI"));
        assert_eq!(refs.unused_imports().count(), 0);
    }

    #[test]
    fn dotted_paths_are_kept_once() {
        let refs = References::scan("p1.p2.QCall.hello(); var b:p1.p2.QType;");
        let dotted: Vec<_> = refs.dotted.iter().map(String::as_str).collect();
        assert_eq!(dotted, ["p1.p2.QCall.hello", "p1.p2.QType"]);
        for named in ["p1.p2", "p1.p2.QCall", "p1.p2.QCall.hello", "p1.p2.QType"] {
            assert!(refs.names(named), "{named}");
        }
        assert!(!refs.names("p1.p2.QCal"));
        assert!(!refs.names("p1.p2.QType.x"));
        // Each prefix was a string of its own, which made a long chain
        // quadratic in time and memory (review: 32,000 segments took 9 s
        // and 1.1 GB).
        let long = format!("x = a{};", ".a".repeat(100_000));
        let start = std::time::Instant::now();
        let refs = References::scan(&long);
        assert_eq!(refs.dotted.len(), 1);
        assert_eq!(refs.dotted.first().map(String::len), Some(200_001));
        assert!(refs.names("a.a.a"));
        let elapsed = start.elapsed();
        assert!(elapsed < std::time::Duration::from_secs(5), "{elapsed:?}");
    }

    #[test]
    fn classes_exist_only_with_their_exact_case() {
        let dir = crate::tests::TempDir::new("refs-case");
        dir.write("Ball.as", "class Ball {}");
        dir.write("p/Q.as", "class p.Q {}");
        let mut options = CompilerOptions {
            class_paths: vec![dir.path().to_owned()],
            ..CompilerOptions::default()
        };
        options
            .virtual_classes
            .insert("V".to_owned(), "class V {}".to_owned());
        assert!(class_exists(&options, "Ball"));
        assert!(!class_exists(&options, "ball"));
        assert!(class_exists(&options, "p.Q"));
        assert!(class_exists(&options, "V"));
        assert!(!class_exists(&options, "Missing"));
        let mut classes = BTreeSet::from(["Ignored".to_owned()]);
        References::scan("var ball = Ball; trace(V);").adjust(&mut classes, &options);
        assert_eq!(
            classes.into_iter().collect::<Vec<_>>(),
            ["Ball", "Ignored", "V"]
        );
    }
}
