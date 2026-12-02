#!/usr/bin/env python3
"""Check that every tool's copy of every skill matches the source after a sync.

Usage: skills_conformity.py <project_root> [--source <skills dir>] [--nested]

The source skills directory defaults to `.claude/skills`. `--nested` also reads
the source's skills nested in folders without a `SKILL.md`
(`group/<name>/SKILL.md`), for a source tool that loads them (Codex, Grok Build,
OpenCode, Kilo); every copy holds them flat. Every other directory
holding `<name>/SKILL.md` folders (`.cursor/skills`, `.agents/skills`,
`.gemini/skills`, ...) is a copy. For each source skill and each copy root:

- MISSING      the copy has no `<name>/SKILL.md`
- NAME         the copy's `name` is not its folder name
- DESCRIPTION  the copy has no `description`, or one over 1024 characters
- BODY         the copy's instructions differ from the source's
- BUNDLE       a bundled file (script, reference) is missing or differs
- EXTRA        the copy bundles a file the source does not have
- STALE        the copy root has a skill conforme generated (it holds the
               `.conforme` marker) that the source no longer has: sync should
               have deleted it
- MISSING MARK a copy of a source skill lacks the `.conforme` marker, so
               conforme could not delete it once the skill leaves the source
- UNMANAGED    the copy root has a skill without the marker that the source
               does not have: written by hand in that tool (warning)

Plugins: a source folder holding `.claude-plugin/plugin.json` is a plugin
bundle, and its `skills/` are the plugin's skills, sources too. A copy root
whose parent folder holds a plugin manifest (`.vibe/plugins/<p>/skills`,
`.codex/plugins/<p>/skills`, `.agents/plugins/<p>/skills`) is that plugin's
copy and is compared with its skills alone. Every other copy root holds the
plugins' skills flat too, the tool getting them as its own, except one whose
tool holds them in its bundles (`BUNDLE_TOOL_ROOTS`); in `.agents/skills`,
shared by Codex and Antigravity (bundles) with Zed (flat), they are required
only when Zed is in the project (`.rules`).

Exits 1 when any finding but UNMANAGED is reported, and 2 when nothing could
be checked (bad arguments, no source skill, no copy root). Standard library
only.
"""

import os
import re
import sys

SKIP_DIRS = {".git", "node_modules", "target", "worktrees"}
METADATA = {"agents/openai.yaml", ".conforme"}
MAX_DESCRIPTION = 1024
# Where a folder is a plugin bundle (Claude Code, Agent Plugins / Vibe / Codex,
# Antigravity).
MANIFESTS = (
    ".claude-plugin/plugin.json",
    "plugin.json",
    ".codex-plugin/plugin.json",
    ".antigravity-plugin/plugin.json",
    ".gemini-plugin/plugin.json",
)
# Skills roots of tools that hold plugins in bundles: their own skills root
# gets no plugin skill.
BUNDLE_TOOL_ROOTS = {".vibe/skills"}
# The skills root shared with Zed, which gets plugin skills flat.
SHARED_ROOT = ".agents/skills"


def is_bundle(folder):
    return any(os.path.isfile(os.path.join(folder, m)) for m in MANIFESTS)


def kebab(name):
    return re.sub(r"[^a-z0-9]+", "-", name.lower()).strip("-")


def split_frontmatter(text):
    """Return (fields, body) for a `---` frontmatter; values are plain strings."""
    lines = text.split("\n")
    if not lines or lines[0].strip() != "---":
        return {}, text.strip()
    try:
        end = next(i for i in range(1, len(lines)) if lines[i].strip() == "---")
    except StopIteration:
        return {}, text.strip()
    fields, key = {}, None
    for line in lines[1:end]:
        match = re.match(r"^([A-Za-z0-9_-]+):\s*(.*)$", line)
        if match and not line.startswith((" ", "\t")):
            key, value = match.group(1), match.group(2).strip()
            fields[key] = "" if value in (">", ">-", "|", "|-") else value
        elif key and line.strip():
            fields[key] = (fields[key] + " " + line.strip()).strip()
    for key, value in fields.items():
        if len(value) >= 2 and value[0] == value[-1] and value[0] in "'\"":
            fields[key] = value[1:-1]
    return fields, "\n".join(lines[end + 1 :]).strip()


def bundled(skill_dir):
    """Text files bundled in a skill folder, by relative path."""
    files = {}
    for dirpath, dirnames, filenames in os.walk(skill_dir):
        dirnames[:] = [
            d for d in dirnames if not os.path.exists(os.path.join(dirpath, d, "SKILL.md"))
        ]
        for filename in filenames:
            path = os.path.join(dirpath, filename)
            rel = os.path.relpath(path, skill_dir).replace(os.sep, "/")
            if rel == "SKILL.md" or rel in METADATA or filename == ".DS_Store":
                continue
            try:
                with open(path, encoding="utf-8") as handle:
                    files[rel] = handle.read()
            except UnicodeDecodeError:
                pass
    return files


def skills_in(root):
    """`{folder name: folder path}` for the `<name>/SKILL.md` folders of a root."""
    found = {}
    if os.path.isdir(root):
        for entry in sorted(os.listdir(root)):
            path = os.path.join(root, entry)
            if os.path.isfile(os.path.join(path, "SKILL.md")):
                found[entry] = path
    return found


