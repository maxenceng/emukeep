#!/usr/bin/env python3
import argparse
import ast
import io
import json
import os
import re
import subprocess
import sys
import tokenize
import warnings
from collections import Counter, namedtuple

try:
    import tomllib
except ImportError:
    tomllib = None

BASES = ("origin/main", "main")
OPT_OUT = os.path.join(".claude", "allow-comments")

Comment = namedtuple("Comment", "line text problem")

COMMENT = "comment"
NO_REASON = "lint exception without a reason"


class Unreadable(Exception):
    pass


LANGUAGES_BY_SUFFIX = {
    ".java": "java",
    ".rs": "rust",
    ".ts": "typescript", ".mts": "typescript", ".cts": "typescript",
    ".tsx": "jsx", ".jsx": "jsx", ".js": "jsx", ".mjs": "jsx", ".cjs": "jsx",
    ".css": "css", ".scss": "scss",
    ".py": "python",
    ".sh": "shell", ".bash": "shell", ".zsh": "shell",
    ".mk": "make",
    ".yml": "yaml", ".yaml": "yaml",
    ".toml": "toml",
    ".sql": "sql",
    ".properties": "properties",
    ".xml": "xml", ".html": "html",
}
SHELL_STARTUP_FILE = re.compile(r"\.(?:profile|(?:.+\.)?(?:bashrc|bash_(?:profile|login|logout|aliases)|z(?:shrc|shenv|profile|login|logout)))")
INTERPRETER = re.compile(r"#!.*?\b(python|node|bash|zsh|sh)[\d.]*(?:\s|$)")
LANGUAGE_BY_INTERPRETER = {"python": "python", "node": "jsx", "bash": "shell", "zsh": "shell", "sh": "shell"}


def language_of(path, first_line):
    name = os.path.basename(path)
    if re.fullmatch(r"(?:GNU)?[Mm]akefile", name):
        return "make"
    if SHELL_STARTUP_FILE.fullmatch(name):
        return "shell"
    if re.fullmatch(r"(?:.+\.)?(?:Dockerfile|Containerfile)(?:\..+)?(?<!\.dockerignore)", name):
        return "dockerfile"
    suffix = os.path.splitext(name)[1]
    if suffix in LANGUAGES_BY_SUFFIX:
        return LANGUAGES_BY_SUFFIX[suffix]
    interpreter = INTERPRETER.match(first_line)
    return LANGUAGE_BY_INTERPRETER[interpreter.group(1)] if interpreter and not suffix else None


LINT_EXCEPTIONS = {
    "jsx": r"(?:eslint-(?:disable|enable)(?:-next-line|-line)?\b.*?\s--\s|@ts-(?:expect-error|ignore|nocheck)\b)",
    "css": r"stylelint-(?:disable|enable)(?:-next-line|-line)?\b.*?\s--\s",
    "python": r"(?:noqa\b(?::\s*[A-Z]+\d+(?:[,\s]+[A-Z]+\d+)*)?|type:\s*ignore\b(?:\[[^\]]*\])?"
              r"|pylint:\s*disable=[\w,-]+|pragma:\s*no (?:cover|branch)\b)",
    "shell": r"shellcheck(?:\s+(?:disable|source|source-path|shell|enable|external-sources)=(?:\"[^\"]*\"|\S+))+",
    "java": r"NOPMD\b",
    "yaml": r"(?:yamllint\s+disable(?:-line)?(?:\s+rule:[\w-]+)*|zizmor:\s*ignore\[[^\]]*\])",
    "dockerfile": r"hadolint\s+(?:global\s+)?ignore=[\w,]+",
}
LINT_EXCEPTIONS["typescript"] = LINT_EXCEPTIONS["jsx"]
LINT_EXCEPTIONS["scss"] = LINT_EXCEPTIONS["css"]
LINT_START = {
    "jsx": r"(?:eslint-(?:disable|enable)(?:-next-line|-line)?(?![\w-])|@ts-(?:expect-error|ignore|nocheck)\b)",
    "css": r"stylelint-(?:disable|enable)(?:-next-line|-line)?(?![\w-])",
}
LINT_START["typescript"] = LINT_START["jsx"]
LINT_START["scss"] = LINT_START["css"]
MAKE_HELP = re.compile(r"[^\s#:=][^#=:]*::?(?!=)[^#]*")


