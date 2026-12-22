//! Hiding the credentials of a config in what conforme prints.
//!
//! A preview (`diff`, `sync --dry-run`) shows the lines of settings files, and
//! those may hold a secret written in clear: a header, an environment
//! variable, an argument, a password in a URL. [`Redactor`] finds them in the
//! texts to compare, then replaces them in each printed line.

use serde_json::Value;
use std::collections::BTreeSet;
use std::path::Path;

use crate::config::{McpTransport, NormalizedMcpServer};
use crate::validate::{
    is_clear_secret, is_secret_name, is_secret_option, is_vendor_token, secret_args,
};

/// What is printed in place of a secret.
pub const REDACTED: &str = "<redacted>";

/// A secret this short is only replaced as a whole word: `1` or `dev` would
/// match half of the file.
const SHORT_SECRET: usize = 6;

/// The secrets of a few texts, to hide in the lines printed from them.
#[derive(Default)]
pub struct Redactor {
    secrets: BTreeSet<String>,
}

impl Redactor {
    /// Collect the secrets `texts`, versions of the file at `path`, hold.
    pub fn new(path: &Path, texts: &[&str]) -> Self {
        let mut redactor = Self::default();
        for text in texts {
            redactor.read(path, text);
        }
        redactor
    }

    /// `line` with each secret replaced by [`REDACTED`].
    pub fn line(&self, line: &str) -> String {
        // Longest first: a secret may be the start of another one.
        let mut secrets: Vec<&String> = self.secrets.iter().collect();
        secrets.sort_by_key(|secret| std::cmp::Reverse(secret.len()));
        let mut line = line.to_string();
        for secret in secrets {
            line = replace_secret(&line, secret);
        }
        line
    }

    fn read(&mut self, path: &Path, text: &str) {
        let text = text.strip_prefix('\u{feff}').unwrap_or(text);
        let extension = path.extension().unwrap_or_default().to_string_lossy();
        let parsed = match extension.as_ref() {
            "json" | "jsonc" => crate::json_settings::parse_jsonc(text).ok(),
            "toml" => text
                .parse::<toml::Table>()
                .ok()
                .and_then(|table| serde_json::to_value(table).ok()),
            "yml" | "yaml" => serde_norway::from_str(text).ok(),
            _ => {
                // Markdown: its frontmatter, and the MCP sections of an
                // AGENTS.md.
                if let Ok(config) = crate::markdown::parse_agents_md(text) {
                    let bundled = config.plugins.iter().flat_map(|p| &p.mcp_servers);
                    for server in config.mcp_servers.iter().chain(bundled) {
                        self.server(server);
                    }
                }
                crate::frontmatter::parse(text)
                    .ok()
                    .and_then(|(fields, _)| serde_json::to_value(fields).ok())
            }
        };
        if let Some(value) = parsed {
            self.value(None, &value);
        }
        // Whatever was parsed, comments and prose are only lines.
        for line in text.lines() {
            self.prose(line);
        }
    }

    fn server(&mut self, server: &NormalizedMcpServer) {
        match &server.transport {
            McpTransport::Stdio { command, args } => {
                self.string(command);
                self.args(args);
            }
            McpTransport::Http { url, headers } | McpTransport::Sse { url, headers } => {
                self.string(url);
                for (name, value) in headers {
                    self.named(name, value);
                }
            }
        }
        for (name, value) in &server.env {
            self.named(name, value);
        }
    }

    fn value(&mut self, key: Option<&str>, value: &Value) {
        match value {
            Value::String(text) => match key {
                Some(key) => self.named(key, text),
                None => self.string(text),
            },
            Value::Array(items) => {
                let strings: Vec<String> = items
                    .iter()
                    .filter_map(|item| item.as_str().map(str::to_string))
                    .collect();
                self.args(&strings);
                let key = key.filter(|key| is_secret_option(key));
                for item in items {
                    self.value(key, item);
                }
            }
            Value::Object(fields) => {
                for (key, value) in fields {
                    self.value(Some(key), value);
                }
            }
            _ => {}
        }
    }

    fn args(&mut self, args: &[String]) {
        for (_, secret) in secret_args(args) {
            self.add(&secret);
        }
        for arg in args {
            self.string(arg);
        }
    }

    /// The value of `name`: a secret when the name says so, unless it only
    /// names where the secret is (`api_key_env`, `api_key_header`).
    fn named(&mut self, name: &str, value: &str) {
        let lower = name.to_ascii_lowercase();
        let points_elsewhere = ["_env", "_env_var", "_format", "_header"]
            .iter()
            .any(|end| lower.ends_with(end));
        if is_secret_name(name) && !points_elsewhere && !is_reference(value) {
            self.add(value);
        }
        self.string(value);
    }

