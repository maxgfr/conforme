//! The gates of the `verify-providers` skill: each must tell "nothing found"
//! from "nothing could be checked", which never exits 0.

use assert_cmd::Command;
use predicates::prelude::*;
use std::fs;
use std::path::{Path, PathBuf};
use tempfile::TempDir;

fn script(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(".claude/skills/verify-providers/scripts")
        .join(name)
}

fn python(name: &str, args: &[&str]) -> assert_cmd::assert::Assert {
    Command::new("python3")
        .arg("-I")
        .arg(script(name))
        .args(args)
        .assert()
}

#[test]
fn test_the_skills_stay_short_and_their_links_resolve() {
    let skills = Path::new(env!("CARGO_MANIFEST_DIR")).join(".claude/skills");
    for (skill, limit) in [
        ("verify-providers", 8 * 1024),
        ("conforme-dev/skills/pre-push", 1024),
    ] {
        let folder = skills.join(skill);
        let text = fs::read_to_string(folder.join("SKILL.md")).unwrap();
        assert!(
            text.len() <= limit,
            "{skill}: {} bytes, over {limit}: move what most runs do not need to references/",
            text.len()
        );
        for link in text.split("](").skip(1) {
            let path = link.split(')').next().unwrap();
            assert!(folder.join(path).is_file(), "{skill}: {path} is missing");
        }
    }
}

fn repository(files: &[(&str, &str)]) -> TempDir {
    let dir = TempDir::new().unwrap();
    for (path, text) in files {
        let path = dir.path().join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    for args in [&["init", "-q"][..], &["add", "-A"][..]] {
        Command::new("git")
            .args(args)
            .current_dir(dir.path())
            .assert()
            .success();
    }
    dir
}

fn secrets(files: &[(&str, &str)]) -> assert_cmd::assert::Assert {
    let dir = repository(files);
    python("tracked_secrets.py", &[dir.path().to_str().unwrap()])
}

#[test]
fn test_secrets_finds_a_literal_in_every_format_without_printing_it() {
    // The quoted-key pattern the skill used to spell out missed TOML.
    for (path, text, line) in [
        (
            ".codex/config.toml",
            "[mcp_servers.a.env]\nAPI_KEY = \"sk-9999\"\n",
            2,
        ),
        (
            ".codex/config.toml",
            "[mcp_servers.a]\nenv = { API_KEY = \"sk-9999\" }\n",
            2,
        ),
        (
            ".cursor/mcp.json",
            "{\"mcpServers\": {\"a\": {\"headers\": {\n\"Authorization\": \"Bearer sk-9999\"}}}}\n",
            2,
        ),
        (
            ".vibe/config.toml",
            "[mcp_servers.auth]\n'api_token' = 'sk-9999'\n",
            2,
        ),
        (
            ".continue/config.yaml",
            "models:\n  - name: a\n    apiKey: sk-9999 # mine\n",
            3,
        ),
        (
            ".cursor/mcp.json",
            "{\"mcpServers\": {\"a\": {\"command\": \"npx\", \"args\": [\n\"-y\",\n\"--api-key\",\n\"sk-9999\"]}}}\n",
            4,
        ),
        (
            ".opencode/opencode.json",
            "{\"mcp\": {\"a\": {\"command\": [\"npx\", \"a\", \"--token=sk-9999\"]}}}\n",
            1,
        ),
        (
            ".codex/config.toml",
            "[mcp_servers.a]\nargs = [\"--header\", \"Authorization: Bearer sk-9999\"]\n",
            2,
        ),
        (
            ".continue/config.yaml",
            "mcpServers:\n  - name: a\n    args:\n      - --token\n      - sk-9999 # mine\n",
            5,
        ),
        (
            ".continue/config.yaml",
            "mcpServers:\n  - name: a\n    args: [-e, API_TOKEN=sk-9999]\n",
            3,
        ),
        (
            ".cursor/mcp.json",
            "{\"args\": [\"https://h.dev/mcp?token=sk-9999\"]}\n",
            1,
        ),
        // A base64 token ends with `=`, and a password may hold one.
        (
            ".mcp.json",
            "{\"args\": [\"--token\", \"sk-9999ZGVtbzEyMzQ=\"]}\n",
            1,
        ),
        (
            ".codex/config.toml",
            "[mcp_servers.a]\nargs = [\"--password\", \"sk-9999=word\"]\n",
            2,
        ),
        (
            ".continue/config.yaml",
            "mcpServers:\n  - name: a\n    args:\n      - --token\n      - sk-9999ZGVtbw==\n",
            5,
        ),
    ] {
        secrets(&[(path, text)])
            .code(1)
            .stdout(predicate::str::contains(format!("{path}:{line}:")))
            .stdout(predicate::str::contains("sk-9999").not());
    }
}

#[test]
fn test_secrets_accepts_references_and_plain_settings() {
    secrets(&[
        (
            ".cursor/mcp.json",
            "{\"Authorization\": \"Bearer ${env:TOKEN}\", \"API_KEY\": \"${API_KEY}\"}\n",
        ),
        (
            ".opencode/opencode.json",
            "{\"Authorization\": \"Bearer {env:TOKEN}\"}\n",
        ),
        (
            ".codex/config.toml",
            "bearer_token_env_var = \"TOKEN\"\nenv_vars = [\"API_KEY\"]\n",
        ),
        (
            ".vibe/config.toml",
            "[mcp_servers.auth]\ntype = \"static\"\napi_key_env = \"TOKEN\"\napi_key_format = \"Bearer {token}\"\napi_key_header = \"Authorization\"\n",
        ),
        (
            ".agents/plugins/marketplace.json",
            "{\"policy\": {\"authentication\": \"ON_INSTALL\"}}\n",
        ),
        (
            ".github/workflows/ci.yml",
            "permissions:\n  id-token: write\nenv:\n  API_KEY: ${{ secrets.API_KEY }}\n  persist-credentials: false\nsecrets: inherit\n",
        ),
        (
            ".kiro/settings/mcp.json",
            r#"{"args": ["--token", "${TOKEN}", "--api-key=${env:KEY}", "--header", "Authorization: Bearer ${T}",
                "--api-key", "<your-key>", "--secret", "YOUR_SECRET", "--token", "GITHUB_TOKEN", // "--token=abc"
                "--token-file", "/run/token", "--private-key", "id.pem", "--max-tokens", "4096",
                "--auth-type", "oauth", "--no-token", "serve", "--sort-key", "id", "-e", "GITHUB_TOKEN",
                "run", "auth:login", "https://h.dev/mcp?token=${T}&max_tokens=5", "sk-learn-server"]}
            "#,
        ),
        (
            ".github/workflows/docker.yml",
            "args:\n  - --token\n  - ${{ secrets.TOKEN }}\nname: x\n",
        ),
    ])
    .success()
    .stdout(predicate::str::contains("8 file(s)"));
}

