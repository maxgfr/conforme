# What to check for each adapter

Read with `docs/providers/<tool>.md`, `src/adapters/<tool>.rs` and the tool's generators in `src/skills.rs` and `src/mcp.rs`.

## What the tool reads (each line: a value or "not supported", with its proof)

For each field, also note whether it is optional and what it defaults to: `read()` must accept a file that leaves it out.

- **Rules**: directory, extension, recursive or not, frontmatter fields and types, activation values.
- **Skills**: every directory it loads them from, shared ones such as `.agents/skills` included; `SKILL.md` keys, name characters and length, description length; bundled files; how a skill is made manual; reserved names.
- **Agents**: directory, extension, keys and accepted values (tool names, model ids), built-in names.
- **MCP**: file, top-level key, transport values, URL key, env and headers keys, variable syntax, project or user scope, and what a project entry does to a user entry of the same name.
- **Instruction file**: `AGENTS.md`, `CLAUDE.md`, `GEMINI.md`, `.rules`, and their fallback order.
- **Plugins**: bundle directory and manifests (which wins), manifest keys and types, components a bundle holds, how a bundle's agents are named without valid frontmatter, the marketplace file and the setting that enables a plugin, which other tools' plugin settings it reads.
- **Hooks**: file and shape (matcher groups or flat), event names from the source (an unknown one may be ignored silently or reject the whole file), matcher syntax and tool names, timeout unit, working directory and plugin-root variable, which other tools' hook files it runs itself.
- **Trust**: what loads only in a trusted folder.

## What conforme does with it

- **Consumed**: the tool reads every file `generate()` writes, at that path. Otherwise stop writing it and let `sync` warn that the feature is skipped.
- **Round trip**: `read()` parses back all that `generate()` writes, bundled files included, and the layouts the tool reads that conforme does not write (nested directories, flat files, other spellings).
- **Source files**: what `read()` loads outside the managed directories is returned by `source_files()` exactly when it is read, and listed in `watch::source_locations`.
- **The user's files**: orphan cleanup deletes the top-level files of a `managed_directories()` entry that carry its suffix and were not generated. The suffix must be one only conforme writes there, a directory the user writes the same kind of file in must not be listed, and a skills root is a `ManagedDir::subdirs`.
- **Merged settings**: MCP and settings files are merged (`is_shared_file()`, no gitignore pattern, JSON through `json_settings`), keep the tool's own keys, and stay untouched when the source has no server.
- **Accepted values**: keys the tool requires are there, and nothing is copied verbatim from another tool that this one refuses.
- **Blank output**: an empty config yields no file, a full one no blank file.
- **Warnings**: a value the tool will not use as written (a variable it does not expand, a reserved or built-in name, a file it refuses) is named by `warnings()`, with advice that works upstream.

After the adapters, take the same questions by command (`watch`, `detect`, `gitignore`, `validate`, `status`/`check`/`diff`, `add`, `migrate`) across all of them: this second cut has found what the first missed.