def problem_of(language, text):
    body = re.sub(r"^(?://+|/\*+|#+|--)\s*|\s*\*/$", "", text)
    if language not in LINT_EXCEPTIONS:
        return COMMENT
    start = re.match(LINT_START.get(language, LINT_EXCEPTIONS[language]), body, re.S)
    if not start:
        return COMMENT
    exception = re.match(LINT_EXCEPTIONS[language], body, re.S)
    if language == "shell" and not re.search(r"\sdisable=", exception.group()):
        return None
    explained = exception and re.search(r"[^\W\d_]{2}", re.sub(LINT_EXCEPTIONS[language], "", body[exception.end():]))
    return None if explained else NO_REASON


DOUBLE = r'"(?:\\.|[^"\\\n])*"'
SINGLE = r"'(?:\\.|[^'\\\n])*'"
LINE = r"//[^\n]*"
BLOCK = r"/\*.*?(?:\*/|\Z)"


def pattern(strings, comments):
    return re.compile("|".join(strings) + "|(?P<comment>" + "|".join(comments) + ")", re.S)


PATTERNS = {
    "java": pattern([r'"""(?:\\.|[^\\])*?(?:"""|\Z)', DOUBLE, SINGLE], [LINE, BLOCK]),
    "rust": pattern(
        [r'(?<![A-Za-z0-9_])(?:b|c)?r(?P<hashes>#*)".*?(?:"(?P=hashes)|\Z)', r'"(?:\\.|[^"\\])*"',
         r"'(?:\\(?:x[0-9a-fA-F]{2}|u\{[^}]*\}|.)|[^\\'\n])'"],
        [LINE, r"/\*"]),
    "css": pattern([DOUBLE, SINGLE, r"url\([^)\"']*\)"], [BLOCK]),
    "scss": pattern([DOUBLE, SINGLE, r"url\([^)\"']*\)"], [LINE, BLOCK]),
    "toml": pattern([r'"""(?:\\.|[^\\])*?(?:"""+|\Z)', r"'''.*?(?:'''+|\Z)", DOUBLE, r"'[^'\n]*'"], [r"#[^\n]*"]),
    "sql": pattern(
        [r"(?<![A-Za-z0-9_])[eE]'(?:\\.|''|[^'\\])*'", r"'(?:''|[^'])*'", r'"(?:""|[^"])*"', r"`[^`]*`",
         r"(?<![A-Za-z0-9_$])(?P<tag>\$(?:[A-Za-z_]\w*)?\$).*?(?:(?P=tag)|\Z)"],
        [r"--[^\n]*", r"/\*"]),
    "xml": pattern([r"<!\[CDATA\[.*?(?:\]\]>|\Z)"], [r"<!--.*?(?:-->|\Z)"]),
    "html": pattern([r"<(?P<raw>script|style)\b.*?(?:</(?P=raw)>|\Z)"], [r"<!--.*?(?:-->|\Z)"]),
}


def lines_of(text):
    return [line for line in re.split(r"(?<=\n)", text) if line]


def nested_block_end(text, start):
    depth = 0
    for mark in re.compile(r"/\*|\*/").finditer(text, start):
        depth += 1 if mark.group() == "/*" else -1
        if depth == 0:
            return mark.end()
    return len(text)


def by_pattern(language):
    def scan(text):
        position = 0
        while True:
            found = PATTERNS[language].search(text, position)
            if not found:
                return
            position = max(found.end(), found.start() + 1)
            if found.group("comment") is not None:
                if found.group("comment") == "/*":
                    position = nested_block_end(text, found.start())
                yield found.start(), position
    return scan


def scan_properties(text):
    position, continued = 0, False
    for line in lines_of(text):
        found = None if continued else re.match(r"[ \t\f]*([#!][^\n]*)", line)
        if found:
            yield position + found.start(1), position + found.end()
        content = line.rstrip("\n")
        slashes = len(content) - len(content.rstrip("\\"))
        continued = not found and slashes % 2 == 1
        position += len(line)


