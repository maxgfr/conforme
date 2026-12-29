//! Hooks: commands a tool runs on its lifecycle events
//! ([`NormalizedHook`]), in each tool's format.
//!
//! The normalized event and matcher use Claude Code's vocabulary
//! (https://code.claude.com/docs/en/hooks). Every format carries what it can
//! express, and reports the rest. A hook script receives each tool's own JSON
//! on stdin and blocks an action its own way, so a hook translated from
//! another tool is only as safe as its script's handling of that payload: the
//! tools that get a translated hook warn about it.

use anyhow::{Context, Result};
use serde_json::{json, Map, Value};

use crate::config::NormalizedHook;

/// Claude Code's events a matcher applies to.
const TOOL_EVENTS: &[&str] = &[
    "PreToolUse",
    "PostToolUse",
    "PostToolUseFailure",
    "PermissionRequest",
];

/// `${CLAUDE_PLUGIN_ROOT}` / `${CLAUDE_PLUGIN_DATA}` (Claude Code) and
/// `${PLUGIN_ROOT}` / `${PLUGIN_DATA}` (Vibe, Antigravity, the Agent Plugins
/// spec) name the same folders: normalized to the latter.
pub fn normalize_root(command: &str) -> String {
    command
        .replace("${CLAUDE_PLUGIN_ROOT}", "${PLUGIN_ROOT}")
        .replace("${CLAUDE_PLUGIN_DATA}", "${PLUGIN_DATA}")
}

/// [`normalize_root`] spelled for Claude Code.
pub fn claude_root(command: &str) -> String {
    command
        .replace("${PLUGIN_ROOT}", "${CLAUDE_PLUGIN_ROOT}")
        .replace("${PLUGIN_DATA}", "${CLAUDE_PLUGIN_DATA}")
}

/// Claude Code's reference to the project's folder in a hook, which no other
/// tool sets for a project hook.
const PROJECT_DIR: &str = "${CLAUDE_PROJECT_DIR}";

/// The same folder for the others: Codex's own examples resolve a script
/// "from the git root" this way (https://learn.chatgpt.com/docs/hooks).
const GIT_ROOT: &str = "$(git rev-parse --show-toplevel)";

/// `command` with the project's folder spelled for a tool other than Claude
/// Code.
fn git_root(command: &str) -> String {
    command
        .replace(PROJECT_DIR, GIT_ROOT)
        .replace("$CLAUDE_PROJECT_DIR", GIT_ROOT)
}

/// [`git_root`] reversed.
fn claude_project_dir(command: &str) -> String {
    command.replace(GIT_ROOT, PROJECT_DIR)
}

/// The folder Antigravity runs a project hook in: "relative `command` paths
/// resolve relative to the directory containing `hooks.json`, which is
/// `.agents/` here" (https://antigravity.google/docs/hooks/). Every other tool
/// starts at the project's.
const LEAVE_AGENTS_DIR: &str = "cd .. && ";

/// A command written to run in `.agents/`, for the tools that run it elsewhere.
const ENTER_AGENTS_DIR: &str = "cd \"${CLAUDE_PROJECT_DIR}/.agents\" && ";

/// A plugin hook's command for Antigravity, which runs it with "their working
/// directory (`cwd`) set to `<plugin-root>`" and asks for "relative paths
/// (such as `node ./scripts/policy.mjs`) rather than `${PLUGIN_ROOT}`"
/// (https://antigravity.google/docs/build-plugins/); `agy plugin validate
/// --strict` fails on `${PLUGIN_ROOT}` there since 1.5.6.
pub fn plugin_relative(command: &str) -> String {
    command
        .replace("${PLUGIN_ROOT}/", "./")
        .replace("${PLUGIN_ROOT}", ".")
}

/// An Antigravity plugin hook's command read back: a `./` path, relative to
/// the plugin root, becomes `${PLUGIN_ROOT}/` again.
pub fn plugin_rooted(command: &str) -> String {
    let mut out = String::with_capacity(command.len());
    let mut previous: Option<char> = None;
    let mut rest = command;
    while let Some(c) = rest.chars().next() {
        let at_word_start = previous.is_none_or(|p| {
            p.is_whitespace() || matches!(p, '"' | '\'' | '=' | '(' | ';' | '&' | '|')
        });
        if at_word_start && rest.starts_with("./") {
            out.push_str("${PLUGIN_ROOT}/");
            rest = &rest[2..];
            previous = Some('/');
            continue;
        }
        out.push(c);
        previous = Some(c);
        rest = &rest[c.len_utf8()..];
    }
    out
}

/// The tool names of a Claude Code matcher: "`Edit|Write` or `Edit, Write`
/// match either tool" (https://code.claude.com/docs/en/hooks).
fn matcher_names(matcher: &str) -> Vec<&str> {
    matcher.split(['|', ',']).map(str::trim).collect()
}

/// A Claude Code matcher for a tool that has only the `|` form: Codex and
/// Copilot take `Edit, Write` for a regular expression
/// (`codex-rs/hooks/src/engine/matcher.rs`;
/// https://docs.github.com/en/copilot/reference/hooks-reference). Only a list
/// of names is respelled ("Only letters, digits, `_`, `-`, spaces, `,`, and
/// `|`", https://code.claude.com/docs/en/hooks), never a pattern.
fn piped_matcher(matcher: &str) -> String {
    let is_list = matcher
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || "_- ,|".contains(c));
    if is_list && matcher.contains(',') {
        let names = matcher_names(matcher);
        names
            .into_iter()
            .filter(|name| !name.is_empty())
            .collect::<Vec<_>>()
            .join("|")
    } else {
        matcher.to_string()
    }
}

/// The warning for a hook narrowed by Claude Code's `if`, which `tool` lacks.
fn condition_warning(hook: &NormalizedHook, owner: &str, tool: &str) -> Option<String> {
    let condition = hook.condition.as_ref()?;
    Some(format!(
        "{owner}: hook {} is not written: {tool} has no `if` filter, so it would run on more \
         than {condition}",
        hook.name
    ))
}

/// `PreToolUse` → `pre-tool-use`, for a hook's generated name.
fn kebab(event: &str) -> String {
    let mut out = String::new();
    for (i, c) in event.chars().enumerate() {
        if c.is_ascii_uppercase() && i > 0 {
            out.push('-');
        }
        out.push(c.to_ascii_lowercase());
    }
    out
}

/// A name for each unnamed hook: `<event>-<n>`, counted per event.
fn name_hooks(hooks: &mut [NormalizedHook]) {
    let mut counts: std::collections::BTreeMap<String, usize> = Default::default();
    for hook in hooks.iter_mut() {
        let n = counts.entry(hook.event.clone()).or_default();
        *n += 1;
        if hook.name.is_empty() {
            hook.name = format!("{}-{n}", kebab(&hook.event));
        }
    }
}

/// The hooks of a Claude Code `hooks` object (`{Event: [{matcher, hooks:
/// [{type: "command", command, args, if, timeout}]}]}`); a handler of another
/// type (`http`, `prompt`, …) is left out. With `args`, "`command` is resolved
/// as an executable and spawned directly", so both become one shell command.
pub fn read_claude(hooks: &Value) -> Vec<NormalizedHook> {
    let mut out = Vec::new();
    let Some(events) = hooks.as_object() else {
        return out;
    };
    for (event, groups) in events {
        for group in groups.as_array().into_iter().flatten() {
            let matcher = group
                .get("matcher")
                .and_then(Value::as_str)
                .filter(|m| !m.is_empty() && *m != "*")
                .map(str::to_string);
            for handler in group
                .get("hooks")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                if handler.get("type").and_then(Value::as_str) != Some("command") {
                    continue;
                }
                let Some(command) = handler.get("command").and_then(Value::as_str) else {
                    continue;
                };
                let command = match handler.get("args") {
                    Some(Value::Array(_)) => shell_line(command, handler),
                    _ => command.to_string(),
                };
                out.push(NormalizedHook {
                    name: String::new(),
                    event: event.clone(),
                    matcher: matcher.clone(),
                    condition: handler
                        .get("if")
                        .and_then(Value::as_str)
                        .filter(|rule| !rule.trim().is_empty())
                        .map(str::to_string),
                    command: claude_project_dir(&normalize_root(&command)),
                    timeout: handler.get("timeout").and_then(Value::as_u64),
                });
            }
        }
    }
    name_hooks(&mut out);
    out
}

