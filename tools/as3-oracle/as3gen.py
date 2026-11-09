"""AS3 timeline classes from frame scripts, arranged the way Animate
compiles them.

What an Animate-published SWF shows (classes read with abcinfo.py):

- the root is `<document>_fla.MainTimeline`, a dynamic class extending
  MovieClip; a movie clip symbol with frame scripts gets its own dynamic
  class, linked to its sprite through SymbolClass; a symbol with an AS3
  linkage class gets that class, empty when it has no scripts;
- named instances are public variables typed SimpleButton, MovieClip,
  TextField or their linkage class;
- each scripted frame becomes a method `frame<N>` (N is the 1-based frame
  of that timeline, counted across scenes on the root) registered with
  `addFrameScript` in the constructor;
- when several layers have a script on one frame, their code runs top
  layer first, in one method;
- functions declared in frame scripts become methods of the class.

Assumed, not visible in that file: frame-level `var` and `const`
declarations become public variables of the class, their initialisers stay
in the frame method as assignments, and timeline code sees the flash.*
packages without importing them.

Each frame script keeps its line breaks, so asc.jar's line numbers map back
to the script lines (see `LineMap`).
"""

import re

from xfl import is_identifier

# Packages Animate's timeline code may use without an import. adobe.utils
# is missing from Ruffle's playerglobal, so it is left out.
AUTO_IMPORTS = [
    "flash.accessibility", "flash.desktop", "flash.display", "flash.errors",
    "flash.events", "flash.external", "flash.filters", "flash.geom",
    "flash.globalization", "flash.media", "flash.net", "flash.net.drm",
    "flash.printing", "flash.profiler", "flash.sampler", "flash.sensors",
    "flash.system", "flash.text", "flash.text.engine", "flash.text.ime",
    "flash.ui", "flash.utils", "flash.xml",
]

_PUNCTUATORS = sorted([
    ">>>=", "...", "===", "!==", ">>>", "<<=", ">>=", "&&=", "||=", "::",
    ".<", "==", "!=", "<=", ">=", "&&", "||", "++", "--", "+=", "-=", "*=",
    "/=", "%=", "&=", "|=", "^=", "<<", ">>", "{", "}", "(", ")", "[", "]",
    ";", ",", "<", ">", "+", "-", "*", "/", "%", "&", "|", "^", "!", "~",
    "?", ":", "=", ".", "@",
], key=len, reverse=True)

# After these keywords a slash starts a regular expression.
_REGEX_AFTER_WORDS = {
    "return", "typeof", "instanceof", "in", "of", "new", "delete", "void",
    "throw", "case", "do", "else", "is", "as",
}
# Words after which an expression cannot end.
_OPEN_WORDS = {
    "new", "typeof", "instanceof", "in", "is", "as", "delete", "void",
    "return", "throw", "case", "var", "const",
}
# Tokens that continue an expression across a line break.
_CONTINUE = {
    ".", "(", "[", ",", "?", ":", "=", "+", "-", "*", "/", "%", "<", ">",
    "<=", ">=", "==", "!=", "===", "!==", "&&", "||", "&", "|", "^", "<<",
    ">>", ">>>", "+=", "-=", "*=", "/=", "%=", "&=", "|=", "^=", "<<=",
    ">>=", ">>>=", "&&=", "||=", ".<", "in", "instanceof", "is", "as",
}
# Code that is not snippet style and that a frame method cannot hold.
_CLASS_WORDS = {"package", "class", "interface"}


class ScriptError(Exception):
    """A frame script the generator cannot arrange; `offset` is a character
    offset into the script."""

    def __init__(self, message, offset):
        super().__init__(message)
        self.offset = offset


class Token:
    __slots__ = ("kind", "text", "start", "end", "nl")

    def __init__(self, kind, text, start, end, nl):
        self.kind = kind  # "id", "num", "str", "regex" or "punct"
        self.text = text
        self.start = start
        self.end = end
        self.nl = nl  # a line break comes before it

    def is_word(self, *words):
        return self.kind == "id" and self.text in words