REGEX_LITERAL = re.compile(r"/(?![*/])(?:\\.|\[(?:\\.|[^\]\\\n])*\]|[^/\\\[\n])+/[a-z]*")
WORD = re.compile(r"[\w$]+")
OPERAND_KEYWORDS = {"return", "typeof", "case", "in", "of", "delete", "void", "throw", "new", "else", "do", "await",
                    "yield", "instanceof", "default", "extends"}
TAG_NAME = re.compile(r"[A-Za-z_$][\w$.:-]*")


class EcmaScript:
    def __init__(self, text, jsx):
        self.text, self.jsx = text, jsx
        self.found = []

    def scan(self):
        position = 0
        while position < len(self.text):
            position = self.code(position) + 1
        return sorted(set(self.found))

    def comment(self, position):
        if self.text.startswith("//", position):
            end = self.text.find("\n", position)
        elif self.text.startswith("/*", position):
            end = self.text.find("*/", position + 2)
            end = end + 2 if end != -1 else -1
        else:
            return None
        end = len(self.text) if end == -1 else end
        self.found.append((position, end))
        return end

    def quoted(self, position, pattern_source):
        found = re.compile(pattern_source, re.S).match(self.text, position)
        return found.end() if found else position + 1

    def code(self, position):
        text, depth, operand, previous = self.text, 0, True, ""
        while position < len(text):
            char = text[position]
            if char.isspace():
                position += 1
                continue
            member, previous = previous == ".", char
            after_comment = self.comment(position)
            if after_comment is not None:
                position = after_comment
                continue
            if char in "\"'":
                position, operand = self.quoted(position, DOUBLE if char == '"' else SINGLE), False
            elif char == "`":
                position, operand = self.template(position + 1), False
            elif char == "/" and operand and REGEX_LITERAL.match(text, position):
                position, operand = REGEX_LITERAL.match(text, position).end(), False
            elif char == "<" and operand and self.opens_element(position):
                position, operand = self.element(position), False
            elif WORD.match(text, position):
                word = WORD.match(text, position)
                position, operand = word.end(), word.group() in OPERAND_KEYWORDS and not member
            elif text.startswith(("++", "--"), position):
                position += 2
            elif char == "!" and not operand:
                position += 1
                operand = text.startswith("=", position)
            else:
                if char == "{":
                    depth += 1
                elif char == "}":
                    if depth == 0:
                        return position
                    depth -= 1
                position, operand = position + 1, char not in ")]}"
        return position

    def template(self, position):
        text = self.text
        while position < len(text):
            if text[position] == "\\":
                position += 2
            elif text[position] == "`":
                return position + 1
            elif text.startswith("${", position):
                position = self.code(position + 2) + 1
            else:
                position += 1
        return position

    def opens_element(self, position):
        if not self.jsx:
            return False
        if self.text.startswith("<>", position):
            return True
        name = TAG_NAME.match(self.text, position + 1)
        if not name or re.compile(r"\s*(?:,|=|extends\b)").match(self.text, name.end()):
            return False
        bare = self.text.startswith(">", name.end())
        closing = re.compile(r"</\s*" + re.escape(name.group()) + r"\s*>" + ("" if bare else "|/>"))
        return closing.search(self.text, name.end()) is not None

    def element(self, position):
        text = self.text
        name = TAG_NAME.match(text, position + 1)
        position = name.end() if name else position + 1
        if text.startswith("<", position):
            position = self.type_arguments(position)
        while position < len(text):
            after_comment = self.comment(position)
            if after_comment is not None:
                position = after_comment
            elif text.startswith("/>", position):
                return position + 2
            elif text[position] == ">":
                return self.children(position + 1)
            elif text[position] in "\"'":
                position = self.quoted(position, '"[^"]*"' if text[position] == '"' else "'[^']*'")
            elif text[position] == "{":
                position = self.code(position + 1) + 1
            elif text[position] == "<":
                position = self.element(position)
            else:
                position += 1
        return position

    def type_arguments(self, position):
        depth = 0
        while position < len(self.text):
            depth += {"<": 1, ">": -1}.get(self.text[position], 0)
            position += 1
            if depth == 0:
                break
        return position

    def children(self, position):
        text = self.text
        while position < len(text):
            if text.startswith("</", position):
                end = text.find(">", position)
                return len(text) if end == -1 else end + 1
            if text[position] == "{":
                position = self.code(position + 1) + 1
            elif text[position] == "<":
                position = self.element(position)
            else:
                position += 1
        return position