/// A Claude Code `hooks` object for `hooks`, one matcher group per hook.
pub fn claude_json(hooks: &[NormalizedHook]) -> Value {
    matcher_groups(hooks, claude_root)
}

/// A `hooks` object in Claude Code's shape, one matcher group per hook, each
/// command's plugin root spelled by `root`.
fn matcher_groups(hooks: &[NormalizedHook], root: fn(&str) -> String) -> Value {
    let mut events: Map<String, Value> = Map::new();
    for hook in hooks {
        let mut handler = json!({ "type": "command", "command": root(&hook.command) });
        if let Some(condition) = &hook.condition {
            handler["if"] = json!(condition);
        }
        if let Some(timeout) = hook.timeout {
            handler["timeout"] = json!(timeout);
        }
        let mut group = Map::new();
        if let Some(matcher) = &hook.matcher {
            group.insert("matcher".into(), Value::String(matcher.clone()));
        }
        group.insert("hooks".into(), json!([handler]));
        events
            .entry(hook.event.clone())
            .or_insert_with(|| json!([]))
            .as_array_mut()
            .expect("an array")
            .push(Value::Object(group));
    }
    Value::Object(events)
}

/// The events of Codex's hooks file (`HookEventsToml` in
/// `codex-rs/protocol/src/hooks.rs`), which ignores any other key without a
/// word.
const CODEX_EVENTS: &[&str] = &[
    "PreModelRequest",
    "PostModelRequest",
    "PreToolUse",
    "PermissionRequest",
    "PostToolUse",
    "PreCompact",
    "PostCompact",
    "SessionStart",
    "SessionEnd",
    "UserPromptSubmit",
    "SubagentStart",
    "SubagentStop",
    "Stop",
    "Interrupt",
];

/// A Codex `hooks` object (Claude Code's shape) for the hooks on an event
/// Codex has, and a warning for each of the others.
pub fn codex_json(hooks: &[NormalizedHook], owner: &str) -> (Option<Value>, Vec<String>) {
    let (kept, warnings) = on_events(hooks, CODEX_EVENTS, owner, "Codex");
    let json = (!kept.is_empty()).then(|| matcher_groups(&kept, |c| git_root(&claude_root(c))));
    (json, warnings)
}

/// A Codex plugin bundle's `hooks` object: [`codex_json`], with the plugin
/// root spelled `${PLUGIN_ROOT}` / `${PLUGIN_DATA}`. Codex sets those for a
/// plugin hook, and `CLAUDE_PLUGIN_ROOT` / `CLAUDE_PLUGIN_DATA` only "For
/// OOTB compat with existing plugins" (`codex-rs/hooks/src/engine/discovery.rs`,
/// rust-v0.177.4); [`read_claude`] reads either back as `${PLUGIN_ROOT}`.
pub fn codex_plugin_json(hooks: &[NormalizedHook], owner: &str) -> (Option<Value>, Vec<String>) {
    let (kept, warnings) = on_events(hooks, CODEX_EVENTS, owner, "Codex");
    let json = (!kept.is_empty()).then(|| matcher_groups(&kept, |c| git_root(&normalize_root(c))));
    (json, warnings)
}

/// The hooks on one of `events`, their matcher in the `|` form
/// ([`piped_matcher`]), and a warning for each one `tool` cannot run.
fn on_events(
    hooks: &[NormalizedHook],
    events: &[&str],
    owner: &str,
    tool: &str,
) -> (Vec<NormalizedHook>, Vec<String>) {
    let mut kept = Vec::new();
    let mut warnings = Vec::new();
    for hook in hooks {
        if let Some(warning) = condition_warning(hook, owner, tool) {
            warnings.push(warning);
        } else if events.contains(&hook.event.as_str()) {
            kept.push(NormalizedHook {
                matcher: hook.matcher.as_deref().map(piped_matcher),
                ..hook.clone()
            });
        } else {
            warnings.push(format!(
                "{owner}: hook {} is not written: {tool} has no {} event",
                hook.name, hook.event
            ));
        }
    }
    (kept, warnings)
}

/// Copilot's events by their Claude Code name and their own (camelCase)
/// name: "Configure the event name in PascalCase (for example,
/// `SessionStart`)" selects the payload shared with VS Code and Claude Code's
/// tool names in matchers
/// (https://docs.github.com/en/copilot/reference/hooks-reference).
/// `copilot help config` (CLI 1.0.119) lists the first five; the reference
/// also documents the PascalCase `SessionEnd`, `SubagentStop`, `PreCompact`
/// (its matcher filters the trigger, "manual" or "auto", like Claude Code's)
/// and `PermissionRequest` ("use the same Claude matcher semantics as
/// `PreToolUse`"). `PostToolUseFailure` is left out, since the matcher table
/// does not list it (a Claude matcher there would be ignored), and so is
/// `SubagentStart`, which has no documented PascalCase form.
const COPILOT_EVENTS: &[(&str, &str)] = &[
    ("PreToolUse", "preToolUse"),
    ("PostToolUse", "postToolUse"),
    ("UserPromptSubmit", "userPromptSubmitted"),
    ("Stop", "agentStop"),
    ("SessionStart", "sessionStart"),
    ("SessionEnd", "sessionEnd"),
    ("SubagentStop", "subagentStop"),
    ("PreCompact", "preCompact"),
    ("PermissionRequest", "permissionRequest"),
];

/// A Copilot `hooks` object, keyed by event name with "the same schema as
/// `.github/hooks/*.json` files": one flat entry per hook (`type`,
/// `command`, `matcher`, `timeoutSec`), never Claude Code's matcher groups,
/// since in a settings file "any item-level validation error rejects the
/// whole `hooks` field" (cli-config-dir-reference, hooks-reference). A hook
/// on another event is left out with a warning.
pub fn copilot_json(hooks: &[NormalizedHook], owner: &str) -> (Option<Value>, Vec<String>) {
    let events: Vec<&str> = COPILOT_EVENTS.iter().map(|(claude, _)| *claude).collect();
    let (kept, warnings) = on_events(hooks, &events, owner, "Copilot");
    if kept.is_empty() {
        return (None, warnings);
    }
    let mut out: Map<String, Value> = Map::new();
    for hook in &kept {
        let mut entry = json!({ "type": "command", "command": git_root(&hook.command) });
        if let Some(matcher) = &hook.matcher {
            entry["matcher"] = json!(matcher);
        }
        if let Some(timeout) = hook.timeout {
            entry["timeoutSec"] = json!(timeout);
        }
        out.entry(hook.event.clone())
            .or_insert_with(|| json!([]))
            .as_array_mut()
            .expect("an array")
            .push(entry);
    }
    (Some(Value::Object(out)), warnings)
}