    /// The secrets any string may hold: a URL's password and parameters, the
    /// default of a secret variable, a vendor's token.
    fn string(&mut self, text: &str) {
        for part in text.split("${").skip(1) {
            let reference = part.split('}').next().unwrap_or_default();
            if let Some((name, default)) = reference.split_once(":-") {
                if is_secret_name(name) {
                    self.add(default);
                }
            }
        }
        for word in text.split(|c: char| c.is_whitespace() || "\"'`<>,;()[]{}".contains(c)) {
            if let Some((_, rest)) = word.split_once("://") {
                let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
                if let Some((user, _)) = authority.rsplit_once('@') {
                    let password = user.split_once(':').map_or(user, |(_, password)| password);
                    if !is_reference(password) {
                        self.add(password);
                    }
                }
                let query = rest.split_once('?').map_or("", |(_, query)| query);
                for (name, value) in query
                    .split(['&', '#'])
                    .filter_map(|pair| pair.split_once('='))
                {
                    if is_secret_option(name) && is_clear_secret(value) {
                        self.add(value);
                    }
                }
            }
            for token in word.split(['=', ':', '&', '?', '/']) {
                if is_vendor_token(token) {
                    self.add(token);
                }
            }
        }
    }

    /// The secrets of a line of prose or of a comment: `API_KEY=abc` in any
    /// case, `api_key: abc` only when the value cannot be a plain word (it is
    /// quoted or holds a digit), since a sentence may say `token: required`.
    fn prose(&mut self, line: &str) {
        self.string(line);
        for (at, separator) in line.match_indices([':', '=']) {
            let name = line[..at].trim_end();
            let name = name
                .trim_end_matches(['"', '\'', '`'])
                .rsplit(|c: char| !(c.is_ascii_alphanumeric() || "_-.".contains(c)))
                .next()
                .unwrap_or_default();
            if name.is_empty() || !is_secret_option(name) {
                continue;
            }
            let rest = line[at + 1..].trim_start();
            let rest = ["Bearer ", "Basic ", "bearer ", "basic "]
                .iter()
                .find_map(|scheme| rest.strip_prefix(scheme))
                .unwrap_or(rest);
            let quoted = rest
                .chars()
                .next()
                .filter(|c| "\"'`".contains(*c))
                .and_then(|quote| rest[1..].split_once(quote));
            let value = match quoted {
                Some((value, _)) => value,
                None => rest
                    .trim_start_matches(['"', '\'', '`'])
                    .split(|c: char| c.is_whitespace() || "\"'`,;)]}>".contains(c))
                    .next()
                    .unwrap_or_default(),
            };
            let sure = separator == "="
                || quoted.is_some()
                || value.contains(|c: char| c.is_ascii_digit());
            if sure && is_clear_secret(value) {
                self.add(value);
            }
        }
    }

    fn add(&mut self, secret: &str) {
        let secret = secret.trim();
        let secret = ["Bearer ", "Basic ", "bearer ", "basic "]
            .iter()
            .find_map(|scheme| secret.strip_prefix(scheme))
            .unwrap_or(secret)
            .trim();
        let is_setting = matches!(
            secret.to_ascii_lowercase().as_str(),
            "" | "true" | "false" | "null" | "none" | "bearer" | "basic"
        );
        if is_setting {
            return;
        }
        // As written in JSON and TOML strings, and over several lines.
        if let Ok(json) = serde_json::to_string(secret) {
            self.secrets.insert(json[1..json.len() - 1].to_string());
        }
        self.secrets.extend(
            secret
                .lines()
                .map(str::trim)
                .filter(|line| !line.is_empty())
                .map(str::to_string),
        );
    }
}

/// Whether the value points to the secret instead of holding it.
fn is_reference(value: &str) -> bool {
    value.contains("${") || value.contains("{env:") || value.starts_with('$')
}

fn replace_secret(line: &str, secret: &str) -> String {
    if secret.len() >= SHORT_SECRET {
        return line.replace(secret, REDACTED);
    }
    let is_word = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_');
    let mut out = String::new();
    let mut from = 0;
    for (at, found) in line.match_indices(secret) {
        let end = at + found.len();
        if !is_word(line[..at].chars().next_back()) && !is_word(line[end..].chars().next()) {
            out.push_str(&line[from..at]);
            out.push_str(REDACTED);
            from = end;
        }
    }
    out.push_str(&line[from..]);
    out
}

/// `text` with the secrets it holds itself hidden: for a message that quotes
/// a URL or a command of the config.
pub fn text(text: &str) -> String {
    let mut redactor = Redactor::default();
    redactor.prose(text);
    redactor.line(text)
}

/// Parse a TOML document to edit; an error never quotes the text (see
/// [`toml_error`]).
pub fn toml_document(text: &str) -> anyhow::Result<toml_edit::DocumentMut> {
    text.parse().map_err(|e: toml_edit::TomlError| {
        anyhow::anyhow!("{}", toml_error(text, e.message(), e.span()))
    })
}