HEREDOC = re.compile(r"<<(-?)[ \t]*(?:'([^'\n]+)'|\"([^\"\n]+)\"|\\?([^\s;&|<>()'\"]+))")
SHELL_WORD = re.compile(r"[A-Za-z_][\w-]*")
COMMAND_START = re.compile(r"(?:\A|[;&|({`\n!]|\b(?:then|do|else|elif|if|while|until|time))[ \t]*\Z")


def heredoc_end(text, position, dashed, delimiter):
    tabs = r"\t*" if dashed else ""
    found = re.compile(r"^" + tabs + re.escape(delimiter) + r"(?:\n|\Z)", re.M).search(text, position)
    return found.end() if found else position


class Shell:
    def __init__(self, text):
        self.text = text
        self.found, self.heredocs = [], []

    def scan(self):
        position = 0
        while position < len(self.text):
            position = self.commands(position, None) + 1
        return self.found

    def after_newline(self, position):
        for dashed, delimiter in self.heredocs:
            position = heredoc_end(self.text, position, dashed, delimiter)
        self.heredocs = []
        return position

    def commands(self, position, closer):
        text, depth, cases, word_start = self.text, 0, 0, True
        while position < len(text):
            char = text[position]
            if char == "\n":
                position, word_start = self.after_newline(position + 1), True
                continue
            if text.startswith("\\\n", position):
                position += 2
                continue
            if char == closer and (closer != ")" or (depth == 0 and cases == 0)):
                return position
            if char == "#" and word_start and not self.is_pattern(position):
                end = text.find("\n", position)
                end = len(text) if end == -1 else end
                self.found.append((position, end))
                position = end
                continue
            word = SHELL_WORD.match(text, position) if word_start else None
            if word:
                if closer == ")":
                    cases += self.case_change(word.group(), position, cases)
                position, word_start = word.end(), False
            elif word_start and text.startswith("((", position):
                position, word_start = self.arithmetic(position + 2), False
            elif char == "<" and text.startswith("<<<", position):
                position, word_start = position + 3, True
            elif char == "<" and HEREDOC.match(text, position):
                heredoc = HEREDOC.match(text, position)
                self.heredocs.append((heredoc.group(1), heredoc.group(2) or heredoc.group(3) or heredoc.group(4)))
                position, word_start = heredoc.end(), False
            elif char in " \t;&|()<>":
                depth += {"(": 1, ")": -1}.get(char, 0) if cases == 0 or char == "(" or depth > 0 else 0
                position, word_start = position + 1, True
            else:
                position, word_start = self.piece(position, False), False
        return position

    def case_change(self, word, position, open_cases):
        if word == "case" and COMMAND_START.search(self.text[max(0, position - 40):position]):
            return 1
        return -1 if word == "esac" and open_cases else 0

    def is_pattern(self, position):
        before = self.text[self.text.rfind("\n", 0, position) + 1:position]
        in_test = before.rfind("[[ ") > before.rfind(" ]]")
        glob_flag = before.endswith("(") and re.match(r"#[a-zA-Z]", self.text[position:position + 2])
        return glob_flag or in_test and before.endswith(("(", "|"))

    def piece(self, position, quoted):
        text, char = self.text, self.text[position]
        if char == "\\":
            return position + 2
        if char == '"':
            return self.double_quoted(position + 1)
        if char == "'" and not quoted:
            end = text.find("'", position + 1)
            return len(text) if end == -1 else end + 1
        if char == "`":
            return self.commands(position + 1, "`") + 1
        if char != "$":
            return position + 1
        if text.startswith("$((", position):
            return self.arithmetic(position + 3)
        if text.startswith("$(", position):
            return self.commands(position + 2, ")") + 1
        if text.startswith("${", position):
            return self.parameter(position + 2, quoted)
        if text.startswith("$'", position) and not quoted:
            found = re.compile(r"\$'(?:\\.|[^'\\])*'", re.S).match(text, position)
            return found.end() if found else position + 2
        return position + 2 if text[position + 1:position + 2] in tuple("#$?!@*-") else position + 1

    def double_quoted(self, position):
        while position < len(self.text) and self.text[position] != '"':
            position = self.piece(position, True)
        return position + 1

    def parameter(self, position, quoted):
        while position < len(self.text) and self.text[position] != "}":
            position = self.piece(position, quoted)
        return position + 1

    def arithmetic(self, position):
        depth = 0
        while position < len(self.text):
            if self.text[position] == "(":
                depth += 1
            elif self.text[position] == ")":
                if depth == 0:
                    return position + (2 if self.text.startswith("))", position) else 1)
                depth -= 1
            position = self.piece(position, False) if self.text[position] in "$`\\\"'" else position + 1
        return position