/// The hooks of a Copilot `hooks` object: flat entries under a Claude Code
/// or Copilot event name, and Claude Code's matcher groups, which earlier
/// conforme versions wrote there. An entry's `type` "Defaults to `"command"`
/// when omitted", an explicit `bash` wins over `command`, and `exec` runs with
/// its `args` "directly without a shell"
/// (https://docs.github.com/en/copilot/reference/hooks-reference).
pub fn read_copilot(hooks: &Value) -> Vec<NormalizedHook> {
    let mut out = Vec::new();
    let Some(events) = hooks.as_object() else {
        return out;
    };
    for (name, entries) in events {
        let Some((event, _)) = COPILOT_EVENTS
            .iter()
            .find(|(claude, copilot)| claude == name || copilot == name)
        else {
            continue;
        };
        for entry in entries.as_array().into_iter().flatten() {
            if entry.get("hooks").is_some() {
                out.extend(read_claude(&json!({ *event: [entry] })));
                continue;
            }
            if entry.get("type").is_some_and(|t| t != "command") {
                continue;
            }
            let Some(command) = ["bash", "command"]
                .iter()
                .find_map(|k| entry.get(*k).and_then(Value::as_str))
                .map(str::to_string)
                .or_else(|| {
                    let program = entry.get("exec").and_then(Value::as_str)?;
                    Some(shell_line(program, entry))
                })
            else {
                continue;
            };
            out.push(NormalizedHook {
                name: String::new(),
                event: event.to_string(),
                matcher: entry
                    .get("matcher")
                    .and_then(Value::as_str)
                    .filter(|m| !m.is_empty() && *m != "*")
                    .map(str::to_string),
                condition: None,
                command: claude_project_dir(&command),
                timeout: entry
                    .get("timeoutSec")
                    .or_else(|| entry.get("timeout"))
                    .and_then(Value::as_u64),
            });
        }
    }
    for hook in &mut out {
        hook.name.clear();
    }
    name_hooks(&mut out);
    out
}

/// Vibe's hook types for Claude Code's events (`HookType`,
/// `vibe/core/hooks/models.py`, Vibe 3.2.0): `pre_tool`, `post_tool`,
/// `post_agent`, the three Vibe's own Claude Code importer maps
/// (`_claude_hook_type`, `vibe/core/plugins/_claude.py`), and
/// `session_start` / `session_end`, which "run when a session starts,
/// resumes, is cleared or forked" and "when a session ends" (CHANGELOG
/// 3.1.1), for project hooks and plugin hooks alike (`_session_hooks`,
/// `vibe/app_server/_runtime.py`). `pre_agent` "Fires once per turn, after you
/// send a message and before the model reads it", as `UserPromptSubmit` does.
/// `pre_agent` and `post_agent` also run for subagents, so they are written
/// with `match = "main"`; `post_agent` on a subagent's name is Claude Code's
/// `SubagentStop` (https://docs.mistral.ai/vibe/code/cli/hooks).
/// `notification` has no Claude Code event of the same meaning.
const VIBE_EVENTS: &[(&str, &str)] = &[
    ("PreToolUse", "pre_tool"),
    ("PostToolUse", "post_tool"),
    ("UserPromptSubmit", "pre_agent"),
    ("Stop", "post_agent"),
    ("SubagentStop", "post_agent"),
    ("SessionStart", "session_start"),
    ("SessionEnd", "session_end"),
];

/// The `match` of Vibe's agent hooks for the main agent alone.
const VIBE_MAIN_AGENT: &str = "main";

/// The seconds Claude Code gives a command hook that sets no `timeout`, where
/// Vibe gives 60 (`_DEFAULT_HOOK_TIMEOUT`, `vibe/core/hooks/models.py`):
/// 600, except "`UserPromptSubmit` …: 30 seconds" and `SessionEnd`, whose
/// hooks "share a 1.5-second budget" (https://code.claude.com/docs/en/hooks),
/// left to Vibe.
fn claude_default_timeout(event: &str) -> Option<u64> {
    match event {
        "SessionEnd" => None,
        "UserPromptSubmit" => Some(30),
        _ => Some(600),
    }
}

/// Claude Code's session events, whose matcher is not a tool name: a
/// SessionStart source (`startup`, `resume`, `clear`, `compact`) or a
/// SessionEnd reason (https://code.claude.com/docs/en/hooks). Vibe matches
/// its own values there (`SessionStartSource` `startup`, `resume`, `clear`,
/// `fork`; `SessionEndReason` `exit`, `clear`, `other`:
/// `vibe/app_server/_host_hooks.py:75-85`, Vibe 3.2.0), which are not the
/// same set.
const SESSION_EVENTS: &[&str] = &["SessionStart", "SessionEnd"];

/// Claude Code's tool names a hook matcher commonly lists, to read a Vibe
/// `match` back.
const CLAUDE_TOOLS: &[&str] = &[
    "Bash",
    "Read",
    "Write",
    "Edit",
    "MultiEdit",
    "Grep",
    "Glob",
    "WebFetch",
    "WebSearch",
    "Task",
    "TodoWrite",
];