def _regex_allowed(prev):
    if prev is None:
        return True
    if prev.kind == "punct":
        return prev.text not in (")", "]", "}")
    return prev.kind == "id" and prev.text in _REGEX_AFTER_WORDS


def tokenize(text):
    """The tokens of an AS3 script, comments and white space dropped."""
    tokens = []
    i = 0
    n = len(text)
    nl = False
    while i < n:
        ch = text[i]
        if ch == "\n":
            nl = True
            i += 1
        elif ch.isspace():
            i += 1
        elif text.startswith("//", i):
            end = text.find("\n", i)
            i = n if end < 0 else end
        elif text.startswith("/*", i):
            end = text.find("*/", i + 2)
            if end < 0:
                raise ScriptError("unterminated comment", i)
            nl = nl or "\n" in text[i:end]
            i = end + 2
        elif ch in "\"'":
            j = i + 1
            while j < n and text[j] != ch:
                if text[j] == "\\":
                    j += 1
                elif text[j] == "\n":
                    raise ScriptError("unterminated string", i)
                j += 1
            if j >= n:
                raise ScriptError("unterminated string", i)
            tokens.append(Token("str", text[i:j + 1], i, j + 1, nl))
            nl = False
            i = j + 1
        elif ch.isdigit() or (ch == "." and i + 1 < n and text[i + 1].isdigit()):
            m = re.compile(r"0[xX][0-9a-fA-F]+|(\d+\.?\d*|\.\d+)([eE][+-]?\d+)?").match(text, i)
            tokens.append(Token("num", m.group(0), i, m.end(), nl))
            nl = False
            i = m.end()
        elif ch.isalpha() or ch in "_$":
            j = i + 1
            while j < n and (text[j].isalnum() or text[j] in "_$"):
                j += 1
            tokens.append(Token("id", text[i:j], i, j, nl))
            nl = False
            i = j
        elif ch == "/" and _regex_allowed(tokens[-1] if tokens else None):
            j = i + 1
            in_class = False
            while j < n and (in_class or text[j] != "/"):
                if text[j] == "\\":
                    j += 1
                elif text[j] == "[":
                    in_class = True
                elif text[j] == "]":
                    in_class = False
                elif text[j] == "\n":
                    raise ScriptError("unterminated regular expression", i)
                j += 1
            j += 1
            while j < n and text[j].isalpha():
                j += 1
            tokens.append(Token("regex", text[i:j], i, j, nl))
            nl = False
            i = j
        else:
            for p in _PUNCTUATORS:
                if text.startswith(p, i):
                    tokens.append(Token("punct", p, i, i + len(p), nl))
                    nl = False
                    i += len(p)
                    break
            else:
                raise ScriptError(f"unexpected character {ch!r}", i)
    return tokens


def _ends_statement(prev, tok):
    """Whether a line break between `prev` and `tok` ends a statement
    (automatic semicolon insertion)."""
    if prev.kind == "punct":
        can_end = prev.text in (")", "]", "}", "++", "--")
    else:
        can_end = not (prev.kind == "id" and prev.text in _OPEN_WORDS)
    return can_end and tok.text not in _CONTINUE


class Declaration:
    """A frame-level variable: name, type as written (None when untyped)
    and the 1-based script line."""

    def __init__(self, name, type_text, line):
        self.name = name
        self.type_text = type_text
        self.line = line


class Function:
    """A function declared at a frame script's top level: its name, text
    and 1-based first script line."""

    def __init__(self, name, text, line):
        self.name = name
        self.text = text
        self.line = line


class Arranged:
    """One frame script taken apart: imports, top-level functions,
    frame-level variables, and the frame body with every removed part
    blanked so that each line keeps its number."""

    def __init__(self, imports, functions, declarations, body):
        self.imports = imports
        self.functions = functions
        self.declarations = declarations
        self.body = body