def logical_lines(text):
    start = 0
    for found in re.finditer(r"(?:\\\n|[^\n])*(?:\n|\Z)", text):
        if found.group():
            yield start, found.group()
        start = found.end()


def scan_make(text):
    for start, line in logical_lines(text):
        if line.startswith("\t"):
            lead = re.match(r"[\t @+-]*", line).end()
            for begin, end in Shell(line[lead:].replace("$$", " $")).scan():
                yield start + lead + begin, start + lead + end
            continue
        depth, position = 0, 0
        while position < len(line):
            if line[position] == "\\":
                position += 1
            elif line.startswith(("$(", "${"), position):
                depth, position = depth + 1, position + 1
            elif line[position] in ")}" and depth:
                depth -= 1
            elif line[position] == "#" and depth == 0:
                comment = line[position:].rstrip("\n")
                is_help = comment.startswith("## ") and comment[3:].strip() and MAKE_HELP.fullmatch(line[:position])
                if not is_help:
                    yield start + position, start + position + len(comment)
                break
            position += 1


PARSER_DIRECTIVE = re.compile(r"#[ \t]*(syntax|escape|check)[ \t]*=[ \t]*\S+[ \t]*", re.I)


def syntax_line(lines):
    for index, line in enumerate(lines):
        directive = PARSER_DIRECTIVE.fullmatch(line.rstrip("\n"))
        if not directive:
            return None
        if directive.group(1).lower() == "syntax":
            return index
    return None


def scan_dockerfile(text):
    lines = lines_of(text)
    syntax = syntax_line(lines)
    offsets, position = [], 0
    for line in lines:
        offsets.append(position)
        position += len(line)
    index = 0
    while index < len(lines):
        if index == syntax:
            index += 1
            continue
        if lines[index].lstrip().startswith("#"):
            yield offsets[index] + lines[index].index("#"), offsets[index] + len(lines[index].rstrip("\n"))
            index += 1
            continue
        first, kept = index, []
        while index < len(lines):
            stripped = lines[index].lstrip()
            if stripped.startswith("#"):
                yield offsets[index] + lines[index].index("#"), offsets[index] + len(lines[index].rstrip("\n"))
                kept.append(" " * (len(lines[index]) - 2) + "\\\n" if len(lines[index]) > 1 else "\n")
                index += 1
                continue
            kept.append(lines[index])
            index += 1
            if kept[-1].strip() and not kept[-1].rstrip().endswith("\\"):
                break
        instruction = "".join(kept)
        runs = re.match(r"[\s\\]*(?:ONBUILD\s+)?RUN\b", instruction, re.I)
        copies = re.match(r"[\s\\]*(?:ONBUILD\s+)?(?:COPY|ADD)\b", instruction, re.I)
        if runs or copies:
            for heredoc in HEREDOC.finditer(instruction):
                body = offsets[index] if index < len(lines) else len(text)
                end = heredoc_end(text, body, heredoc.group(1), heredoc.group(2) or heredoc.group(3) or heredoc.group(4))
                while index < len(lines) and offsets[index] < end:
                    kept.append(lines[index])
                    index += 1
        if runs:
            for begin, end in Shell("".join(kept)).scan():
                yield offsets[first] + begin, offsets[first] + end


YAML_BLOCK = re.compile(r"[|>](?:[+-]?([1-9])?[+-]?)(?=[ \t]*(?:#[^\n]*)?(?:\n|\Z))")
YAML_PREFIX = re.compile(r"(?:[!&][^\s,\[\]{}]*)")