/// A Claude Code matcher as a Vibe `match`: one tool name, or `re:^(a|b)$`
/// for several; `None` when a name has no Vibe equivalent or the matcher is
/// a pattern, not a list of names. `Bash` is two tools: "Commands the agent
/// starts in the background go through `process_start` instead of `bash`, so
/// match both in shell guards" (https://docs.mistral.ai/vibe/code/cli/hooks).
fn vibe_match(matcher: &str) -> Option<String> {
    let names = matcher_names(matcher);
    if names
        .iter()
        .any(|n| n.is_empty() || !n.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'))
    {
        return None;
    }
    let mut tools: Vec<&str> = Vec::new();
    for name in names {
        let tool = crate::skills::vibe_tool(name)?;
        if !tools.contains(&tool) {
            tools.push(tool);
            if tool == "bash" {
                tools.push(VIBE_BACKGROUND_SHELL);
            }
        }
    }
    Some(match tools.as_slice() {
        [one] => one.to_string(),
        many => format!("re:^({})$", many.join("|")),
    })
}

/// Vibe's tool for a command started in the background.
const VIBE_BACKGROUND_SHELL: &str = "process_start";

/// Tool names Vibe retired (`RETIRED_TOOL_NAMES`, Vibe 3.2.3), which conforme
/// no longer writes but still reads back from a `match`: hand-written, or
/// from an older conforme.
const VIBE_RETIRED_TOOLS: &[(&str, &str)] = &[("grep", "Grep"), ("task", "Task")];

/// A Vibe `match` read back as a Claude Code matcher: a tool name, or a `re:`
/// list of them, anchored and in parentheses or not (Vibe's documentation
/// writes `re:bash|process_start`). Any other pattern is kept as written.
fn claude_matcher(vibe: &str) -> String {
    let list = vibe.strip_prefix("re:").map_or(vibe, |pattern| {
        let pattern = pattern.strip_prefix('^').unwrap_or(pattern);
        let pattern = pattern.strip_suffix('$').unwrap_or(pattern);
        pattern
            .strip_prefix('(')
            .and_then(|inner| inner.strip_suffix(')'))
            .unwrap_or(pattern)
    });
    let is_name = |name: &str| {
        !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    };
    if !list.split('|').all(is_name) {
        return vibe.to_string();
    }
    let mut names: Vec<String> = Vec::new();
    for vibe_name in list.split('|') {
        let claude = CLAUDE_TOOLS
            .iter()
            .find(|claude| crate::skills::vibe_tool(claude) == Some(vibe_name))
            .or_else(|| {
                VIBE_RETIRED_TOOLS
                    .iter()
                    .chain(&[(VIBE_BACKGROUND_SHELL, "Bash")])
                    .find(|(vibe, _)| *vibe == vibe_name)
                    .map(|(_, claude)| claude)
            })
            .map_or_else(|| vibe_name.to_string(), |claude| claude.to_string());
        if !names.contains(&claude) {
            names.push(claude);
        }
    }
    names.join("|")
}

/// A Vibe `hooks.toml` (`[[hooks]]` with `name`, `type`, `match`, `command`,
/// `timeout`) for the hooks it can express, and a warning for each one it
/// cannot: another event, or a matcher naming a tool Vibe does not have.
pub fn vibe_toml(hooks: &[NormalizedHook], owner: &str) -> (Option<String>, Vec<String>) {
    let mut warnings = Vec::new();
    let mut array = toml_edit::ArrayOfTables::new();
    for hook in hooks {
        if let Some(warning) = condition_warning(hook, owner, "Vibe") {
            warnings.push(warning);
            continue;
        }
        let Some((_, kind)) = VIBE_EVENTS.iter().find(|(e, _)| *e == hook.event) else {
            warnings.push(format!(
                "{owner}: hook {} is not written: Vibe has no {} event",
                hook.name, hook.event
            ));
            continue;
        };
        if let (Some(m), true) = (&hook.matcher, SESSION_EVENTS.contains(&hook.event.as_str())) {
            warnings.push(format!(
                "{owner}: hook {} is not written: its {} matcher {m} names Claude Code's values, \
                 and Vibe matches its own (session_start: startup, resume, clear, fork; \
                 session_end: exit, clear, other)",
                hook.name, hook.event
            ));
            continue;
        }
        let matcher = match &hook.matcher {
            // Claude Code ignores a matcher on these two.
            _ if ["Stop", "UserPromptSubmit"].contains(&hook.event.as_str()) => {
                Some(VIBE_MAIN_AGENT.to_string())
            }
            subagent if hook.event == "SubagentStop" => match subagent {
                Some(name) if crate::config::sanitize_name(name) == *name => Some(name.clone()),
                _ => {
                    warnings.push(format!(
                        "{owner}: hook {} is not written: Vibe's post_agent names one subagent, \
                         and a SubagentStop hook without exactly one in its matcher would run \
                         for the main agent too",
                        hook.name
                    ));
                    continue;
                }
            },
            Some(m) => match vibe_match(m) {
                Some(vibe) => Some(vibe),
                None => {
                    warnings.push(format!(
                        "{owner}: hook {} is not written: Vibe has no tool matching {m}",
                        hook.name
                    ));
                    continue;
                }
            },
            None => None,
        };
        let mut table = toml_edit::Table::new();
        table["name"] = toml_edit::value(&hook.name);
        table["type"] = toml_edit::value(*kind);
        if let Some(matcher) = matcher {
            table["match"] = toml_edit::value(matcher);
        }
        table["command"] = toml_edit::value(git_root(&hook.command));
        if let Some(timeout) = hook.timeout.or_else(|| claude_default_timeout(&hook.event)) {
            table["timeout"] = toml_edit::value(timeout as i64);
        }
        array.push(table);
    }
    if array.is_empty() {
        return (None, warnings);
    }
    let mut document = toml_edit::DocumentMut::new();
    document.insert("hooks", toml_edit::Item::ArrayOfTables(array));
    (Some(document.to_string()), warnings)
}

/// The hooks of a Vibe `hooks.toml`.
pub fn read_vibe(text: &str) -> Result<Vec<NormalizedHook>> {
    let table = crate::redact::toml_table(text)?;
    let mut out = Vec::new();
    for hook in table
        .get("hooks")
        .and_then(toml::Value::as_array)
        .into_iter()
        .flatten()
    {
        let text = |k: &str| {
            hook.get(k)
                .and_then(toml::Value::as_str)
                .map(str::to_string)
        };
        let (Some(kind), Some(command)) = (text("type"), text("command")) else {
            continue;
        };
        let Some((event, _)) = VIBE_EVENTS.iter().find(|(_, k)| *k == kind) else {
            continue;
        };
        let on_main = |m: &String| m.eq_ignore_ascii_case(VIBE_MAIN_AGENT);
        let (event, matcher) = match (kind.as_str(), text("match").filter(|m| m != "*")) {
            ("pre_agent" | "post_agent", None) => (*event, None),
            ("pre_agent" | "post_agent", Some(agent)) if on_main(&agent) => (*event, None),
            ("post_agent", Some(agent)) => ("SubagentStop", Some(agent)),
            // Claude Code has no prompt event for a subagent.
            ("pre_agent", Some(_)) => continue,
            // A session hook's `match` is a source or a reason, not a tool.
            ("session_start" | "session_end", source) => (*event, source),
            (_, tools) => (*event, tools.map(|m| claude_matcher(&m))),
        };
        out.push(NormalizedHook {
            name: text("name").unwrap_or_default(),
            event: event.to_string(),
            matcher,
            condition: None,
            command: claude_project_dir(&command),
            timeout: hook
                .get("timeout")
                .and_then(|t| t.as_integer().or_else(|| t.as_float().map(|f| f as i64)))
                .and_then(|t| u64::try_from(t).ok()),
        });
    }
    name_hooks(&mut out);
    Ok(out)
}

/// Antigravity's events: tool events take a matcher and nested handlers,
/// the others a flat list (https://antigravity.google/docs/hooks/).
const ANTIGRAVITY_EVENTS: &[&str] = &["PreToolUse", "PostToolUse", "SessionStart", "Stop"];

/// The group conforme writes its hooks under in an Antigravity `hooks.json`.
const ANTIGRAVITY_GROUP: &str = "conforme";

/// Claude Code's tool names as an Antigravity matcher, as `agy plugin
/// validate --strict` (Antigravity CLI 1.5.22) names them: "Grep is Claude
/// Code's name for a tool, so it never matches; match \"grep_search\"
/// instead". Read, Write and Edit take the current `read_file`,
/// `write_file` and `edit_file` only: matchers "do not rewrite retired legacy
/// names (`view_file`, `write_to_file`, `replace_file_content`)"
/// (https://antigravity.google/docs/hooks/), which are only read back
/// ([`ANTIGRAVITY_RETIRED_TOOLS`]). `TodoWrite` has no equivalent.
const ANTIGRAVITY_TOOLS: &[(&str, &str)] = &[
    ("Bash", "run_command"),
    ("Read", "read_file"),
    ("Write", "write_file"),
    ("Edit", "edit_file"),
    ("MultiEdit", "edit_file"),
    ("Grep", "grep_search"),
    ("Glob", "find_by_name"),
    ("WebFetch", "read_url_content"),
    ("WebSearch", "search_web"),
    ("Task", "invoke_subagent"),
    ("LS", "list_dir"),
    ("NotebookEdit", "notebook_edit"),
];

/// The search tools only some agents still have: 1.2.7 retired them "from the
/// default baseline while keeping them available to custom agents that
/// explicitly list them in `tools`"
/// (https://github.com/google-antigravity/antigravity-cli/releases).
const ANTIGRAVITY_CUSTOM_AGENT_TOOLS: &[&str] = &["grep_search", "find_by_name", "list_dir"];

/// Antigravity's retired tool names, which earlier conforme versions wrote
/// and which no longer match: read back as Claude Code's, never written.
const ANTIGRAVITY_RETIRED_TOOLS: &[(&str, &str)] = &[
    ("Read", "view_file"),
    ("Write", "write_to_file"),
    ("Edit", "replace_file_content"),
    ("MultiEdit", "multi_replace_file_content"),
];

/// A Claude Code matcher in Antigravity's tool names; `None` when a name has
/// no equivalent or the matcher is a pattern, not a list of names.
fn antigravity_match(matcher: &str) -> Option<String> {
    let mut tools: Vec<&str> = Vec::new();
    for name in matcher_names(matcher) {
        let (_, agy) = ANTIGRAVITY_TOOLS
            .iter()
            .find(|(claude, _)| *claude == name)?;
        for tool in agy.split('|') {
            if !tools.contains(&tool) {
                tools.push(tool);
            }
        }
    }
    Some(tools.join("|"))
}

/// An Antigravity matcher read back in Claude Code's tool names; a name with
/// no Claude Code equivalent is kept as it is.
fn claude_from_antigravity(matcher: &str) -> String {
    let mut names: Vec<String> = Vec::new();
    for tool in matcher.split('|').map(str::trim) {
        let name = ANTIGRAVITY_TOOLS
            .iter()
            .chain(ANTIGRAVITY_RETIRED_TOOLS)
            .find(|(_, agy)| agy.split('|').any(|t| t == tool))
            .map_or_else(|| tool.to_string(), |(claude, _)| claude.to_string());
        if !names.contains(&name) {
            names.push(name);
        }
    }
    names.join("|")
}

/// An Antigravity `hooks.json` (`{"<group>": {"PreToolUse": [{matcher,
/// hooks: [...]}], "SessionStart": [{type, command, timeout}]}}`) for the
/// hooks it can express, and a warning for the others.
pub fn antigravity_json(hooks: &[NormalizedHook], owner: &str) -> (Option<Value>, Vec<String>) {
    let mut warnings = Vec::new();
    let mut events: Map<String, Value> = Map::new();
    for hook in hooks {
        if let Some(warning) = condition_warning(hook, owner, "Antigravity") {
            warnings.push(warning);
            continue;
        }
        if !ANTIGRAVITY_EVENTS.contains(&hook.event.as_str()) {
            warnings.push(format!(
                "{owner}: hook {} is not written: Antigravity has no {} event",
                hook.name, hook.event
            ));
            continue;
        }
        let mut handler = json!({ "type": "command", "command": git_root(&hook.command) });
        if let Some(timeout) = hook.timeout {
            handler["timeout"] = json!(timeout);
        }
        let entry = if TOOL_EVENTS.contains(&hook.event.as_str()) {
            let matcher = match &hook.matcher {
                None => "*".to_string(),
                Some(m) => match antigravity_match(m) {
                    Some(agy) => agy,
                    None => {
                        warnings.push(format!(
                            "{owner}: hook {} is not written: Antigravity has no tool \
                             matching {m}",
                            hook.name
                        ));
                        continue;
                    }
                },
            };
            let custom_only: Vec<&str> = matcher
                .split('|')
                .filter(|tool| ANTIGRAVITY_CUSTOM_AGENT_TOOLS.contains(tool))
                .collect();
            if !custom_only.is_empty() {
                warnings.push(format!(
                    "{owner}: hook {} matches {}, which only a custom agent listing it in \
                     `tools` has: the default agent searches through run_command, so the hook does \
                     not run there",
                    hook.name,
                    custom_only.join(", ")
                ));
            }
            let mut group = Map::new();
            group.insert("matcher".into(), Value::String(matcher));
            group.insert("hooks".into(), json!([handler]));
            Value::Object(group)
        } else {
            handler
        };
        events
            .entry(hook.event.clone())
            .or_insert_with(|| json!([]))
            .as_array_mut()
            .expect("an array")
            .push(entry);
    }
    if events.is_empty() {
        return (None, warnings);
    }
    (
        Some(json!({ ANTIGRAVITY_GROUP: Value::Object(events) })),
        warnings,
    )
}

/// The hooks of an Antigravity `hooks.json`, every group's. A handler's `type`
/// is optional: "Defaults to `"command"`" (https://antigravity.google/docs/hooks).
pub fn read_antigravity(doc: &Value) -> Vec<NormalizedHook> {
    let mut out = Vec::new();
    for group in doc.as_object().into_iter().flat_map(|o| o.values()) {
        if group.get("enabled").and_then(Value::as_bool) == Some(false) {
            continue;
        }
        for event in ANTIGRAVITY_EVENTS {
            for entry in group
                .get(*event)
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                let (matcher, handlers): (Option<String>, Vec<&Value>) =
                    match entry.get("hooks").and_then(Value::as_array) {
                        Some(nested) => (
                            entry
                                .get("matcher")
                                .and_then(Value::as_str)
                                .filter(|m| !m.is_empty() && *m != "*")
                                .map(claude_from_antigravity),
                            nested.iter().collect(),
                        ),
                        None => (None, vec![entry]),
                    };
                for handler in handlers {
                    if handler.get("type").is_some_and(|t| t != "command") {
                        continue;
                    }
                    let Some(command) = handler.get("command").and_then(Value::as_str) else {
                        continue;
                    };
                    out.push(NormalizedHook {
                        name: String::new(),
                        event: event.to_string(),
                        matcher: matcher.clone(),
                        condition: None,
                        command: claude_project_dir(command),
                        timeout: handler.get("timeout").and_then(Value::as_u64),
                    });
                }
            }
        }
    }
    name_hooks(&mut out);
    out
}