def source_skills_in(root):
    """Like `skills_in`, also reading the skills nested in folders that hold no
    `SKILL.md` (`group/<name>/SKILL.md`), as Codex, Grok Build, OpenCode and Kilo do:
    breadth first, the shallower skill winning a name, as conforme reads them.
    Each copy holds them flat (`<name>/SKILL.md`)."""
    found = skills_in(root)
    frontier = [root] if os.path.isdir(root) else []
    while frontier:
        deeper = []
        for directory in frontier:
            for entry in sorted(os.listdir(directory)):
                path = os.path.join(directory, entry)
                if not os.path.isdir(path) or os.path.islink(path):
                    continue
                if os.path.isfile(os.path.join(path, "SKILL.md")):
                    continue
                for name, skill in skills_in(path).items():
                    found.setdefault(name, skill)
                deeper.append(path)
        frontier = deeper
    return found


def copy_roots(project, source):
    roots = set()
    for dirpath, dirnames, filenames in os.walk(project):
        dirnames[:] = [d for d in dirnames if d not in SKIP_DIRS]
        if "SKILL.md" in filenames:
            root = os.path.dirname(dirpath)
            if os.path.basename(root) == "skills":
                roots.add(root)
            dirnames[:] = []
    roots.discard(source)
    return sorted(roots)


def parse_args(argv):
    """`(project, source_rel, nested)`, or None when the arguments are not usable."""
    args = argv[1:]
    nested = "--nested" in args
    args = [arg for arg in args if arg != "--nested"]
    source_rel = ".claude/skills"
    if "--source" in args:
        at = args.index("--source")
        if at + 1 >= len(args):
            return None
        source_rel = args[at + 1]
        del args[at : at + 2]
    if len(args) != 1:
        return None
    return os.path.abspath(args[0]), source_rel, nested


def main(argv):
    parsed = parse_args(argv)
    if parsed is None:
        print(__doc__)
        return 2
    project, source_rel, nested = parsed
    if not os.path.isdir(project):
        print(f"not a directory: {project}")
        return 2
    source = os.path.join(project, source_rel)
    source_skills = source_skills_in(source) if nested else skills_in(source)
    if not source_skills:
        print(f"no skill in {source_rel}")
        return 2

    def described(skills):
        out = {}
        for folder, path in skills.items():
            with open(os.path.join(path, "SKILL.md"), encoding="utf-8") as handle:
                fields, body = split_frontmatter(handle.read())
            out[kebab(fields.get("name") or folder)] = (body, bundled(path))
        return out

    expected = described(source_skills)
    # The source's plugin bundles and their skills.
    plugin_skills = {}
    if os.path.isdir(source):
        for entry in sorted(os.listdir(source)):
            bundle = os.path.join(source, entry)
            if os.path.isfile(os.path.join(bundle, ".claude-plugin", "plugin.json")):
                plugin_skills[entry] = described(skills_in(os.path.join(bundle, "skills")))
    flat_plugin_skills = {}
    for skills in plugin_skills.values():
        for name, skill in skills.items():
            flat_plugin_skills.setdefault(name, skill)

    errors, warnings = [], []
    roots = [
        root
        for root in copy_roots(project, source)
        if not root.startswith(source + os.sep)
    ]
    zed = os.path.exists(os.path.join(project, ".rules"))
    for root in roots:
        rel_root = os.path.relpath(root, project)
        copies = skills_in(root)
        bundle = os.path.dirname(root)
        optional = {}
        if is_bundle(bundle):
            # A plugin's copy: its skills alone (none when the plugin left).
            root_expected = plugin_skills.get(os.path.basename(bundle), {})
        elif rel_root in BUNDLE_TOOL_ROOTS:
            root_expected = expected
        elif rel_root == SHARED_ROOT and not zed:
            root_expected, optional = expected, flat_plugin_skills
        else:
            root_expected = {**flat_plugin_skills, **expected}
        for name, (body, files) in root_expected.items():
            where = f"{rel_root}/{name}"
            if name not in copies:
                errors.append(f"MISSING      {where}/SKILL.md")
                continue
            with open(os.path.join(copies[name], "SKILL.md"), encoding="utf-8") as handle:
                fields, copy_body = split_frontmatter(handle.read())
            if not os.path.isfile(os.path.join(copies[name], ".conforme")):
                errors.append(f"MISSING MARK {where}/.conforme")
            if fields.get("name", name) != name:
                errors.append(f"NAME         {where}: name '{fields.get('name')}'")
            description = fields.get("description", "")
            if not description or len(description) > MAX_DESCRIPTION:
                errors.append(f"DESCRIPTION  {where}: {len(description)} characters")
            if copy_body != body:
                errors.append(f"BODY         {where}: instructions differ from the source")
            copy_files = bundled(copies[name])
            for rel, content in files.items():
                if copy_files.get(rel) != content:
                    errors.append(f"BUNDLE       {where}/{rel}: missing or different")
            for rel in sorted(set(copy_files) - set(files)):
                errors.append(f"EXTRA        {where}/{rel}: not in the source")
        for name in sorted(set(copies) - set(root_expected) - set(optional)):
            if os.path.isfile(os.path.join(copies[name], ".conforme")):
                errors.append(f"STALE        {rel_root}/{name}: generated, not in the source")
            else:
                warnings.append(f"UNMANAGED    {rel_root}/{name}: not in the source, no marker")

    print(f"source {source_rel}: {len(expected)} skill(s); {len(roots)} copy root(s)")
    if not roots:
        # Nothing was compared: a pass here would prove nothing.
        print("no copy root: no tool holds a copy of the source skills")
        return 2
    for root in roots:
        print(f"  {os.path.relpath(root, project)}")
    for line in errors + warnings:
        print(line)
    if not errors and not warnings:
        print("every copy matches the source")
    return 1 if errors else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