def yaml_parent_column(text, line_start, position):
    line = text[line_start:position]
    column = re.match(r" *(?:- +)*", line).end()
    if line[column:].strip() and re.search(r":\s", line[column:] + " "):
        return column
    dash = line.rfind("- ", 0, column)
    return dash if dash != -1 else -1


def yaml_block_end(text, position, parent, indicator):
    position = text.find("\n", position)
    if position == -1:
        return len(text)
    position += 1
    needed = max(parent, 0) + int(indicator) if indicator else None
    while position < len(text):
        end = text.find("\n", position)
        end = len(text) if end == -1 else end
        line = text[position:end]
        if line.strip():
            indent = len(line) - len(line.lstrip(" "))
            if needed is None:
                needed = max(indent, parent + 1)
            if indent < needed:
                return position
        position = end + 1
    return len(text)


def scan_yaml(text):
    position, line_start, value, flow = 0, 0, True, 0
    while position < len(text):
        char = text[position]
        if char == "\n":
            position += 1
            line_start, value = position, True
        elif char in " \t":
            position += 1
        elif char == "#" and (position == line_start or text[position - 1] in " \t"):
            end = text.find("\n", position)
            end = len(text) if end == -1 else end
            yield position, end
            position = end
        elif value and char in "\"'":
            quoted = re.compile(r'"(?:\\.|[^"\\])*"' if char == '"' else r"'(?:''|[^'])*'", re.S).match(text, position)
            position, value = quoted.end() if quoted else position + 1, False
            line_start = text.rfind("\n", 0, position) + 1
        elif value and YAML_BLOCK.match(text, position):
            block = YAML_BLOCK.match(text, position)
            header_end = text.find("\n", position)
            header = text[block.end():header_end if header_end != -1 else len(text)]
            if "#" in header:
                yield block.end() + header.index("#"), block.end() + len(header)
            position = yaml_block_end(text, position, yaml_parent_column(text, line_start, position), block.group(1))
            line_start, value = position, True
        elif value and YAML_PREFIX.match(text, position):
            position = YAML_PREFIX.match(text, position).end()
        elif value and re.compile(r"[-?](?=\s)").match(text, position):
            position += 1
        elif value and char in "[{" or flow and char in "[{":
            position, value, flow = position + 1, True, flow + 1
        elif flow and char in "]}":
            position, value, flow = position + 1, False, flow - 1
        elif flow and char == ",":
            position, value = position + 1, True
        elif char == ":" and (flow or text[position + 1:position + 2] in ("", " ", "\t", "\n")):
            position, value = position + 1, True
        elif text.startswith("---", position) and position == line_start:
            position += 3
        else:
            position, value = position + 1, False


SCRIPT_BLOCK = re.compile(r"^# /// script\n((?:#(?: [^\n]*)?\n)+)# ///$", re.M)
SCRIPT_FIELDS = {"requires-python": str, "dependencies": list, "tool": dict}


def script_metadata(text):
    blocks = list(SCRIPT_BLOCK.finditer(text))
    if len(blocks) != 1:
        return range(0), []
    if tomllib is None:
        raise Unreadable("checking its `# /// script` block needs Python 3.11 or later")
    block = blocks[0]
    content = "".join(line[2:] or "\n" for line in lines_of(block.group(1)))
    try:
        fields = tomllib.loads(content)
    except tomllib.TOMLDecodeError:
        return range(0), []
    if not fields or not all(isinstance(value, SCRIPT_FIELDS.get(name, ())) for name, value in fields.items()):
        return range(0), []
    inner = {content.count("\n", 0, start) for start, _ in by_pattern("toml")(content)}
    first_line = text.count("\n", 0, block.start()) + 2
    return range(block.start(), block.end()), [first_line + number for number in sorted(inner)]


def scan_python(text):
    line_offsets = [0]
    for line in lines_of(text):
        line_offsets.append(line_offsets[-1] + len(line))
    metadata, commented = script_metadata(text)
    try:
        for token in tokenize.generate_tokens(io.StringIO(text).readline):
            if token.type == tokenize.COMMENT:
                begin = line_offsets[token.start[0] - 1] + token.start[1]
                if begin in metadata and token.start[0] not in commented:
                    continue
                yield begin, begin + len(token.string)
        with warnings.catch_warnings():
            warnings.simplefilter("ignore")
            tree = ast.parse(text)
    except (tokenize.TokenError, SyntaxError, ValueError) as error:
        raise Unreadable("it is not Python this interpreter can read: %s" % error)
    for node in ast.walk(tree):
        if isinstance(node, ast.Expr) and isinstance(node.value, ast.Constant) and isinstance(node.value.value, str):
            yield (offset_in(text, line_offsets[node.lineno - 1], node.col_offset),
                   offset_in(text, line_offsets[node.end_lineno - 1], node.end_col_offset))


