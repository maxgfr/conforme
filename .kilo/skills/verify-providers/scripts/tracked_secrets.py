#!/usr/bin/env python3
"""Find credentials written in clear in the tool settings a repository tracks.

Usage: tracked_secrets.py <project_root>

Reads every tracked JSON, JSONC, TOML and YAML file in a dot directory
(`.codex/config.toml`, `.cursor/mcp.json`, ...), plus the root `.mcp.json`,
`opencode.json(c)` and `kilo.json(c)`, and reports each key that names a
credential and holds a literal string. A reference (`${VAR}`, `${env:VAR}`,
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