/// The events of a portable Agent Plugins `hooks.json`, Claude Code's names
/// ("Portable hooks", https://antigravity.google/docs/build-plugins).
const PORTABLE_EVENTS: &[&str] = &[
    "SessionStart",
    "UserPromptSubmit",
    "PreToolUse",
    "PostToolUse",
    "Stop",
];

/// The hooks of a portable Agent Plugins 1.1.0 `hooks.json`: no matcher (a
/// tool hook runs for every tool), and a `command` run directly with its
/// `args`, so both become one shell command.
pub fn read_portable(doc: &Value) -> Vec<NormalizedHook> {
    let mut out = Vec::new();
    for event in PORTABLE_EVENTS {
        for handler in doc
            .get("hooks")
            .and_then(|hooks| hooks.get(*event))
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let Some(command) = handler.get("command").and_then(Value::as_str) else {
                continue;
            };
            let command = match command.strip_prefix("./") {
                Some(rest) => format!("${{PLUGIN_ROOT}}/{rest}"),
                None => command.to_string(),
            };
            out.push(NormalizedHook {
                name: String::new(),
                event: event.to_string(),
                matcher: None,
                condition: None,
                command: shell_line(&command, handler),
                timeout: None,
            });
        }
    }
    name_hooks(&mut out);
    out
}

/// `program` and the `args` of `handler`, which run without a shell, as one
/// shell command.
fn shell_line(program: &str, handler: &Value) -> String {
    std::iter::once(program)
        .chain(
            handler
                .get("args")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(Value::as_str),
        )
        .map(shell_word)
        .collect::<Vec<_>>()
        .join(" ")
}

/// `word` as one word of a shell command, the folder placeholders
/// (`${PLUGIN_ROOT}`, `${CLAUDE_PROJECT_DIR}`, …) still expanded.
fn shell_word(word: &str) -> String {
    let plain = |text: &str| {
        text.chars()
            .all(|c| c.is_ascii_alphanumeric() || "_-./:=@%+,".contains(c))
    };
    if !word.is_empty() && plain(word) {
        return word.to_string();
    }
    let variables = [
        "${PLUGIN_ROOT}",
        "${PLUGIN_DATA}",
        "${CLAUDE_PLUGIN_ROOT}",
        "${CLAUDE_PLUGIN_DATA}",
        PROJECT_DIR,
    ];
    if !variables.iter().any(|v| word.contains(v)) {
        return format!("'{}'", word.replace('\'', "'\\''"));
    }
    let mut out = String::from("\"");
    let mut rest = word;
    while let Some(c) = rest.chars().next() {
        if let Some(variable) = variables.iter().find(|v| rest.starts_with(**v)) {
            out.push_str(variable);
            rest = &rest[variable.len()..];
            continue;
        }
        if matches!(c, '"' | '\\' | '$' | '`') {
            out.push('\\');
        }
        out.push(c);
        rest = &rest[c.len_utf8()..];
    }
    out.push('"');
    out
}

/// The prefix of the project hooks conforme writes in Vibe's `.vibe/hooks.toml`:
/// any other hook there is the user's.
pub const VIBE_PREFIX: &str = "conforme-";

/// `existing` (a `.vibe/hooks.toml`) with conforme's hooks (named
/// `conforme-…`) replaced by `hooks`, the user's own kept as they are, and a
/// warning for each hook Vibe cannot express.
pub fn merge_vibe_project_toml(
    existing: &str,
    hooks: &[NormalizedHook],
) -> Result<(String, Vec<String>)> {
    let mut document = crate::redact::toml_document(existing)
        .context("failed to parse .vibe/hooks.toml, nothing was changed")?;
    let prefixed: Vec<NormalizedHook> = hooks
        .iter()
        .map(|h| NormalizedHook {
            name: format!("{VIBE_PREFIX}{}", h.name),
            ..h.clone()
        })
        .collect();
    let (ours, warnings) = vibe_toml(&prefixed, "project");
    let mut tables = toml_edit::ArrayOfTables::new();
    if let Some(array) = document.get("hooks").and_then(|i| i.as_array_of_tables()) {
        for table in array.iter() {
            let theirs = !table
                .get("name")
                .and_then(|n| n.as_str())
                .is_some_and(|n| n.starts_with(VIBE_PREFIX));
            if theirs {
                tables.push(table.clone());
            }
        }
    }
    if let Some(ours) = ours {
        let parsed: toml_edit::DocumentMut = ours.parse()?;
        if let Some(array) = parsed.get("hooks").and_then(|i| i.as_array_of_tables()) {
            for table in array.iter() {
                tables.push(table.clone());
            }
        }
    }
    if tables.is_empty() {
        document.remove("hooks");
    } else {
        document.insert("hooks", toml_edit::Item::ArrayOfTables(tables));
    }
    Ok((document.to_string(), warnings))
}