def offset_in(text, line_start, utf8_column):
    end = text.find("\n", line_start)
    line = text[line_start:end if end != -1 else len(text)]
    return line_start + len(line.encode()[:utf8_column].decode())


SCANNERS = {name: by_pattern(name) for name in PATTERNS}
SCANNERS.update({
    "typescript": lambda text: EcmaScript(text, jsx=False).scan(),
    "jsx": lambda text: EcmaScript(text, jsx=True).scan(),
    "shell": lambda text: Shell(text).scan(),
    "make": scan_make,
    "dockerfile": scan_dockerfile,
    "yaml": scan_yaml,
    "properties": scan_properties,
    "python": scan_python,
})


def comments_in(path, text):
    text = text.replace("\r\n", "\n")
    first_line = text.split("\n", 1)[0]
    language = language_of(path, first_line)
    if language is None:
        return []
    shebang = len(first_line) if first_line.startswith("#!") and not first_line.startswith("#![") else 0
    found = []
    for start, end in SCANNERS[language](" " * shebang + text[shebang:]):
        comment = text[start:end].strip()
        problem = problem_of(language, comment)
        if problem:
            found.append(Comment(text.count("\n", 0, start) + 1, " ".join(comment.split()), problem))
    return sorted(found)


def read(path):
    try:
        with open(path, encoding="utf-8-sig", newline="") as handle:
            return handle.read()
    except (OSError, UnicodeDecodeError) as error:
        raise Unreadable(str(error))


def may_hold_comments(path):
    if language_of(path, ""):
        return True
    if os.path.splitext(path)[1]:
        return False
    with open(path, "rb") as handle:
        return handle.read(2) == b"#!"


def git(root, *arguments, feed=None):
    result = subprocess.run(["git", "-C", root, *arguments], input=feed, capture_output=True, text=True,
                            errors="surrogateescape")
    if result.returncode != 0:
        raise Unreadable(result.stderr.strip() or "git %s failed" % arguments[0])
    return result.stdout


def merge_base(root, bases):
    for base in bases:
        try:
            git(root, "rev-parse", "--verify", "--quiet", base + "^{commit}")
        except Unreadable:
            continue
        try:
            return git(root, "merge-base", base, "HEAD").strip()
        except Unreadable:
            raise Unreadable("HEAD and %s have no common commit here. A shallow clone has that effect: "
                             "fetch the full history (fetch-depth: 0 in actions/checkout)" % base)
    raise Unreadable("none of %s exists here, so what this branch changed is unknown. Fetch it, "
                     "or commit to main first in a new repository" % ", ".join(bases))


def changed_files(root, base):
    tracked = git(root, "diff", "--name-only", "-z", "--no-renames", "--diff-filter=d", "--relative", base, "--", ".")
    untracked = git(root, "ls-files", "-z", "--others", "--exclude-standard", "--", ".")
    return sorted({path for path in (tracked + untracked).split("\0") if path})


def generated_files(root, paths):
    fields = git(root, "check-attr", "-z", "--stdin", "linguist-generated", feed="\0".join(paths)).split("\0")
    return {fields[at] for at in range(0, len(fields) - 2, 3) if fields[at + 2] in ("set", "true")}


