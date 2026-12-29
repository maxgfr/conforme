#!/usr/bin/env python3
"""Find credentials written in clear in the tool settings a repository tracks.

Usage: tracked_secrets.py <project_root>

Reads every tracked JSON, JSONC, TOML and YAML file in a dot directory
(`.codex/config.toml`, `.cursor/mcp.json`, ...), plus the root `.mcp.json`,
`opencode.json(c)` and `kilo.json(c)`, and reports each key that names a
credential and holds a literal string, in the arguments of a command too
(`"args": ["--token", "..."]`). A reference (`${VAR}`, `${env:VAR}`,
`{env:VAR}`, `$VAR`) is fine, and so are the keys that name a variable, a header
or a format (`bearer_token_env_var`, `api_key_header`, ...). The value is never
printed.

Exits 0 when no literal is found, 1 when one is, 2 when nothing could be
checked (not a git repository, no such file). Standard library only.
"""

import os
import re
import subprocess
import sys

FILES = re.compile(
    r"^\.[^/]+/.*\.(jsonc?|toml|ya?ml)$|^\.mcp\.json$|^(opencode|kilo)\.jsonc?$"
)
# The words `conforme check` looks for in the source (src/validate.rs).
CREDENTIAL = re.compile(r"key|token|secret|password|passwd|auth|credential", re.I)
# Keys that hold a variable's name, a header's name or a format.
NAMES = re.compile(r"(_env|_env_var|_format|_header)$", re.I)
PAIR = re.compile(
    r"""(?P<key>"[^"]+"|'[^']+'|[A-Za-z0-9_.-]+)\s*[:=]\s*(?P<value>"(?:[^"\\]|\\.)*"|'[^']*')"""
)
# YAML also takes a value with no quotes.
PLAIN = re.compile(
    r"""^\s*(?:-\s+)?(?P<key>"[^"]+"|'[^']+'|[A-Za-z0-9_.-]+)\s*:\s+(?P<value>[^\s"'#&*|>\[{].*?)\s*(?:\s\#.*)?$"""
)
# Settings that share a credential's name: `id-token: write`, `secrets: inherit`.
SETTING = re.compile(r"(true|false|null|~|[\d.]+|read|write|none|inherit)$", re.I)
REFERENCE = re.compile(r"\$\{|\{env:|^\$[A-Za-z_]")


# The same rules as `secret_args` in src/validate.rs. An option's name must end
# with one of these: `--max-tokens`, `--auth-type` and `--token-file` do not.
OPTION = re.compile(
    r"(token|secret|password|passwd|passphrase|credentials?|authorization|"
    r"(api|access|auth|private|secret)[-_]?key|license[-_]key)$",
    re.I,
)
VARIABLE_KEY = re.compile(r"[A-Z0-9_]*(?<!PUBLIC)_KEY$")
SWITCH = re.compile(r"-*(no|with|use|require|allow|enable|disable|show|print|skip)[-_]", re.I)
# A reference, a file or an address to read it from, a placeholder, a variable's
# name (`--token GITHUB_TOKEN`) or a plain setting.
NOT_CLEAR = re.compile(
    r"$|.*(\$\{|\{env:|\{\{|\$\(|://)|[$%<\[@/~.-]|[\d.]+$|[A-Z\d]*_[A-Z\d_]*$|[xX*…-]+$|"
    r"(?i:(true|false|null|none|read|write|inherit|bearer|basic)$|"
    r"your|replace|change|insert|example|placeholder|"
    r".*\.(json|pem|key|txt|env|ya?ml|toml|crt|p12)$)"
)
TOKEN = re.compile(
    r"(?=.*\d)(?=.{20})(sk-|gh[posu]_|github_pat_|glpat-|xox[bp]-|AKIA|AIza|hf_|ntn_|figd_|npm_|pypi-)[\w.-]+$",
    re.A,
)
ARGS = re.compile(r"""(?<![\w-])["']?(?:args|command|cmd)["']?\s*[:=](?:\s*(?P<open>\[))?""")
# One entry of a list: quoted, or plain in YAML; or what ends the list.
ENTRY = re.compile(
    r"""(?P<skip>\s+|,|//[^\n]*|\#[^\n]*)|"(?P<double>(?:[^"\\]|\\.)*)"|'(?P<single>[^']*)'|(?P<plain>[^\s,\]"'][^,\]\n]*)"""
)
LINE_END = re.compile(r"[ \t]*(#[^\n]*)?\n")
BLOCK_ENTRY = re.compile(r"""[ \t]*-[ \t]+(?P<value>"(?:[^"\\]|\\.)*"|'[^']*'|[^\n]*?)[ \t]*(?:[ \t]\#[^\n]*)?(?:\n|$)""")