/// The project hooks of a Vibe `.vibe/hooks.toml`, conforme's prefix taken
/// off their names.
pub fn read_vibe_project(text: &str) -> Result<Vec<NormalizedHook>> {
    Ok(read_vibe(text)?
        .into_iter()
        .map(|h| NormalizedHook {
            name: h
                .name
                .strip_prefix(VIBE_PREFIX)
                .map_or_else(|| h.name.clone(), str::to_string),
            ..h
        })
        .collect())
}

/// The `conforme` group of an Antigravity `hooks.json` for `hooks`: the
/// value to set under that key, and a warning for each hook it cannot
/// express. Other groups are the user's. Each command first leaves `.agents/`,
/// where Antigravity starts it.
pub fn antigravity_group(hooks: &[NormalizedHook], owner: &str) -> (Option<Value>, Vec<String>) {
    let hooks: Vec<NormalizedHook> = hooks
        .iter()
        .map(|h| NormalizedHook {
            command: match h.command.strip_prefix(ENTER_AGENTS_DIR) {
                Some(command) => command.to_string(),
                None => format!("{LEAVE_AGENTS_DIR}{}", h.command),
            },
            ..h.clone()
        })
        .collect();
    let (doc, warnings) = antigravity_json(&hooks, owner);
    (
        doc.and_then(|d| d.get(ANTIGRAVITY_GROUP).cloned()),
        warnings,
    )
}

/// The project hooks of an Antigravity `.agents/hooks.json`, every group's,
/// with the folder each one runs in ([`antigravity_group`] reversed).
pub fn read_antigravity_project(doc: &Value) -> Vec<NormalizedHook> {
    read_antigravity(doc)
        .into_iter()
        .map(|h| NormalizedHook {
            command: match h.command.strip_prefix(LEAVE_AGENTS_DIR) {
                Some(command) => command.to_string(),
                None => format!("{ENTER_AGENTS_DIR}{}", h.command),
            },
            ..h
        })
        .collect()
}

/// The key of conforme's group in an Antigravity `hooks.json`.
pub fn antigravity_group_key() -> &'static str {
    ANTIGRAVITY_GROUP
}