class _Context:
    __slots__ = ("kind", "is_for")

    def __init__(self, kind, is_for=False):
        self.kind = kind  # "func", "block", "paren" or "bracket"
        self.is_for = is_for


def _line_of(text, offset):
    return text.count("\n", 0, offset) + 1


def _blank(text):
    """`text` with everything but line breaks removed."""
    return "\n" * text.count("\n")


def arrange(text):
    """Takes a frame script apart (see `Arranged`). Raises ScriptError for
    code a frame method cannot hold."""
    tokens = tokenize(text)
    n = len(tokens)
    edits = []  # (start, end, replacement), never overlapping
    imports = []
    functions = []
    declarations = []
    stack = []
    pending = []  # stack sizes at which a function body will open

    def func_depth():
        return sum(1 for c in stack if c.kind == "func")

    def matching(i):
        """Index of the token closing the bracket at `i`."""
        depth = 0
        for j in range(i, n):
            t = tokens[j].text if tokens[j].kind == "punct" else ""
            if t in ("(", "[", "{"):
                depth += 1
            elif t in (")", "]", "}"):
                depth -= 1
                if depth == 0:
                    return j
        raise ScriptError("unbalanced brackets", tokens[i].start)

    def skip_type(j):
        if j < n and tokens[j].text == "*":
            return j + 1
        if j >= n or tokens[j].kind != "id":
            raise ScriptError("expected a type after ':'", tokens[j - 1].end)
        j += 1
        while j + 1 < n and tokens[j].text == "." and tokens[j + 1].kind == "id":
            j += 2
        if j < n and tokens[j].text == ".<":
            depth = 1
            j += 1
            while j < n and depth > 0:
                t = tokens[j].text
                depth += {"<": 1, ".<": 1, ">": -1, ">>": -2, ">>>": -3}.get(t, 0)
                j += 1
        return j

    def skip_expression(j, in_for):
        start = j
        depth = 0
        while j < n:
            t = tokens[j]
            if depth == 0:
                if t.kind == "punct" and t.text in (",", ";", ")", "]", "}"):
                    break
                if in_for and t.is_word("in"):
                    break
                if j > start and t.nl and _ends_statement(tokens[j - 1], t):
                    break
            if t.kind == "punct" and t.text in ("(", "[", "{"):
                depth += 1
            elif t.kind == "punct" and t.text in (")", "]", "}"):
                depth -= 1
            j += 1
        return j

    i = 0
    while i < n:
        tok = tokens[i]
        top = func_depth() == 0
        if tok.is_word("function"):
            named = i + 1 < n and tokens[i + 1].kind == "id"
            if top and not stack and named:
                j = i + 2
                if j >= n or tokens[j].text != "(":
                    raise ScriptError("expected '(' after the function name", tokens[i + 1].end)
                j = matching(j) + 1
                while j < n and tokens[j].text != "{":
                    j += 1
                if j >= n:
                    raise ScriptError("function without a body", tok.start)
                end = matching(j)
                source = text[tok.start:tokens[end].end]
                functions.append(Function(tokens[i + 1].text, source, _line_of(text, tok.start)))
                # The `;` keeps the statements around apart, as the
                # declaration did (`x = 1` before, `(f)()` after).
                edits.append((tok.start, tokens[end].end, _blank(source) + ";"))
                i = end + 1
                continue
            pending.append(len(stack))
        elif tok.kind == "punct" and tok.text == "{":
            kind = "block"
            if pending and pending[-1] == len(stack):
                pending.pop()
                kind = "func"
            stack.append(_Context(kind))
        elif tok.kind == "punct" and tok.text in ("(", "["):
            is_for = tok.text == "(" and i > 0 and (
                tokens[i - 1].is_word("for")
                or (tokens[i - 1].is_word("each") and i > 1 and tokens[i - 2].is_word("for")))
            stack.append(_Context("paren" if tok.text == "(" else "bracket", is_for))
        elif tok.kind == "punct" and tok.text in (")", "]", "}"):
            if not stack:
                raise ScriptError(f"unmatched '{tok.text}'", tok.start)
            stack.pop()
        elif top and tok.is_word("var", "const"):
            in_for = bool(stack) and stack[-1].is_for
            edits.append((tok.start, tok.end, ""))
            j = i + 1
            while True:
                if j >= n or tokens[j].kind != "id":
                    raise ScriptError(f"expected a name after '{tok.text}'", tok.end)
                name = tokens[j]
                j += 1
                type_text = None
                if j < n and tokens[j].text == ":":
                    colon = j
                    j = skip_type(j + 1)
                    type_text = text[tokens[colon + 1].start:tokens[j - 1].end]
                    edits.append((tokens[colon].start, tokens[j - 1].end, ""))
                declarations.append(Declaration(name.text, type_text, _line_of(text, name.start)))
                if j < n and tokens[j].text == "=":
                    j = skip_expression(j + 1, in_for)
                if j < n and tokens[j].text == ",":
                    j += 1
                    continue
                break
            # A statement ended by a line break: without its `var` and type
            # the rest could join the next line (`n` then `(f)()` calls n).
            if not in_for and j < n and tokens[j].nl and tokens[j].text != ";":
                edits.append((tokens[j - 1].end, tokens[j - 1].end, ";"))
            i = j
            continue
        elif (top and not stack and tok.is_word("import") and i + 1 < n
              and tokens[i + 1].kind == "id"):
            j = i + 1
            parts = []
            while j < n and (tokens[j].kind == "id" or tokens[j].text in (".", "*")):
                if j > i + 1 and tokens[j].nl:
                    break
                parts.append(tokens[j].text)
                j += 1
            end = tokens[j].end if j < n and tokens[j].text == ";" else tokens[j - 1].end
            imports.append("".join(parts))
            edits.append((tok.start, end, _blank(text[tok.start:end]) + ";"))
            i = j + 1 if j < n and tokens[j].text == ";" else j
            continue
        elif top and tok.is_word(*_CLASS_WORDS) and not stack:
            raise ScriptError(f"'{tok.text}' code is not frame-script code", tok.start)
        i += 1
    if stack:
        raise ScriptError("unclosed bracket at the end of the script", len(text))

    body = []
    pos = 0
    for start, end, replacement in sorted(edits):
        body.append(text[pos:start])
        body.append(replacement)
        pos = end
    body.append(text[pos:])
    return Arranged(imports, functions, declarations, "".join(body))


