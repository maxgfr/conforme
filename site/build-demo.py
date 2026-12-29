#!/usr/bin/env python3
"""Write site/demo.json: what conforme really writes, for every pair of tools.

Usage: python3 site/build-demo.py [path to the conforme binary]

A small Claude Code project is migrated to each tool, then synced from it to
each of the others. The page shows these files as they are: nothing in the demo
is written by hand.
"""

import json
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parent

# id, name on the page, a directory that makes conforme detect the tool.
TOOLS = [
    ("claude", "Claude Code", ".claude"),
    ("grok", "Grok Build", ".cursor"),
    ("copilot", "GitHub Copilot", ".github/instructions"),
    ("devin", "Devin Desktop", ".devin"),
    ("kiro", "Kiro", ".kiro"),
    ("antigravity", "Antigravity CLI", ".agents/rules"),
    ("zoocode", "Zoo Code", ".roo"),
    ("codex", "Codex CLI", ".codex"),
    ("opencode", "OpenCode", ".opencode"),
    ("gemini", "Gemini CLI", ".gemini"),
    ("zed", "Zed", ".zed"),
    ("vibe", "Mistral Vibe", ".vibe"),
    ("kilo", "Kilo Code", ".kilo"),
    ("deepseek", "DeepSeek Harness", ".dsh"),
]

SAMPLE = {
    "CLAUDE.md": "# Acme web app\n\nRun `npm test` before you commit.\n",
    ".claude/rules/typescript.md": (
        '---\npaths:\n  - "**/*.ts"\n---\n\n'
        "- Use strict TypeScript\n- Prefer interfaces over type aliases\n"
    ),
    ".claude/skills/deploy/SKILL.md": (
        "---\nname: deploy\ndescription: Deploy the app to production\n"
        "disable-model-invocation: true\n---\n\nRun `npm run build && npm run deploy`.\n"
    ),
    ".claude/agents/reviewer.md": (
        "---\nname: reviewer\ndescription: Review changes for bugs\n"
        "tools: Read, Grep\n---\n\nReview the diff. Report bugs only.\n"
    ),
    ".mcp.json": json.dumps(
        {
            "mcpServers": {
                "github": {
                    "type": "http",
                    "url": "https://api.githubcopilot.com/mcp/",
                    "headers": {"Authorization": "Bearer ${GITHUB_TOKEN}"},
                }
            }
        },
        indent=2,
    )
    + "\n",
}


def files(root):
    """Text of every file, without conforme's own markers and config."""
    return {
        str(path.relative_to(root)): path.read_text()
        for path in sorted(root.rglob("*"))
        if path.is_file() and path.name not in (".conforme", ".conformerc.toml")
    }


def run(binary, *args):
    result = subprocess.run([binary, *args], capture_output=True, text=True)
    if result.returncode != 0:
        sys.exit(f"conforme {' '.join(args)} failed:\n{result.stdout}{result.stderr}")


def main():
    binary = sys.argv[1] if len(sys.argv) > 1 else "conforme"
    version = subprocess.run(
        [binary, "--version"], capture_output=True, text=True, check=True
    ).stdout.split()[-1]
    texts, index = [], {}

    def ref(text):
        if text not in index:
            index[text] = len(texts)
            texts.append(text)
        return index[text]

    def refs(found):
        return [[path, ref(text)] for path, text in found.items()]

    sources, outputs = {}, {}
    with tempfile.TemporaryDirectory() as tmp:
        for source, _, _ in TOOLS:
            project = Path(tmp) / source
            for name, text in SAMPLE.items():
                path = project / name
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_text(text)
            if source != "claude":
                run(binary, "migrate", "--source", "claude", "--output", source, "-C", str(project))
                # What the tool cannot hold stays in Claude Code's files: not its own.
                for name in SAMPLE:
                    (project / name).unlink(missing_ok=True)
            before = files(project)
            sources[source] = refs(before)
            outputs[source] = {}
            for target, _, marker in TOOLS:
                if target == source:
                    continue
                copy = Path(tmp) / f"{source}-{target}"
                shutil.copytree(project, copy)
                (copy / marker).mkdir(parents=True, exist_ok=True)
                run(binary, "sync", "--from", source, "--only", target, "-C", str(copy))
                # A file both tools read (AGENTS.md, .agents/skills) is not
                # written again, yet it is one of the target's files.
                own = SAMPLE if target == "claude" else dict(outputs["claude"].get(target, []))
                outputs[source][target] = refs(
                    {p: t for p, t in files(copy).items() if before.get(p) != t or p in own}
                )
                shutil.rmtree(copy)

    demo = {
        "version": version,
        "tools": [[tool, name] for tool, name, _ in TOOLS],
        "sources": sources,
        "outputs": outputs,
        "texts": texts,
    }
    (HERE / "demo.json").write_text(json.dumps(demo, separators=(",", ":")) + "\n")
    print(f"conforme {version}: {len(TOOLS)} tools, {len(texts)} distinct files")


if __name__ == "__main__":
    main()
