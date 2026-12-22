use clap::{Parser, Subcommand};
use std::path::PathBuf;

#[derive(Parser, Debug)]
#[command(
    name = "conforme",
    version,
    about = "Universal AI coding agent config synchronization",
    long_about = "Conforme synchronizes configuration across 14 AI coding tools.\n\n\
        It reads config from a source tool (or AGENTS.md) and generates/updates \
        tool-specific config files for Claude Code, Grok Build, Devin, \
        GitHub Copilot, Codex CLI, OpenCode, Zoo Code, Gemini CLI, \
        Zed AI, Kiro, DeepSeek Harness, Mistral Vibe, Kilo Code, and Antigravity CLI.\n\n\
        `conforme migrate --source <tool> --output <tool>` switches a project \
        from one tool to another.",
    after_help = "\x1b[1mExamples:\x1b[0m\n  \
        conforme init                        Detect tools and create configs\n  \
        conforme sync                        Sync source to all tool configs\n  \
        conforme sync --from claude          Sync from Claude Code as source\n  \
        conforme sync --dry-run              Preview changes without writing\n  \
        conforme sync --only claude,grok     Sync only to specific tools\n  \
        conforme sync --no-clean             Don't remove orphaned files\n  \
        conforme diff                        Show diff between expected and actual\n  \
        conforme check                       Check if configs are in sync (CI)\n  \
        conforme status                      Show detected tools and sync state\n  \
        conforme add rule \"Name\" --activation \"glob **/*.ts\"\n  \
        conforme add plugin review-kit --description \"Review tools\"\n  \
        conforme add skill lint --plugin review-kit\n  \
        conforme remove grok,devin           Remove generated files for tools\n  \
        conforme hook install                Install git pre-commit hook\n  \
        conforme hook uninstall              Remove git pre-commit hook\n  \
        conforme gitignore install           Add generated configs to .gitignore\n  \
        conforme gitignore uninstall         Remove conforme entries from .gitignore\n  \
        conforme watch                       Watch source and auto-sync\n  \
        conforme migrate --source gemini --output opencode   Migrate config between tools\n  \
        conforme help-ai                     Show all supported tools and formats"
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,

    /// Project root directory [default: current directory]
    #[arg(short = 'C', long = "dir", global = true)]
    pub dir: Option<PathBuf>,

    /// Enable verbose output
    #[arg(short, long, global = true)]
    pub verbose: bool,
}

#[derive(Subcommand, Debug)]
pub enum Command {
    /// Initialize conforme for this project
    Init {
        /// Replace an existing AGENTS.md, importing the first detected tool's config again
        #[arg(long)]
        force: bool,
    },
    /// Sync source config to all detected tool configs
    Sync {
        /// Preview changes without writing files
        #[arg(short = 'n', long)]
        dry_run: bool,
        /// Only sync to specific tools (comma-separated: claude,grok,devin,copilot)
        #[arg(short, long, value_delimiter = ',')]
        only: Option<Vec<String>>,
        /// Read config from this tool instead of configured source
        #[arg(long)]
        from: Option<String>,
        /// Don't remove orphaned files from managed directories
        #[arg(long)]
        no_clean: bool,
    },
    /// Show diff between expected and actual config files
    Diff {
        /// Only diff specific tools (comma-separated)
        #[arg(short, long, value_delimiter = ',')]
        only: Option<Vec<String>>,
        /// Read config from this tool instead of configured source
        #[arg(long)]
        from: Option<String>,
    },
    /// Add a rule, skill, agent, MCP server or plugin to AGENTS.md
    Add {
        #[command(subcommand)]
        what: AddTarget,
    },
    /// Remove generated config files for specific tools
    Remove {
        /// Tools to remove (comma-separated: claude,grok,devin)
        #[arg(value_delimiter = ',')]
        tools: Vec<String>,
    },
    /// Check if configs are in sync (exits 1 if out of sync)
    Check {
        /// Read config from this tool instead of configured source
        #[arg(long)]
        from: Option<String>,
    },
    /// Show detected tools and sync status
    Status,
    /// Manage git pre-commit hook (like Husky)
    Hook {
        #[command(subcommand)]
        action: HookAction,
    },
    /// Manage .gitignore entries for generated tool configs
    Gitignore {
        #[command(subcommand)]
        action: GitignoreAction,
    },
    /// Watch source config and auto-sync on changes
    Watch {
        /// Only sync to specific tools (comma-separated)
        #[arg(short, long, value_delimiter = ',')]
        only: Option<Vec<String>>,
    },
    /// Migrate config from one tool to another (generates output, deletes source)
    Migrate {
        /// Source tool to read config from
        #[arg(long)]
        source: String,
        /// Target tool to generate config for
        #[arg(long)]
        output: String,
        /// Preview changes without writing or deleting files
        #[arg(short = 'n', long)]
        dry_run: bool,
    },
    /// Show all supported AI tools and their config formats
    HelpAi,
}

#[derive(Subcommand, Debug)]
pub enum AddTarget {
    /// Add a new rule
    Rule {
        /// Rule name
        name: String,
        /// Activation mode (always, manual, agent-decision, or "glob <patterns>")
        #[arg(long, default_value = "always")]
        activation: String,
        /// Rule content
        #[arg(long, default_value = "")]
        content: String,
        /// Place the rule in this plugin
        #[arg(long)]
        plugin: Option<String>,
    },
    /// Add a new skill
    Skill {
        /// Skill name
        name: String,
        /// Description
        #[arg(long, default_value = "")]
        description: String,
        /// Allowed tools (comma-separated)
        #[arg(long, default_value = "")]
        tools: String,
        /// Skill content
        #[arg(long, default_value = "")]
        content: String,
        /// Place the skill in this plugin
        #[arg(long)]
        plugin: Option<String>,
    },
    /// Add a new agent
    Agent {
        /// Agent name
        name: String,
        /// Description
        #[arg(long, default_value = "")]
        description: String,
        /// Model to use
        #[arg(long)]
        model: Option<String>,
        /// Tools (comma-separated)
        #[arg(long, default_value = "")]
        tools: String,
        /// Agent content
        #[arg(long, default_value = "")]
        content: String,
        /// Place the agent in this plugin
        #[arg(long)]
        plugin: Option<String>,
    },
    /// Add a new MCP server
    Mcp {
        /// Server name
        name: String,
        /// Command for stdio transport
        #[arg(long, conflicts_with = "url", required_unless_present = "url")]
        command: Option<String>,
        /// Arguments (comma-separated)
        #[arg(long, default_value = "")]
        args: String,
        /// URL for HTTP transport
        #[arg(long)]
        url: Option<String>,
        /// Place the server in this plugin
        #[arg(long)]
        plugin: Option<String>,
    },
    /// Add a new plugin (then add its components with `--plugin <name>`)
    Plugin {
        /// Plugin name
        name: String,
        /// Description
        #[arg(long, default_value = "")]
        description: String,
        /// Version (semver)
        #[arg(long)]
        version: Option<String>,
        /// Instructions the plugin always adds
        #[arg(long, default_value = "")]
        content: String,
    },
}

#[derive(Subcommand, Debug)]
pub enum HookAction {
    /// Install a git pre-commit hook that runs `conforme check`
    Install,
    /// Remove the conforme pre-commit hook
    Uninstall,
}

#[derive(Subcommand, Debug)]
pub enum GitignoreAction {
    /// Add generated tool configs to .gitignore (keeps source tool tracked)
    Install,
    /// Remove conforme-managed entries from .gitignore
    Uninstall,
}