class LineMap:
    """Where the lines of a generated class file come from: entries of
    (first generated line, line count, origin, first script line)."""

    def __init__(self):
        self.entries = []

    def add(self, first_line, count, origin, script_line):
        self.entries.append((first_line, count, origin, script_line))

    def lookup(self, line):
        """(origin, script line) for a 1-based generated line, or None."""
        for first, count, origin, script_line in self.entries:
            if first <= line < first + count:
                return origin, script_line + (line - first)
        return None


class ClassSource:
    """A generated class: its fully qualified name, the text of its file
    and the line map."""

    def __init__(self, qualified_name, text, line_map):
        self.qualified_name = qualified_name
        self.text = text
        self.line_map = line_map

    @property
    def package(self):
        return self.qualified_name.rpartition(".")[0]

    @property
    def short_name(self):
        return self.qualified_name.rpartition(".")[2]


def _slot_type(classes):
    """The declared type of an instance seen with these runtime classes."""
    if len(classes) == 1:
        return next(iter(classes))
    return "*"


def build_class(qualified_name, base_class, timeline, origin_of, warn):
    """The AS3 source of a timeline class.

    `timeline` is an xfl.Timeline (frame offsets already absolute for the
    root); `origin_of(script)` names a frame script for messages; `warn`
    receives warnings. Raises ScriptError, with the script attached as
    `script`, when a script cannot be arranged."""
    package, _, short = qualified_name.rpartition(".")
    imports = [p + ".*" for p in AUTO_IMPORTS]
    slots = {}  # name -> type text
    order = []
    for name in sorted(timeline.instances):
        if not is_identifier(name):
            warn(f"{timeline.name or 'timeline'}: instance name '{name}' is not an identifier; "
                 "it is not declared")
            continue
        slots[name] = _slot_type(timeline.instances[name])
        order.append(name)
        if "." in slots[name] and not slots[name].startswith("flash."):
            imports.append(slots[name])

    frames = []  # (frame, [(script, Arranged)])
    for frame, scripts in timeline.scripts_by_frame():
        arranged = []
        for script in scripts:
            try:
                arranged.append((script, arrange(script.text)))
            except ScriptError as err:
                err.script = script
                raise
        frames.append((frame, arranged))

    seen_functions = {}
    for _, arranged in frames:
        for script, parts in arranged:
            imports.extend(imp for imp in parts.imports if imp not in imports)
            for decl in parts.declarations:
                if decl.name in slots:
                    known = slots[decl.name]
                    if (decl.type_text and decl.type_text != known
                            and decl.name not in timeline.instances):
                        warn(f"{origin_of(script)}, line {decl.line}: '{decl.name}' is declared "
                             f"again as {decl.type_text}; the class keeps {known}")
                    continue
                slots[decl.name] = decl.type_text or "*"
                order.append(decl.name)
            for fn in parts.functions:
                where = f"{origin_of(script)}, line {fn.line}"
                if fn.name in seen_functions:
                    warn(f"{where}: function '{fn.name}' is also declared at "
                         f"{seen_functions[fn.name]}; asc.jar reports the conflict")
                seen_functions.setdefault(fn.name, where)

    out = []
    line_map = LineMap()
    emit = out.append
    emit(f"package {package}" if package else "package")
    emit("{")
    out.extend(f"import {imp};" for imp in dict.fromkeys(imports))
    emit("")
    emit(f"public dynamic class {short} extends {base_class}")
    emit("{")
    out.extend(f"public var {name}:{slots[name]};" for name in order)
    emit("")
    emit(f"public function {short}()")
    emit("{")
    emit("super();")
    if frames:
        pairs = ", ".join(f"{frame}, this.frame{frame + 1}" for frame, _ in frames)
        emit(f"addFrameScript({pairs});")
    emit("}")
    for frame, arranged in frames:
        for script, parts in arranged:
            for fn in parts.functions:
                emit("")
                emit(f"// {origin_of(script)}, line {fn.line}")
                lines = fn.text.split("\n")
                lines[0] = "public " + lines[0]
                line_map.add(len(out) + 1, len(lines), origin_of(script), fn.line)
                out.extend(lines)
        emit("")
        emit(f"internal function frame{frame + 1}():*")
        emit("{")
        for script, parts in arranged:
            emit(f"// {origin_of(script)}")
            lines = parts.body.split("\n")
            line_map.add(len(out) + 1, len(lines), origin_of(script), 1)
            out.extend(lines)
            # A layer's script may end without a semicolon.
            emit(";")
        emit("}")
    emit("}")
    emit("}")
    return ClassSource(qualified_name, "\n".join(out) + "\n", line_map)


def class_identifier(name, used):
    """An ASCII class name for a library symbol, unique within `used`."""
    base = re.sub(r"[^A-Za-z0-9_]", "_", name.rsplit("/", 1)[-1]).strip("_") or "Symbol"
    if base[0].isdigit():
        base = "_" + base
    k = 1
    while f"{base}_{k}" in used:
        k += 1
    used.add(f"{base}_{k}")
    return f"{base}_{k}"


def package_identifier(document_name):
    """Animate's package for timeline classes: `<document>_fla`, made an
    ASCII identifier."""
    base = re.sub(r"[^A-Za-z0-9_]", "_", document_name).strip("_") or "twin"
    if base[0].isdigit():
        base = "_" + base
    return base + "_fla"