def check(root, bases):
    try:
        base = merge_base(root, bases)
        paths = changed_files(root, base)
        generated = generated_files(root, paths) if paths else set()
    except (Unreadable, OSError) as error:
        print("cannot tell which files changed: %s" % error)
        return 1
    found, unreadable, scanned = 0, 0, 0
    for path in paths:
        full = os.path.join(root, path)
        if path in generated or os.path.islink(full) or os.path.isdir(full):
            continue
        try:
            if not may_hold_comments(full):
                continue
            comments = comments_in(path, read(full))
        except (Unreadable, OSError) as error:
            print("%s: cannot be read: %s" % (path, error))
            unreadable += 1
            continue
        scanned += 1
        for comment in comments:
            print("%s:%d: %s: %s" % (path, comment.line, comment.problem, comment.text[:80]))
        found += len(comments)
    if found or unreadable:
        print("\n%d comment(s) and %d unreadable file(s) among the files changed since %s. A changed file ends up "
              "with no comment at all. %s" % (found, unreadable, base[:9], WHERE_A_REASON_GOES))
        return 1
    print("ok: no comment in the %d code and config file(s) changed since %s" % (scanned, base[:9]))
    return 0


WHERE_A_REASON_GOES = ("A reason goes in a name, a test, an ADR or the ticket. Only what a tool reads stays: a shebang, "
                       "a shellcheck directive, a lint exception with its reason, Makefile `## ` target help, a `# syntax=` "
                       "line that opens a Dockerfile, and a Python `# /// script` block.")


def hook_is_off(path):
    folder = os.path.dirname(os.path.abspath(path))
    while True:
        if os.path.exists(os.path.join(folder, OPT_OUT)):
            return True
        if os.path.exists(os.path.join(folder, ".git")) or os.path.dirname(folder) == folder:
            return False
        folder = os.path.dirname(folder)


def text_after(tool, tool_input, before):
    if tool == "Write":
        return tool_input["content"]
    old, new = tool_input["old_string"], tool_input["new_string"]
    if not old:
        return new
    return before.replace(old, new) if tool_input.get("replace_all") else before.replace(old, new, 1)


def answer(event):
    tool_input = event["tool_input"]
    path = tool_input["file_path"]
    if event["tool_name"] not in ("Edit", "Write") or hook_is_off(path):
        return None
    before = read(path).replace("\r\n", "\n") if os.path.isfile(path) else ""
    after = text_after(event["tool_name"], tool_input, before)
    remaining = comments_in(path, after)
    spare = Counter(comment.text for comment in comments_in(path, before))
    added = []
    for comment in remaining:
        if spare[comment.text]:
            spare[comment.text] -= 1
        else:
            added.append(comment)
    if added:
        listed = "; ".join("line %d, %s: %s" % (c.line, c.problem, c.text[:80]) for c in added[:5])
        return {"permissionDecision": "deny",
                "permissionDecisionReason": "This adds %d comment(s), and code carries none (%s). %s Write it again "
                                            "without them." % (len(added), listed, WHERE_A_REASON_GOES)}
    if remaining:
        return {"additionalContext": "%s still holds %d comment(s), the first at line %d. A file you change ends up "
                                     "with none: before you finish, clear the whole file, and move a reason recorded "
                                     "nowhere else to an ADR or the ticket first."
                                     % (path, len(remaining), remaining[0].line)}
    return None


def hook():
    try:
        decision = answer(json.load(sys.stdin))
    except (ValueError, KeyError, TypeError, OSError, Unreadable):
        return 0
    if decision:
        print(json.dumps({"hookSpecificOutput": {"hookEventName": "PreToolUse", **decision}}))
    return 0


def main():
    parser = argparse.ArgumentParser(description="Fail when a file changed since the merge base with main holds a comment.")
    parser.add_argument("--base", help="the branch to compare with, instead of %s" % " or ".join(BASES))
    parser.add_argument("--files", nargs="+", metavar="FILE", help="list the comments in these files, changed or not")
    parser.add_argument("--hook", action="store_true", help="answer a PreToolUse event read on stdin")
    arguments = parser.parse_args()
    if arguments.hook:
        return hook()
    if arguments.files:
        return list_comments(arguments.files)
    return check(os.environ.get("CHECK_ROOT") or os.getcwd(), (arguments.base,) if arguments.base else BASES)


def list_comments(paths):
    status = 0
    for path in paths:
        try:
            comments = comments_in(path, read(path)) if may_hold_comments(path) else []
        except (Unreadable, OSError) as error:
            print("%s: cannot be read: %s" % (path, error))
            status = 1
            continue
        for comment in comments:
            print("%s:%d: %s: %s" % (path, comment.line, comment.problem, comment.text[:80]))
            status = 1
    return status


if __name__ == "__main__":
    sys.exit(main())