#[test]
fn test_secrets_does_not_pass_when_it_read_nothing() {
    secrets(&[("README.md", "hi\n")]).code(2);
    let dir = TempDir::new().unwrap();
    python("tracked_secrets.py", &[dir.path().to_str().unwrap()]).code(2);
}

#[test]
fn test_links_does_not_pass_when_it_read_nothing() {
    let dir = TempDir::new().unwrap();
    fs::write(dir.path().join("a.md"), "no link\n").unwrap();
    python(
        "check_links.py",
        &[dir.path().join("a.md").to_str().unwrap()],
    )
    .code(2);
    python(
        "check_links.py",
        &[dir.path().join("b.md").to_str().unwrap()],
    )
    .code(2);
}

#[test]
fn test_links_reports_an_unreachable_page() {
    // `.invalid` never resolves (RFC 2606): the same result with no network.
    let dir = TempDir::new().unwrap();
    let doc = dir.path().join("a.md");
    fs::write(&doc, "See https://example.invalid/page.\n").unwrap();
    python("check_links.py", &[doc.to_str().unwrap()])
        .code(1)
        .stdout(predicate::str::contains("https://example.invalid/page"));
}

#[cfg(unix)]
#[test]
fn test_uncited_pages_fails_when_an_index_was_not_read() {
    // Every index refused: "0 uncited" for a site nobody read, exit 0.
    let dir = repository(&[("docs/providers/zed.md", "https://zed.dev/docs/ai\n")]);
    let bin = dir.path().join("bin");
    fs::create_dir_all(&bin).unwrap();
    let curl = bin.join("curl");
    fs::write(&curl, "#!/bin/sh\nexit 6\n").unwrap();
    Command::new("chmod")
        .arg("+x")
        .arg(&curl)
        .assert()
        .success();
    Command::new("bash")
        .arg(script("uncited_pages.sh"))
        .arg(dir.path())
        .arg(dir.path().join("out"))
        .env("PATH", format!("{}:/usr/bin:/bin", bin.display()))
        .assert()
        .code(1)
        .stdout(predicate::str::contains("not read"))
        .stdout(predicate::str::contains("0 uncited").not());
}