def is_secret_option(name):
    return not SWITCH.match(name) and bool(OPTION.search(name) or VARIABLE_KEY.match(name))


def is_clear(value):
    value = re.sub(r"^(bearer|basic)\s+", "", value.strip().strip("\"'"), flags=re.I)
    return not NOT_CLEAR.match(value)


def lists(text, yaml):
    """Each list of arguments, as (offset, value) pairs."""
    for start in ARGS.finditer(text):
        at, entries = start.end(), []
        if start["open"]:
            while entry := ENTRY.match(text, at):
                if not entry["skip"]:
                    value = entry["double"] or entry["single"] or entry["plain"] or ""
                    entries.append((at, value.strip()))
                at = entry.end()
        elif yaml and (line := LINE_END.match(text, at)):
            at = line.end()
            while entry := BLOCK_ENTRY.match(text, at):
                entries.append((at, entry["value"].strip("\"'")))
                at = entry.end()
        yield entries


def secret_args(entries):
    previous = ""
    for number, (at, arg) in enumerate(entries, 1):
        # The argument after `--token` is its value whatever it holds: a base64
        # token ends with `=`, a password may contain one.
        if is_secret_option(previous) and is_clear(arg):
            yield at, previous
            previous = ""
            continue
        name, equals, rest = arg.partition("=")
        named = bool(equals and name and not re.search(r"[\s/:?]", name))
        option, value = (name, rest) if named else (previous, arg)
        previous = arg if arg.startswith("-") and not named else ""
        if option and is_secret_option(option) and is_clear(value):
            yield at, option
            continue
        header, colon, rest = value.partition(":")
        is_header = option in ("--header", "--headers", "-H") or rest.startswith(" ")
        if colon and is_header and is_secret_option(header.strip()) and is_clear(rest):
            yield at, header.strip()
            continue
        query = re.findall(r"[?&]([^=&#]+)=([^&#]*)", value) if "://" in value else []
        named_in_url = [n for n, v in query if is_secret_option(n) and is_clear(v)]
        if named_in_url:
            yield at, named_in_url[0]
        elif TOKEN.match(value):
            yield at, f"argument {number}"


def pairs(line, yaml):
    for pair in PAIR.finditer(line):
        yield pair["key"], pair["value"][1:-1]
    plain = PLAIN.match(line) if yaml else None
    if plain and not SETTING.match(plain["value"]):
        yield plain["key"], plain["value"]


def literals(text, yaml):
    for number, line in enumerate(text.split("\n"), 1):
        for key, value in pairs(line, yaml):
            key = key.strip("\"'")
            if not CREDENTIAL.search(key) or NAMES.search(key) or not value.strip():
                continue
            # A Codex marketplace entry's install policy, not a credential.
            if key == "authentication" and value.startswith("ON_"):
                continue
            if not REFERENCE.search(value):
                yield number, key
    for entries in lists(text, yaml):
        for at, name in secret_args(entries):
            yield text.count("\n", 0, at) + 1, name


def main(argv):
    if len(argv) != 2:
        print(__doc__)
        return 2
    root = argv[1]
    listed = subprocess.run(
        ["git", "-C", root, "ls-files", "-z"], capture_output=True, text=True
    )
    if listed.returncode:
        print(f"nothing checked: {listed.stderr.strip()}")
        return 2
    files = [f for f in listed.stdout.split("\0") if FILES.search(f)]
    checked, found = 0, 0
    for name in files:
        try:
            with open(os.path.join(root, name), encoding="utf-8") as handle:
                text = handle.read()
        except FileNotFoundError:  # deleted, not committed yet
            continue
        checked += 1
        for number, key in literals(text, name.endswith((".yml", ".yaml"))):
            found += 1
            print(f"{name}:{number}: {key} holds a literal value")
    if not checked:
        print("nothing checked: no tool settings file is tracked")
        return 2
    print(f"{checked} file(s) read, {found} literal credential(s)")
    return 1 if found else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