/// The warning for a tool that runs a plugin's hooks under its own protocol.
pub fn payload_warning(owner: &str, tool: &str, blocks: &str) -> String {
    format!(
        "{owner}: its hooks run in {tool} with {tool}'s own JSON on stdin, and \
         {blocks}; check each script handles that before relying on it as a guard"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hook(event: &str, matcher: Option<&str>, command: &str) -> NormalizedHook {
        NormalizedHook {
            name: String::new(),
            event: event.to_string(),
            matcher: matcher.map(str::to_string),
            condition: None,
            command: command.to_string(),
            timeout: Some(30),
        }
    }

    #[test]
    fn test_claude_hooks_round_trip_with_the_plugin_root() {
        let mut hooks = vec![
            hook("PreToolUse", Some("Bash"), "${PLUGIN_ROOT}/guard.sh"),
            hook("SessionStart", None, "echo hi"),
        ];
        name_hooks(&mut hooks);
        let json = claude_json(&hooks);
        assert_eq!(
            json["PreToolUse"][0]["hooks"][0]["command"],
            "${CLAUDE_PLUGIN_ROOT}/guard.sh"
        );
        let mut back = read_claude(&json);
        back.sort_by(|a, b| a.event.cmp(&b.event));
        hooks.sort_by(|a, b| a.event.cmp(&b.event));
        assert_eq!(back, hooks);
    }

    #[test]
    fn test_vibe_hooks_translate_events_and_tool_names() {
        let mut hooks = vec![
            hook("PreToolUse", Some("Bash"), "./guard.sh"),
            hook("PostToolUse", Some("Edit|Write"), "./fmt.sh"),
            hook("Stop", None, "./done.sh"),
            hook("Notification", None, "./ping.sh"),
            hook("PreToolUse", Some("mcp__.*"), "./mcp.sh"),
        ];
        name_hooks(&mut hooks);
        let (text, warnings) = vibe_toml(&hooks, "plugin kit");
        let text = text.unwrap();
        assert!(
            text.contains("type = \"pre_tool\"")
                && text.contains("match = \"re:^(bash|process_start)$\""),
            "{text}"
        );
        assert!(
            text.contains("match = \"re:^(edit|write_file)$\""),
            "{text}"
        );
        assert!(
            text.contains("type = \"post_agent\"\nmatch = \"main\""),
            "{text}"
        );
        assert_eq!(warnings.len(), 2, "{warnings:?}");
        let back = read_vibe(&text).unwrap();
        assert_eq!(back.len(), 3);
        assert_eq!(back[0].matcher.as_deref(), Some("Bash"));
        assert_eq!(back[1].matcher.as_deref(), Some("Edit|Write"));
        assert_eq!(back[2].event, "Stop");
    }

    /// SessionStart and SessionEnd are Vibe's `session_start` and
    /// `session_end`; a matcher there names Claude Code's sources or
    /// reasons, not Vibe's, so such a hook is left out with a warning.
    #[test]
    fn test_vibe_session_hooks_translate_and_read_back() {
        let mut hooks = vec![
            hook("SessionStart", None, "./start.sh"),
            hook("SessionEnd", None, "./end.sh"),
            hook("SessionStart", Some("compact"), "./compact.sh"),
        ];
        name_hooks(&mut hooks);
        let (text, warnings) = vibe_toml(&hooks, "project");
        let text = text.unwrap();
        assert!(text.contains("type = \"session_start\""), "{text}");
        assert!(text.contains("type = \"session_end\""), "{text}");
        assert!(!text.contains("match"), "{text}");
        assert!(!text.contains("compact"), "{text}");
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(
            warnings[0].contains("SessionStart matcher compact"),
            "{warnings:?}"
        );
        let back = read_vibe(&text).unwrap();
        assert_eq!(back, hooks[..2].to_vec());
        // A Vibe `match` on a session hook is a source, kept as written.
        let vibe = "[[hooks]]\nname = \"s\"\ntype = \"session_start\"\nmatch = \"resume\"\ncommand = \"./s.sh\"\n";
        let read = read_vibe(vibe).unwrap();
        assert_eq!(read[0].event, "SessionStart");
        assert_eq!(read[0].matcher.as_deref(), Some("resume"));
    }

    /// Vibe has no `grep` nor `task` tool (`RETIRED_TOOL_NAMES`, Vibe 3.2.3):
    /// a hook on Grep, Glob or Task is left out with a warning, while a
    /// `match` naming them, hand-written or from an older conforme, still
    /// reads back.
    #[test]
    fn test_vibe_hooks_on_retired_tools_are_left_out() {
        assert_eq!(vibe_match("Grep"), None);
        assert_eq!(vibe_match("Edit|Glob"), None);
        assert_eq!(vibe_match("Task"), None);
        let grep_hook = NormalizedHook {
            name: "g".to_string(),
            ..hook("PreToolUse", Some("Grep|Glob"), "./g.sh")
        };
        let (toml, warnings) = vibe_toml(&[grep_hook], "project");
        assert_eq!(toml, None);
        assert_eq!(
            warnings,
            vec!["project: hook g is not written: Vibe has no tool matching Grep|Glob"]
        );
        assert_eq!(claude_matcher("grep"), "Grep");
        assert_eq!(claude_matcher("re:^(task|bash)$"), "Task|Bash");
    }

    #[test]
    fn test_comma_separated_matchers_translate() {
        // "`Edit|Write` or `Edit, Write` match either tool" (Claude Code).
        assert_eq!(
            vibe_match("Edit, Write").as_deref(),
            Some("re:^(edit|write_file)$")
        );
        assert_eq!(
            antigravity_match("Bash,Grep").as_deref(),
            Some("run_command|grep_search")
        );
    }

    #[test]
    fn test_plugin_root_becomes_relative_for_antigravity_and_back() {
        let command = "node ${PLUGIN_ROOT}/scripts/policy.mjs \"${PLUGIN_ROOT}/x.sh\"";
        let relative = plugin_relative(command);
        assert_eq!(relative, "node ./scripts/policy.mjs \"./x.sh\"");
        assert_eq!(plugin_rooted(&relative), command);
        // Only a word that starts with `./` is the plugin root's.
        assert_eq!(plugin_rooted("a../b c/./d"), "a../b c/./d");
        assert_eq!(
            plugin_rooted("./a;./b"),
            "${PLUGIN_ROOT}/a;${PLUGIN_ROOT}/b"
        );
    }

    #[test]
    fn test_codex_hooks_leave_out_events_codex_has_not() {
        let mut hooks = vec![
            hook("PreToolUse", Some("Bash"), "./guard.sh"),
            hook("Notification", None, "./ping.sh"),
            hook("PostToolUseFailure", Some("Bash"), "./fail.sh"),
        ];
        name_hooks(&mut hooks);
        let (json, warnings) = codex_json(&hooks, "project");
        let json = json.unwrap();
        assert_eq!(json["PreToolUse"][0]["hooks"][0]["command"], "./guard.sh");
        assert!(json.get("Notification").is_none(), "{json}");
        assert_eq!(warnings.len(), 2, "{warnings:?}");
        assert!(warnings[0].contains("Codex has no Notification event"));
        let (none, _) = codex_json(&hooks[1..], "project");
        assert!(none.is_none());
    }

    #[test]
    fn test_copilot_hooks_are_flat_entries_and_read_back() {
        let mut hooks = vec![
            hook("PreToolUse", Some("Bash"), "./guard.sh"),
            hook("SessionStart", None, "./start.sh"),
            hook("Notification", None, "./ping.sh"),
        ];
        name_hooks(&mut hooks);
        let (json, warnings) = copilot_json(&hooks, "project");
        let json = json.unwrap();
        assert_eq!(
            json["PreToolUse"][0],
            json!({"type": "command", "command": "./guard.sh", "matcher": "Bash", "timeoutSec": 30})
        );
        assert!(json["PreToolUse"][0].get("hooks").is_none());
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        let mut back = read_copilot(&json);
        back.sort_by(|a, b| a.command.cmp(&b.command));
        let mut expected = hooks[..2].to_vec();
        expected.sort_by(|a, b| a.command.cmp(&b.command));
        assert_eq!(back, expected);

        // Copilot's own names, `bash` and `timeout`, and the matcher groups
        // earlier conforme versions wrote there.
        let theirs = json!({
            "preToolUse": [{"type": "command", "bash": "./mine.sh", "matcher": "bash", "timeout": 5}],
            "agentStop": [{"matcher": "*", "hooks": [{"type": "command", "command": "./done.sh"}]}],
            "errorOccurred": [{"type": "command", "bash": "./err.sh"}]
        });
        let back = read_copilot(&theirs);
        assert_eq!(back.len(), 2, "{back:?}");
        assert!(back.iter().any(|h| h.event == "PreToolUse"
            && h.command == "./mine.sh"
            && h.timeout == Some(5)
            && h.name == "pre-tool-use-1"));
        assert!(back
            .iter()
            .any(|h| h.event == "Stop" && h.command == "./done.sh"));
    }

    #[test]
    fn test_copilot_hooks_cover_the_pascal_case_events_of_the_reference() {
        let mut hooks = vec![
            hook("SessionEnd", None, "./end.sh"),
            hook("SubagentStop", None, "./sub.sh"),
            hook("PreCompact", Some("manual"), "./compact.sh"),
            hook("PermissionRequest", Some("Bash"), "./ask.sh"),
            hook("PostToolUseFailure", Some("Bash"), "./fail.sh"),
            hook("SubagentStart", None, "./start.sh"),
        ];
        name_hooks(&mut hooks);
        let (json, warnings) = copilot_json(&hooks, "project");
        let json = json.unwrap();
        assert_eq!(warnings.len(), 2, "{warnings:?}");
        assert!(warnings[0].contains("Copilot has no PostToolUseFailure event"));
        assert!(warnings[1].contains("Copilot has no SubagentStart event"));
        assert_eq!(json["PreCompact"][0]["matcher"], "manual");
        let mut back = read_copilot(&json);
        back.sort_by(|a, b| a.command.cmp(&b.command));
        let mut expected = hooks[..4].to_vec();
        expected.sort_by(|a, b| a.command.cmp(&b.command));
        assert_eq!(back, expected);

        // Copilot's own camelCase names read back as Claude Code's.
        let theirs = json!({
            "sessionEnd": [{"type": "command", "bash": "./end.sh"}],
            "permissionRequest": [{"type": "command", "bash": "./ask.sh", "matcher": "Bash"}]
        });
        let back = read_copilot(&theirs);
        assert!(back.iter().any(|h| h.event == "SessionEnd"));
        assert!(back.iter().any(|h| h.event == "PermissionRequest"));
    }

    /// "`type` … Defaults to `"command"` when omitted", "explicit `bash` …
    /// entries take precedence", and `exec` with `args` runs without a shell
    /// (https://docs.github.com/en/copilot/reference/hooks-reference).
    #[test]
    fn test_copilot_hooks_read_without_type_and_with_exec() {
        let back = read_copilot(&json!({
            "preToolUse": [
                {"bash": "./guard.sh"},
                {"command": "guard.cmd", "bash": "./unix.sh"},
                {"exec": "node", "args": ["check.mjs", "it's $HOME", "a b"]},
                {"type": "http", "url": "https://example.com"}
            ]
        }));
        let commands: Vec<&str> = back.iter().map(|h| h.command.as_str()).collect();
        assert_eq!(
            commands,
            [
                "./guard.sh",
                "./unix.sh",
                r"node check.mjs 'it'\''s $HOME' 'a b'"
            ]
        );
    }

    /// "`type` … Optional. … Defaults to `"command"`"
    /// (https://antigravity.google/docs/hooks): its own example leaves it out.
    #[test]
    fn test_antigravity_hooks_read_without_type() {
        let back = read_antigravity(&json!({
            "safety-gate": {
                "PreToolUse": [{
                    "matcher": "run_command",
                    "hooks": [{"command": "./guard.sh"}, {"type": "other", "command": "./no.sh"}]
                }],
                "Stop": [{"command": "./done.sh"}]
            }
        }));
        assert_eq!(back.len(), 2, "{back:?}");
        assert!(back
            .iter()
            .any(|h| h.command == "./guard.sh" && h.matcher.as_deref() == Some("Bash")));
        assert!(back.iter().any(|h| h.command == "./done.sh"));
    }

    #[test]
    fn test_antigravity_hooks_round_trip() {
        let mut hooks = vec![
            hook("PreToolUse", Some("Bash"), "./guard.sh"),
            hook("PostToolUse", Some("Edit|Read"), "./fmt.sh"),
            hook("SessionStart", None, "./start.sh"),
            hook("UserPromptSubmit", None, "./prompt.sh"),
            hook("PreToolUse", Some("TodoWrite"), "./todo.sh"),
        ];
        name_hooks(&mut hooks);
        let (doc, warnings) = antigravity_json(&hooks, "plugin kit");
        let doc = doc.unwrap();
        assert_eq!(doc["conforme"]["PreToolUse"][0]["matcher"], "run_command");
        // Only the current names: matchers do not rewrite the retired ones.
        assert_eq!(
            doc["conforme"]["PostToolUse"][0]["matcher"],
            "edit_file|read_file"
        );
        assert_eq!(doc["conforme"]["SessionStart"][0]["command"], "./start.sh");
        assert_eq!(warnings.len(), 2, "{warnings:?}");
        let mut back = read_antigravity(&doc);
        back.sort_by(|a, b| a.command.cmp(&b.command));
        let mut expected = hooks[..3].to_vec();
        expected.sort_by(|a, b| a.command.cmp(&b.command));
        assert_eq!(back, expected);

        // The retired names earlier versions wrote still read back.
        assert_eq!(
            claude_from_antigravity(
                "view_file|write_to_file|replace_file_content|multi_replace_file_content"
            ),
            "Read|Write|Edit|MultiEdit"
        );
    }

    #[test]
    fn test_claude_exec_form_and_if_are_read() {
        // With `args`, "`command` is resolved as an executable and spawned
        // directly": both are the command.
        let read = read_claude(&json!({ "PreToolUse": [{ "matcher": "Bash", "hooks": [{
            "type": "command",
            "command": "node",
            "args": ["${CLAUDE_PROJECT_DIR}/check it.js", "--fix"],
            "if": "Bash(git *)"
        }] }] }));
        assert_eq!(
            read[0].command,
            "node \"${CLAUDE_PROJECT_DIR}/check it.js\" --fix"
        );
        assert_eq!(read[0].condition.as_deref(), Some("Bash(git *)"));
        assert_eq!(
            claude_json(&read)["PreToolUse"][0]["hooks"][0]["if"],
            "Bash(git *)"
        );
        // No other tool has the filter: the hook would run on every command.
        for (written, warnings) in [
            codex_json(&read, "project"),
            copilot_json(&read, "project"),
            antigravity_json(&read, "project"),
        ] {
            assert!(written.is_none(), "{written:?}");
            assert!(warnings[0].contains("no `if` filter"), "{warnings:?}");
        }
        let (vibe, warnings) = vibe_toml(&read, "project");
        assert!(vibe.is_none() && warnings.len() == 1, "{warnings:?}");
    }

    #[test]
    fn test_project_dir_is_respelled_outside_claude_code() {
        let hooks = [hook("Stop", None, "\"$CLAUDE_PROJECT_DIR\"/done.sh")];
        let expected = "\"$(git rev-parse --show-toplevel)\"/done.sh";
        let codex = codex_json(&hooks, "project").0.unwrap();
        assert_eq!(codex["Stop"][0]["hooks"][0]["command"], expected);
        let copilot = copilot_json(&hooks, "project").0.unwrap();
        assert_eq!(copilot["Stop"][0]["command"], expected);
        let vibe = vibe_toml(&hooks, "project").0.unwrap();
        let back = read_vibe(&vibe).unwrap();
        assert_eq!(back[0].command, "\"${CLAUDE_PROJECT_DIR}\"/done.sh");
        assert_eq!(read_claude(&codex)[0].command, back[0].command);
    }

    #[test]
    fn test_comma_matchers_are_piped_for_codex_and_copilot() {
        let hooks = [
            hook("PreToolUse", Some("Edit, Write"), "./a.sh"),
            hook("PreToolUse", Some("mcp__a__.{1,2}"), "./b.sh"),
        ];
        let codex = codex_json(&hooks, "project").0.unwrap();
        assert_eq!(codex["PreToolUse"][0]["matcher"], "Edit|Write");
        assert_eq!(codex["PreToolUse"][1]["matcher"], "mcp__a__.{1,2}");
        let copilot = copilot_json(&hooks, "project").0.unwrap();
        assert_eq!(copilot["PreToolUse"][0]["matcher"], "Edit|Write");
    }

    #[test]
    fn test_vibe_agent_hooks_name_the_agent() {
        let hooks = vec![
            NormalizedHook {
                name: "prompt".to_string(),
                ..hook("UserPromptSubmit", None, "./prompt.sh")
            },
            NormalizedHook {
                name: "sub".to_string(),
                ..hook("SubagentStop", Some("reviewer"), "./sub.sh")
            },
        ];
        let (toml, warnings) = vibe_toml(&hooks, "project");
        let toml = toml.unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
        assert!(
            toml.contains("type = \"pre_agent\"\nmatch = \"main\""),
            "{toml}"
        );
        assert!(
            toml.contains("type = \"post_agent\"\nmatch = \"reviewer\""),
            "{toml}"
        );
        assert_eq!(read_vibe(&toml).unwrap(), hooks);
        // Every subagent, or several: `post_agent` alone runs for `main` too.
        for matcher in [None, Some("a|b")] {
            let (toml, warnings) = vibe_toml(&[hook("SubagentStop", matcher, "./s.sh")], "project");
            assert!(toml.is_none() && warnings.len() == 1, "{warnings:?}");
        }
    }

    #[test]
    fn test_vibe_gets_claude_codes_default_timeout() {
        for (event, timeout) in [
            ("PreToolUse", Some("timeout = 600")),
            ("UserPromptSubmit", Some("timeout = 30")),
            ("SessionEnd", None),
        ] {
            let untimed = NormalizedHook {
                timeout: None,
                ..hook(event, None, "./a.sh")
            };
            let toml = vibe_toml(&[untimed], "project").0.unwrap();
            match timeout {
                Some(line) => assert!(toml.contains(line), "{toml}"),
                None => assert!(!toml.contains("timeout"), "{toml}"),
            }
        }
    }

    #[test]
    fn test_vibe_shell_matchers_read_back_once() {
        for matcher in [
            "bash",
            "re:bash|process_start",
            "re:^(bash|process_start)$",
            "process_start",
        ] {
            assert_eq!(claude_matcher(matcher), "Bash", "{matcher}");
        }
        assert_eq!(claude_matcher("re:^mcp_.*$"), "re:^mcp_.*$");
    }

    #[test]
    fn test_antigravity_project_hooks_leave_the_agents_folder() {
        let hooks = [hook("Stop", None, "./done.sh")];
        let (group, _) = antigravity_group(&hooks, "project");
        let group = group.unwrap();
        assert_eq!(group["Stop"][0]["command"], "cd .. && ./done.sh");
        let read = |doc: &Value| read_antigravity_project(doc)[0].command.clone();
        assert_eq!(read(&json!({ "conforme": group })), "./done.sh");
        // The user's own runs in `.agents/`, and still does elsewhere.
        let theirs = json!({ "mine": { "Stop": [{ "type": "command", "command": "./mine.sh" }] } });
        let command = read(&theirs);
        assert_eq!(command, "cd \"${CLAUDE_PROJECT_DIR}/.agents\" && ./mine.sh");
        let (group, _) = antigravity_group(&[hook("Stop", None, &command)], "project");
        assert_eq!(group.unwrap()["Stop"][0]["command"], "./mine.sh");
    }

    #[test]
    fn test_antigravity_warns_about_custom_agent_search_tools() {
        let (doc, warnings) =
            antigravity_json(&[hook("PreToolUse", Some("Grep"), "./g.sh")], "project");
        assert!(doc.is_some());
        assert!(warnings[0].contains("only a custom agent"), "{warnings:?}");
    }

    #[test]
    fn test_if_survives_agents_md() {
        let text = "## Hook: guard\n<!-- event: PreToolUse -->\n<!-- matcher: Bash -->\n\
                    <!-- if: Bash(git push *) -->\n\n```sh\n./guard.sh\n```\n";
        let config = crate::markdown::parse_agents_md(text).unwrap();
        assert_eq!(
            config.hooks[0].condition.as_deref(),
            Some("Bash(git push *)")
        );
        let exported = crate::markdown::export_as_agents_md(&config);
        assert!(
            exported.contains("<!-- if: Bash(git push *) -->"),
            "{exported}"
        );
        let back = crate::markdown::parse_agents_md(&exported).unwrap();
        assert_eq!(back.hooks, config.hooks);
    }
}