/// [`toml_document`] for a text only read.
pub fn toml_table(text: &str) -> anyhow::Result<toml::Table> {
    text.parse().map_err(|e: toml::de::Error| {
        anyhow::anyhow!("{}", toml_error(text, e.message(), e.span()))
    })
}

/// Why a TOML text did not parse, with the line but not its content: the
/// error's own message quotes it, and it may hold a secret.
fn toml_error(text: &str, message: &str, span: Option<std::ops::Range<usize>>) -> String {
    let message = message.trim().replace('\n', ", ");
    match span.and_then(|span| text.get(..span.start)) {
        Some(before) => format!("line {}: {message}", before.matches('\n').count() + 1),
        None => message,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn redacted(path: &str, text: &str) -> String {
        let redactor = Redactor::new(Path::new(path), &[text]);
        text.lines()
            .map(|line| redactor.line(line))
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[test]
    fn test_secrets_are_hidden_in_every_format() {
        for (path, text) in [
            (
                "a.json",
                "{\"env\": {\"API_KEY\": \"fakeValue123\"}} // fakeValue123",
            ),
            (
                "a.json",
                "{\"headers\": {\"Authorization\": \"Bearer fakeValue123\"}}",
            ),
            (
                "a.json",
                "{\"args\": [\n\"--token\",\n\"fakeValue123=\"\n]}",
            ),
            (
                "a.jsonc",
                "{\"command\": [\"npx\", \"--api-key=fakeValue123\"]}",
            ),
            ("a.json", "{\"env\": {\"PASSWORD\": \"fakeValue123\\\"x\"}}"),
            (
                "a.json",
                "{\"url\": \"https://h.dev/mcp?token=fakeValue123\"}",
            ),
            (
                "a.json",
                "{\"env\": {\"DB\": \"postgres://me:fakeValue123@h/db\"}}",
            ),
            (
                "a.json",
                "{\"env\": {\"A\": \"${API_KEY:-fakeValue123}\"}}",
            ),
            ("a.toml", "[mcp_servers.a.env]\nAPI_KEY = 'fakeValue123'"),
            (
                "a.toml",
                "[a]\nargs = [\"--header\", \"X-Api-Key: fakeValue123\"]",
            ),
            (
                "a.toml",
                "[a.env]\nSSH_KEY = \"\"\"\nbegin\nfakeValue123\n\"\"\"",
            ),
            (
                "AGENTS.md",
                "## MCP: a\n<!-- command: npx -->\n<!-- env: API_KEY=fakeValue123 -->",
            ),
            (
                "AGENTS.md",
                "## MCP: a\n<!-- url: https://h.dev -->\n<!-- headers: Authorization=Bearer fakeValue123 -->",
            ),
            (
                "AGENTS.md",
                "## MCP: a\n<!-- command: npx -->\n<!-- args: --token, fakeValue123 -->",
            ),
            ("a.md", "---\nenv:\n  API_KEY: fakeValue123\n---\nBody"),
            ("a.md", "Run it with `API_KEY=fakeValue123`."),
            ("a.txt", "API_KEY = \"fakeValue123"),
        ] {
            let shown = redacted(path, text);
            assert!(!shown.contains("fakeValue123"), "{text}\n{shown}");
            assert!(shown.contains(REDACTED), "{text}\n{shown}");
        }
    }

    #[test]
    fn test_what_is_not_a_secret_is_shown() {
        for (path, text) in [
            ("a.json", "{\"env\": {\"API_KEY\": \"${API_KEY}\"}}"),
            (
                "a.json",
                "{\"headers\": {\"Authorization\": \"Bearer {env:T}\"}}",
            ),
            (
                "a.toml",
                "bearer_token_env_var = \"TOKEN\"\napi_key_header = \"X-Key\"",
            ),
            (
                "a.json",
                "{\"args\": [\"-y\", \"pkg\", \"--token-file\", \"/run/t\"]}",
            ),
            ("a.md", "The token: required. A password is never printed."),
            ("a.md", "Set API_KEY=<your-key>, see https://h.dev/a?b=1."),
        ] {
            assert_eq!(redacted(path, text), text);
        }
    }

    #[test]
    fn test_a_short_secret_is_replaced_as_a_word() {
        let text = "{\"env\": {\"TOKEN\": \"dev\"}, \"name\": \"devices\"}";
        assert_eq!(
            redacted("a.json", text),
            "{\"env\": {\"TOKEN\": \"<redacted>\"}, \"name\": \"devices\"}"
        );
    }

    #[test]
    fn test_a_toml_error_names_the_line_only() {
        let text = "a = 1\nAPI_KEY = \"fakeValue123\n";
        for error in [
            toml_document(text).unwrap_err(),
            toml_table(text).unwrap_err(),
        ] {
            let shown = format!("{error:#}");
            assert!(shown.starts_with("line 2: "), "{shown}");
            assert!(!shown.contains("fakeValue123"), "{shown}");
        }
    }
}
