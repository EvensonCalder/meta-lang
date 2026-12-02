// @scope.file cli.dispatch
// @hash sha256:4c55f96db2dc181c
// @implements spec.architecture sha256:d279535e138ccd5f
// @implements spec.brownfield sha256:4e5b07c8e9446a1f
// @ref default core.config sha256:a16cd841c0aa6f06
// @ref default core.index sha256:0962b45d68fe0215
// @ref default core.hash sha256:322bf7ce71f6c7d3
// @ref default core.validator sha256:5539c7fc047d500d
// @ref default core.graph sha256:bf8d16d10e4b87e9
// @ref default core.prompt sha256:5c81aced6b64749d
// @ref default render.dispatch sha256:7b979e602e73e21f
// @ref default render.mermaid sha256:667afb4c4ec4e6ae
// @ref default render.text sha256:ea0d3334f7e58b98
// @ref default core.strip sha256:5f40fa5a0c0fadc7
// @ref default core.impact sha256:53f51c681a862ad9
// @ref default core.mcp sha256:2a51f04efb5fc3ee
// CLI argument parser and command handlers (`init`, `status`, `check`, `hash`, `search`, `inspect`/`show`, `impact`, `context`, `graph`, `prompt`, `strip`, `mcp`).

use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::fs;
use std::io::IsTerminal;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand, ValueEnum};
use serde::Serialize;

use crate::config::{AdapterMode, CONFIG_FILE, MELA_DIR, MelaConfig, PROMPT_FILE, RequireFnScope};
use crate::graph::{
    GraphExpand, InspectCodeOptions, NavDirection, attach_inspect_code, build_context_view,
    build_graph_data, build_inspect_view,
};
use crate::hash::rewrite_scope_hashes_in_source_with_prefix;
use crate::impact::{build_impact_report, collect_git_diff_changes, format_impact_styled};
use crate::index::{ProjectIndex, to_rel_slash_path};
use crate::mcp::{format_mcp_config, run_mcp_stdio};
use crate::model::{BoundaryStyle, DiagnosticCode, RelationKind, Scope, Severity};
use crate::prompt::{
    BOOTSTRAP_FILE, load_or_render_prompt, prompt_path, render_bootstrap_prompt, render_prompt,
    render_prompt_kind,
};
use crate::render::{
    mermaid::{format_dot, format_markdown_atlas, format_mermaid},
    text::{
        Painter, format_check_report_styled, format_context_styled, format_graph_text_styled,
        format_inspect_styled,
    },
};
use crate::strip::{StripOptions, strip_workspace};
use crate::validator::{CheckReport, validate_project};
use crate::{CLI_VERSION, LONG_VERSION};

// Stdout writers that stop silently on a closed pipe (e.g. `| head`) instead of panicking.
macro_rules! out {
    ($($arg:tt)*) => {
        write_stdout(format_args!($($arg)*))?
    };
}

macro_rules! outln {
    () => {
        write_stdout(format_args!("\n"))?
    };
    ($($arg:tt)*) => {
        write_stdout(format_args!("{}\n", format_args!($($arg)*)))?
    };
}

fn write_stdout(args: std::fmt::Arguments<'_>) -> std::io::Result<()> {
    use std::io::Write;
    match std::io::stdout().lock().write_fmt(args) {
        Err(e) if e.kind() == std::io::ErrorKind::BrokenPipe => Ok(()),
        other => other,
    }
}

#[derive(Debug, Parser)]
#[command(
    version = LONG_VERSION,
    about = "Companion CLI for Meta-lang — AI-native code intent and dependency contract system"
)]
pub struct Cli {
    /// Project root directory (defaults to nearest ancestor with `.mela/`, or CWD)
    #[arg(long, global = true)]
    pub root: Option<PathBuf>,

    /// Run in language-agnostic `zero` mode (universal comment scanner only)
    #[arg(long, global = true)]
    pub zero: bool,

    /// Control ANSI color output (`auto`, `always`, `never`)
    #[arg(long, global = true, value_enum, default_value_t = ColorChoice::Auto)]
    pub color: ColorChoice,

    #[command(subcommand)]
    pub command: Commands,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum ColorChoice {
    Auto,
    Always,
    Never,
}

impl ColorChoice {
    pub fn painter(self) -> Painter {
        let enabled = match self {
            ColorChoice::Always => true,
            ColorChoice::Never => false,
            ColorChoice::Auto => {
                std::io::stdout().is_terminal()
                    && env::var_os("NO_COLOR").is_none()
                    && env::var_os("TERM").is_none_or(|t| t != "dumb")
            }
        };
        Painter::new(enabled)
    }
}

#[derive(Debug, Subcommand)]
pub enum Commands {
    /// Initialize `.mela/` configuration, AI collaboration prompt, and brownfield bootstrap guide
    Init {
        /// Project name
        #[arg(long)]
        name: Option<String>,

        /// Natural language for Intent comments and AI prompt (e.g. `en`, `zh-CN`)
        #[arg(long, default_value = "en")]
        lang: String,

        /// Configure project to default to language-agnostic `zero` mode
        #[arg(long)]
        zero_mode: bool,

        /// Optional glob(s) restricting which paths are scanned (saved in `.mela/config.toml`)
        #[arg(long = "include")]
        include: Vec<String>,

        /// Optional extra glob(s) to exclude (saved in `.mela/config.toml`)
        #[arg(long = "exclude")]
        exclude: Vec<String>,

        /// Optional gitignore-style pattern(s) written to `.melaignore`
        #[arg(long = "ignore")]
        ignore: Vec<String>,

        /// Overwrite existing `.mela/config.toml` and prompt files
        #[arg(long)]
        force: bool,
    },

    /// Show governance summary, hash sync health, and untracked symbols for incremental adoption
    Status {
        /// Optional directory or file path prefix(es) to narrow `--summary` or `--untracked`
        #[arg(value_name = "PATH")]
        paths: Vec<PathBuf>,

        /// List untracked AST symbols (functions/types without a Scope) grouped by file
        #[arg(short, long)]
        untracked: bool,

        /// Aggregate file and symbol coverage by directory (sorted by remaining untracked work)
        #[arg(short, long)]
        summary: bool,

        /// Directory grouping depth for `--summary` (defaults to 3, or filter depth + 1 when PATH is given)
        #[arg(long)]
        depth: Option<usize>,

        /// Include private/internal untracked symbols when `--untracked` is passed
        #[arg(long)]
        all_symbols: bool,

        /// Output format
        #[arg(long, value_enum, default_value_t = BasicFormat::Text)]
        format: BasicFormat,
    },

    /// Validate code annotations, Scope hashes, Reference hashes, calls, and external dependencies
    Check {
        /// Optional subset of files or directories to scan
        paths: Vec<PathBuf>,

        /// Output format
        #[arg(long, value_enum, default_value_t = BasicFormat::Text)]
        format: BasicFormat,

        /// Promote policy warnings (intent max_lines, external dep mismatches) to errors and surface unresolved calls (UnreferencedCall stays a warning unless configured)
        #[arg(long)]
        strict: bool,
    },

    /// Compute or update deterministic Scope hashes (never overwrites Reference hashes)
    Hash {
        /// Optional Scope IDs to compute/update (defaults to all scopes)
        scopes: Vec<String>,

        /// Write updated Scope `@hash` lines in-place
        #[arg(short, long)]
        write: bool,

        /// Show all already up-to-date Scopes even when no Scope IDs were explicitly requested
        #[arg(short, long)]
        all: bool,

        /// Output format
        #[arg(long, value_enum, default_value_t = BasicFormat::Text)]
        format: BasicFormat,
    },

    /// Search Scopes by keyword across Scope IDs, file paths, symbol names, Intent text, or optional full-text body (`--text`)
    #[command(visible_alias = "find")]
    Search {
        /// Case-insensitive search term(s); supports `|` OR-alternation (e.g. `"foo|bar|baz"`)
        #[arg(required = true, num_args = 1..)]
        terms: Vec<String>,

        /// Match Scopes containing ANY term instead of ALL terms
        #[arg(long)]
        any: bool,

        /// Full-text search across all scanned file contents (including untracked files) with enclosing Scope, Intent, `@implements`, `used by`, and `calls` annotations
        #[arg(short = 't', long)]
        text: bool,

        /// Surrounding context lines to print around each `--text` match
        #[arg(short = 'C', long, default_value_t = 0)]
        context_lines: usize,

        /// Maximum number of `--text` hits to display (`0` = unlimited)
        #[arg(long, default_value_t = 50)]
        limit: usize,

        /// Output format
        #[arg(long, value_enum, default_value_t = BasicFormat::Text)]
        format: BasicFormat,
    },

    /// Inspect detailed metadata, Intent, hierarchy, references, and optional source code (`--code`) of one or more Scopes
    #[command(visible_aliases = ["explain", "show"])]
    Inspect {
        /// Scope identity (or multiple Scope identities) to inspect
        #[arg(required = true, num_args = 1..)]
        scopes: Vec<String>,

        /// Include line-numbered source code of each inspected Scope
        #[arg(long)]
        code: bool,

        /// Include direct dependency/spec Intent summaries (and opening code when combined with `--code`)
        #[arg(long)]
        with_deps: bool,

        /// Include direct caller details (and reference-site context when combined with `--code`)
        #[arg(long)]
        with_callers: bool,

        /// Maximum source lines per Scope when `--code` is enabled (`0` = unlimited)
        #[arg(long, default_value_t = 200)]
        max_lines: usize,

        /// Output format
        #[arg(long, value_enum, default_value_t = BasicFormat::Text)]
        format: BasicFormat,
    },

    /// Analyze `git diff` changes to list touched Scopes, downstream impacted callers, and untracked changes
    Impact {
        /// Compare against a specific git ref/commit instead of `HEAD`
        #[arg(long, value_name = "REF", conflicts_with = "staged")]
        base: Option<String>,

        /// Analyze only staged (`git diff --cached`) changes
        #[arg(long)]
        staged: bool,

        /// Include changed source code snippets around modified lines
        #[arg(long)]
        code: bool,

        /// Output format
        #[arg(long, value_enum, default_value_t = BasicFormat::Text)]
        format: BasicFormat,
    },

    /// Query structured hierarchical context or reverse impact for AI agents
    Context {
        /// Optional starting Scope ID (defaults to top-level project specs/modules)
        scope: Option<String>,

        /// Starting Scope ID (same as the positional `SCOPE`)
        #[arg(long, value_name = "SCOPE", conflicts_with = "scope")]
        focus: Option<String>,

        /// Traversal depth [default: 2 for the project overview, `[graph] default_depth` for a Scope]
        #[arg(short, long)]
        depth: Option<usize>,

        /// Traverse upward (callers, parent scopes, and higher-level specs)
        #[arg(short, long)]
        reverse: bool,

        /// Approximate token budget cap; `0` disables the cap [default: 1800 for the overview, 3000 for a Scope]
        #[arg(long)]
        tokens: Option<usize>,

        /// Output format
        #[arg(long, value_enum, default_value_t = ContextFormat::Text)]
        format: ContextFormat,
    },

    /// Generate architecture & dependency graphs (text, json, mermaid, dot, or markdown atlas)
    Graph {
        /// Focus on a specific Scope subgraph (same as `--focus`)
        scope: Option<String>,

        /// Focus on a specific Scope subgraph
        #[arg(long, value_name = "SCOPE", conflicts_with = "scope")]
        focus: Option<String>,

        /// Traversal depth [default: `[graph] default_depth` in `.mela/config.toml`]
        #[arg(short, long)]
        depth: Option<usize>,

        /// Navigation direction [default: `down` for the project graph, `both` when a focus Scope is given]
        #[arg(long, value_enum)]
        direction: Option<GraphDirectionArg>,

        /// Detail expansion level (`none`: IDs, `file:start-end` & hashes; `summary`: + 1-line Intent & rationale; `full`: + full Intent)
        #[arg(short = 'e', long, value_enum, default_value_t = GraphExpandArg::None)]
        expand: GraphExpandArg,

        /// Shorthand for `--expand summary` (expand 1-line Scope Intent and `@ref` call rationale)
        #[arg(short = 'i', long)]
        intent: bool,

        /// Output format (auto-detected from `--output` extension `.json`, `.mmd`, `.dot`, `.md`)
        #[arg(long, value_enum)]
        format: Option<GraphFormat>,

        /// Write output to a file instead of stdout
        #[arg(short, long)]
        output: Option<PathBuf>,
    },

    /// Print the active AI collaboration prompt (or `--bootstrap` onboarding guide)
    Prompt {
        /// Print the incremental brownfield onboarding prompt (`non-mela -> mela`)
        #[arg(long)]
        bootstrap: bool,

        /// Regenerate the prompt file from `.mela/config.toml` instead of printing it (use instead of shell redirection)
        #[arg(long)]
        write: bool,
    },

    /// Export a clean copy of the project with all Meta-lang directives stripped (preserving ordinary comments)
    Strip {
        /// Target output directory (positional or via `-o`/`--output`)
        #[arg(value_name = "OUTPUT_DIR")]
        target_dir: Option<PathBuf>,

        /// Target output directory
        #[arg(short, long, value_name = "OUTPUT_DIR")]
        output: Option<PathBuf>,

        /// Allow writing into an existing non-empty output directory
        #[arg(long)]
        force: bool,

        /// Also strip Meta-lang directives inside `.melaignore`-ignored files
        #[arg(long)]
        all_files: bool,

        /// Copy files ignored by `.gitignore` as well (`.git/`, `.mela/`, and `.melaignore` are always omitted)
        #[arg(long)]
        no_gitignore: bool,

        /// Output format (`text` or `json`)
        #[arg(long, value_enum, default_value_t = BasicFormat::Text)]
        format: BasicFormat,
    },

    /// Run built-in MCP (Model Context Protocol) stdio server or print client registration JSON
    Mcp {
        /// Print ready-to-paste `mcpServers` JSON snippet for AI clients instead of starting the server
        #[arg(long)]
        print_config: bool,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum BasicFormat {
    Text,
    Json,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum ContextFormat {
    Text,
    Markdown,
    Json,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum GraphFormat {
    Text,
    Json,
    Mermaid,
    Dot,
    Markdown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum GraphDirectionArg {
    Down,
    Up,
    Both,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum GraphExpandArg {
    None,
    Summary,
    Full,
}

impl From<GraphExpandArg> for GraphExpand {
    fn from(value: GraphExpandArg) -> Self {
        match value {
            GraphExpandArg::None => GraphExpand::None,
            GraphExpandArg::Summary => GraphExpand::Summary,
            GraphExpandArg::Full => GraphExpand::Full,
        }
    }
}

impl From<GraphDirectionArg> for NavDirection {
    fn from(value: GraphDirectionArg) -> Self {
        match value {
            GraphDirectionArg::Down => NavDirection::Down,
            GraphDirectionArg::Up => NavDirection::Up,
            GraphDirectionArg::Both => NavDirection::Both,
        }
    }
}

pub fn run_cli(default_zero_mode: bool, bin_name: &str) -> ExitCode {
    match execute(default_zero_mode, bin_name) {
        Ok(code) => code,
        Err(err) => {
            eprintln!("error: {err:#}");
            ExitCode::from(2)
        }
    }
}

fn execute(default_zero_mode: bool, bin_name: &str) -> Result<ExitCode> {
    let cli = Cli::parse();
    let force_zero = default_zero_mode || cli.zero;
    let painter = cli.color.painter();
    let cwd = env::current_dir().context("failed to determine current directory")?;

    match cli.command {
        Commands::Init {
            name,
            lang,
            zero_mode,
            include,
            exclude,
            ignore,
            force,
        } => {
            let root = prepare_init_root(cli.root, &cwd)?;
            cmd_init(
                &root,
                InitArgs {
                    name,
                    lang: &lang,
                    zero_mode: force_zero || zero_mode,
                    include,
                    exclude,
                    ignore,
                    force,
                    bin_name,
                },
            )?;
            Ok(ExitCode::SUCCESS)
        }
        Commands::Status {
            paths,
            untracked,
            summary,
            depth,
            all_symbols,
            format,
        } => {
            let root = resolve_root(cli.root, &cwd)?;
            let cfg = MelaConfig::load_from_root(&root, force_zero)?;
            cmd_status(
                &root,
                &cwd,
                &cfg,
                StatusArgs {
                    paths: &paths,
                    show_untracked: untracked,
                    show_summary: summary,
                    summary_depth: depth,
                    all_symbols,
                    format,
                    painter,
                    bin_name,
                },
            )?;
            Ok(ExitCode::SUCCESS)
        }
        Commands::Check {
            paths,
            format,
            strict,
        } => {
            let root = resolve_root(cli.root, &cwd)?;
            let cfg = MelaConfig::load_from_root(&root, force_zero)?;
            let selected = resolve_check_paths(&root, &cwd, &paths)?;
            let need_unannotated = cfg.scope.require_fn_scope != RequireFnScope::None;
            let index = ProjectIndex::build_for_query(&root, &selected, &cfg, need_unannotated)?;
            let mut report = validate_project(&index, &cfg, strict);
            if !selected.is_empty() {
                let subset_count = index
                    .focus_files
                    .as_ref()
                    .map_or(index.scanned_files, BTreeSet::len);
                restrict_report_to_paths(&mut report, &index, &root, &selected, subset_count);
            }

            match format {
                BasicFormat::Text => out!("{}", format_check_report_styled(&report, painter)),
                BasicFormat::Json => outln!("{}", serde_json::to_string_pretty(&report)?),
            }

            if report.valid {
                Ok(ExitCode::SUCCESS)
            } else {
                Ok(ExitCode::from(1))
            }
        }
        Commands::Hash {
            scopes,
            write,
            all,
            format,
        } => {
            let root = resolve_root(cli.root, &cwd)?;
            let cfg = MelaConfig::load_from_root(&root, force_zero)?;
            cmd_hash(
                &root,
                &cfg,
                HashArgs {
                    filter_scopes: &scopes,
                    write,
                    show_all: all,
                    format,
                    painter,
                    bin_name,
                },
            )?;
            Ok(ExitCode::SUCCESS)
        }
        Commands::Search {
            terms,
            any,
            text,
            context_lines,
            limit,
            format,
        } => {
            let root = resolve_root(cli.root, &cwd)?;
            let cfg = MelaConfig::load_from_root(&root, force_zero)?;
            if text {
                cmd_search_text(
                    &root,
                    &cfg,
                    &terms,
                    any,
                    context_lines,
                    limit,
                    format,
                    painter,
                )?;
            } else {
                cmd_search(&root, &cfg, &terms, any, format, painter)?;
            }
            Ok(ExitCode::SUCCESS)
        }
        Commands::Inspect {
            scopes,
            code,
            with_deps,
            with_callers,
            max_lines,
            format,
        } => {
            let root = resolve_root(cli.root, &cwd)?;
            let cfg = MelaConfig::load_from_root(&root, force_zero)?;
            let index = ProjectIndex::build_for_query(&root, &[], &cfg, false)?;
            let code_opts = InspectCodeOptions {
                include_code: code,
                with_deps,
                with_callers,
                max_lines,
            };
            let mut views = Vec::new();
            for s in &scopes {
                let Some(mut view) = build_inspect_view(&index, s) else {
                    return Err(scope_not_found(&index, s));
                };
                if code || with_deps || with_callers {
                    attach_inspect_code(&root, &index, &mut view, code_opts);
                }
                views.push(view);
            }
            match format {
                BasicFormat::Text => {
                    for (i, v) in views.iter().enumerate() {
                        if i > 0 {
                            outln!("{}", "-".repeat(60));
                        }
                        out!("{}", format_inspect_styled(v, painter));
                    }
                }
                BasicFormat::Json => {
                    if views.len() == 1 {
                        outln!("{}", serde_json::to_string_pretty(&views[0])?);
                    } else {
                        outln!("{}", serde_json::to_string_pretty(&views)?);
                    }
                }
            }
            Ok(ExitCode::SUCCESS)
        }
        Commands::Impact {
            base,
            staged,
            code,
            format,
        } => {
            let root = resolve_root(cli.root, &cwd)?;
            let cfg = MelaConfig::load_from_root(&root, force_zero)?;
            let index = ProjectIndex::build(&root, &[], &cfg)?;
            let (diff_mode, raw_changes) =
                collect_git_diff_changes(&root, base.as_deref(), staged)?;
            let report = build_impact_report(&root, &index, diff_mode, &raw_changes, code);
            match format {
                BasicFormat::Text => out!("{}", format_impact_styled(&report, painter)),
                BasicFormat::Json => outln!("{}", serde_json::to_string_pretty(&report)?),
            }
            Ok(ExitCode::SUCCESS)
        }
        Commands::Context {
            scope,
            focus,
            depth,
            reverse,
            tokens,
            format,
        } => {
            let scope = scope.or(focus);
            let root = resolve_root(cli.root, &cwd)?;
            let cfg = MelaConfig::load_from_root(&root, force_zero)?;
            let index = ProjectIndex::build_for_query(&root, &[], &cfg, false)?;
            let effective_depth = depth.unwrap_or_else(|| {
                if scope.is_none() {
                    2
                } else {
                    cfg.graph.default_depth
                }
            });
            let effective_tokens = match tokens {
                Some(0) => None,
                Some(n) => Some(n),
                None if scope.is_none() => Some(1800),
                None => Some(3000),
            };
            let view = build_context_view(
                &index,
                &cfg,
                scope.as_deref(),
                effective_depth,
                reverse,
                effective_tokens,
            );
            if let Some(s) = scope.as_deref()
                && view.items.is_empty()
            {
                return Err(scope_not_found(&index, s));
            }
            match format {
                ContextFormat::Text => out!("{}", format_context_styled(&view, false, painter)),
                ContextFormat::Markdown => {
                    out!(
                        "{}",
                        format_context_styled(&view, true, Painter::new(false))
                    )
                }
                ContextFormat::Json => outln!("{}", serde_json::to_string_pretty(&view)?),
            }
            Ok(ExitCode::SUCCESS)
        }
        Commands::Graph {
            scope,
            focus,
            depth,
            direction,
            expand,
            intent,
            format,
            output,
        } => {
            let focus = scope.or(focus);
            let root = resolve_root(cli.root, &cwd)?;
            let cfg = MelaConfig::load_from_root(&root, force_zero)?;
            let index = ProjectIndex::build_for_query(&root, &[], &cfg, false)?;
            let effective_depth = depth.unwrap_or(cfg.graph.default_depth);
            let effective_dir: NavDirection = match direction {
                Some(d) => d.into(),
                None if focus.is_some() => NavDirection::Both,
                None => NavDirection::Down,
            };

            let mut graph = build_graph_data(
                &index,
                &cfg,
                focus.as_deref(),
                effective_depth,
                effective_dir,
            );
            graph.expand = if expand == GraphExpandArg::None && intent {
                GraphExpand::Summary
            } else {
                expand.into()
            };
            if let Some(f) = focus.as_deref()
                && graph.nodes.is_empty()
            {
                return Err(scope_not_found(&index, f));
            }

            let resolved_fmt = match (format, &output) {
                (Some(fmt), _) => fmt,
                (None, Some(out_path)) => {
                    let ext = out_path
                        .extension()
                        .and_then(|s| s.to_str())
                        .map(str::to_ascii_lowercase);
                    match ext.as_deref() {
                        Some("json") => GraphFormat::Json,
                        Some("mmd" | "mermaid") => GraphFormat::Mermaid,
                        Some("dot" | "gv") => GraphFormat::Dot,
                        Some("md" | "markdown") => GraphFormat::Markdown,
                        None | Some("txt" | "text") => GraphFormat::Text,
                        Some(other) => {
                            eprintln!(
                                "warning: unrecognized output extension `.{other}`; writing text format (pass `--format text|json|mermaid|dot|markdown` to choose explicitly)"
                            );
                            GraphFormat::Text
                        }
                    }
                }
                (None, None) => GraphFormat::Text,
            };

            let text_painter = if output.is_some() {
                Painter::new(false)
            } else {
                painter
            };

            let rendered = match resolved_fmt {
                GraphFormat::Text => format_graph_text_styled(&graph, text_painter),
                GraphFormat::Json => serde_json::to_string_pretty(&graph)? + "\n",
                GraphFormat::Mermaid => format_mermaid(&graph),
                GraphFormat::Dot => format_dot(&graph),
                GraphFormat::Markdown => format_markdown_atlas(&graph),
            };

            if let Some(out_path) = output {
                if let Some(parent) = out_path.parent()
                    && !parent.as_os_str().is_empty()
                {
                    fs::create_dir_all(parent)
                        .with_context(|| format!("failed to create {}", parent.display()))?;
                }
                fs::write(&out_path, rendered)
                    .with_context(|| format!("failed to write graph to {}", out_path.display()))?;
                outln!("Wrote graph ({resolved_fmt:?}) to {}", out_path.display());
            } else {
                out!("{rendered}");
            }
            Ok(ExitCode::SUCCESS)
        }
        Commands::Prompt { bootstrap, write } => {
            let root = resolve_root(cli.root, &cwd)?;
            let cfg = MelaConfig::load_from_root(&root, force_zero)?;
            if write {
                let path = prompt_path(&root, &cfg, bootstrap);
                if let Some(parent) = path.parent() {
                    fs::create_dir_all(parent)?;
                }
                fs::write(&path, render_prompt_kind(&cfg, bin_name, bootstrap))?;
                let shown = path.strip_prefix(&root).unwrap_or(&path);
                outln!(
                    "Wrote {} prompt to {}",
                    if bootstrap { "bootstrap" } else { "workflow" },
                    shown.display()
                );
                return Ok(ExitCode::SUCCESS);
            }
            let prompt = load_or_render_prompt(&root, &cfg, bin_name, bootstrap)?;
            out!("{prompt}");
            Ok(ExitCode::SUCCESS)
        }
        Commands::Strip {
            target_dir,
            output,
            force,
            all_files,
            no_gitignore,
            format,
        } => {
            let chosen = match (target_dir, output) {
                (Some(a), Some(b)) if a != b => {
                    bail!(
                        "conflicting output directories `{}` and `{}` (specify positional `<OUTPUT_DIR>` or `-o <OUTPUT_DIR>`, not both)",
                        a.display(),
                        b.display()
                    );
                }
                (Some(a), _) => a,
                (None, Some(b)) => b,
                (None, None) => {
                    bail!(
                        "missing output directory (usage: `{bin_name} strip -o <OUTPUT_DIR>` or `{bin_name} strip <OUTPUT_DIR>`)"
                    );
                }
            };
            let abs_out = if chosen.is_absolute() {
                chosen
            } else {
                cwd.join(chosen)
            };
            let root = resolve_root(cli.root, &cwd)?;
            let cfg = MelaConfig::load_from_root(&root, force_zero)?;
            let summary = strip_workspace(
                &root,
                &abs_out,
                &cfg,
                StripOptions {
                    force,
                    all_files,
                    no_gitignore,
                },
            )?;
            match format {
                BasicFormat::Text => {
                    outln!(
                        "{} Exported {} file(s) to {} ({} file(s) stripped, {} Meta-lang directive(s) removed; ordinary comments preserved).",
                        painter.green("OK:"),
                        summary.copied_files,
                        summary.output_dir,
                        summary.stripped_files,
                        summary.removed_directives
                    );
                }
                BasicFormat::Json => {
                    outln!("{}", serde_json::to_string_pretty(&summary)?);
                }
            }
            Ok(ExitCode::SUCCESS)
        }
        Commands::Mcp { print_config } => {
            if print_config {
                let explicit = match cli.root {
                    Some(p) => Some(resolve_root(Some(p), &cwd)?),
                    None => None,
                };
                outln!("{}", format_mcp_config(bin_name, explicit.as_deref()));
                return Ok(ExitCode::SUCCESS);
            }
            let root = resolve_root(cli.root, &cwd)?;
            run_mcp_stdio(root, force_zero, bin_name)?;
            Ok(ExitCode::SUCCESS)
        }
    }
}

fn resolve_root(explicit_root: Option<PathBuf>, cwd: &Path) -> Result<PathBuf> {
    match explicit_root {
        Some(p) => {
            let abs = if p.is_absolute() {
                p.clone()
            } else {
                cwd.join(&p)
            };
            if !abs.exists() {
                bail!("project root `{}` does not exist", p.display());
            }
            if !abs.is_dir() {
                bail!("project root `{}` is not a directory", p.display());
            }
            canonical_path(&abs)
        }
        None => canonical_path(&MelaConfig::find_project_root(cwd)),
    }
}

fn prepare_init_root(explicit_root: Option<PathBuf>, cwd: &Path) -> Result<PathBuf> {
    let p = explicit_root.unwrap_or_else(|| cwd.to_path_buf());
    let abs = if p.is_absolute() {
        p.clone()
    } else {
        cwd.join(&p)
    };
    if abs.exists() && !abs.is_dir() {
        bail!("project root `{}` is not a directory", p.display());
    }
    fs::create_dir_all(&abs).with_context(|| format!("failed to create {}", abs.display()))?;
    canonical_path(&abs)
}

fn canonical_path(p: &Path) -> Result<PathBuf> {
    let canonical =
        fs::canonicalize(p).with_context(|| format!("failed to resolve `{}`", p.display()))?;
    Ok(strip_verbatim_prefix(canonical))
}

// Windows `canonicalize` yields `\\?\C:\...`; keep the conventional drive form for display.
#[cfg(windows)]
fn strip_verbatim_prefix(p: PathBuf) -> PathBuf {
    let s = p.to_string_lossy();
    match s.strip_prefix(r"\\?\") {
        Some(rest) if !rest.starts_with(r"UNC\") => PathBuf::from(rest),
        _ => p,
    }
}

#[cfg(not(windows))]
fn strip_verbatim_prefix(p: PathBuf) -> PathBuf {
    p
}

/// Resolves `check` path arguments cwd-first (like git), then root-relative; rejects missing/outside paths.
fn resolve_check_paths(root: &Path, cwd: &Path, paths: &[PathBuf]) -> Result<Vec<PathBuf>> {
    let mut out = Vec::new();
    for p in paths {
        let candidate = if p.is_absolute() {
            p.clone()
        } else {
            let from_cwd = cwd.join(p);
            if from_cwd.exists() && canonical_path(&from_cwd).is_ok_and(|abs| abs.starts_with(root))
            {
                from_cwd
            } else {
                root.join(p)
            }
        };
        if !candidate.exists() {
            bail!("path `{}` does not exist", p.display());
        }
        let abs = canonical_path(&candidate)?;
        if !abs.starts_with(root) {
            bail!(
                "path `{}` is outside the project root {}",
                p.display(),
                root.display()
            );
        }
        out.push(abs);
    }
    Ok(out)
}

/// Narrows a whole-project report to the selected paths so cross-file refs are not false positives.
fn restrict_report_to_paths(
    report: &mut CheckReport,
    index: &ProjectIndex,
    root: &Path,
    selected: &[PathBuf],
    scanned_files: usize,
) {
    let prefixes: Vec<String> = selected
        .iter()
        .map(|p| to_rel_slash_path(root, p))
        .collect();
    let config_rel = format!("{MELA_DIR}/{CONFIG_FILE}");
    let in_selection = |file: &str| {
        prefixes.iter().any(|pre| {
            pre.is_empty()
                || file == pre
                || file
                    .strip_prefix(pre.as_str())
                    .is_some_and(|rest| rest.starts_with('/'))
        })
    };
    let keep_file = |file: &str| file == config_rel || in_selection(file);

    report
        .diagnostics
        .retain(|d| d.file.as_deref().is_none_or(keep_file));
    report
        .snippets
        .retain(|key, _| key.rsplit_once(':').is_none_or(|(file, _)| keep_file(file)));
    let count = |sev: Severity| {
        report
            .diagnostics
            .iter()
            .filter(|d| d.severity == sev)
            .count()
    };
    report.error_count = count(Severity::Error);
    report.warning_count = count(Severity::Warning);
    report.info_count = count(Severity::Info);
    report.valid = report.error_count == 0;
    report.scope_count = index
        .scopes
        .values()
        .filter(|s| in_selection(&s.span.file))
        .count();
    report.reference_count = index
        .references
        .iter()
        .filter(|r| in_selection(&r.span.file))
        .count();
    report.scanned_files = scanned_files;
}

/// Builds a "scope not found" error with substring matches or close (typo-distance) suggestions.
fn scope_not_found(index: &ProjectIndex, query: &str) -> anyhow::Error {
    if index.scopes.is_empty() {
        return anyhow::anyhow!(
            "scope `{query}` not found in project (project has 0 Scopes; run `status --untracked` to inspect candidate symbols)"
        );
    }
    let q_low = query.to_lowercase();
    let substring: Vec<&str> = index
        .scopes
        .keys()
        .filter(|k| k.to_lowercase().contains(&q_low))
        .take(6)
        .map(String::as_str)
        .collect();
    if !substring.is_empty() {
        return anyhow::anyhow!(
            "scope `{query}` not found in project (did you mean: {}?)",
            substring.join(", ")
        );
    }
    let max_dist = (query.chars().count() / 4).max(2);
    let mut close: Vec<(usize, &str)> = index
        .scopes
        .keys()
        .filter_map(|k| {
            let k_low = k.to_lowercase();
            let leaf_dist = k_low
                .rsplit_once('.')
                .map(|(_, leaf)| edit_distance(&q_low, leaf))
                .unwrap_or(usize::MAX);
            let d = edit_distance(&q_low, &k_low).min(leaf_dist);
            (d <= max_dist).then_some((d, k.as_str()))
        })
        .collect();
    close.sort();
    if close.is_empty() {
        anyhow::anyhow!("scope `{query}` not found in project (try `search <term>`)")
    } else {
        let names: Vec<&str> = close.iter().take(5).map(|(_, k)| *k).collect();
        anyhow::anyhow!(
            "scope `{query}` not found in project (did you mean: {}?)",
            names.join(", ")
        )
    }
}

fn edit_distance(a: &str, b: &str) -> usize {
    let b_chars: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=b_chars.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut cur = vec![i + 1; b_chars.len() + 1];
        for (j, cb) in b_chars.iter().enumerate() {
            let sub = prev[j] + usize::from(ca != *cb);
            cur[j + 1] = sub.min(prev[j + 1] + 1).min(cur[j] + 1);
        }
        prev = cur;
    }
    prev[b_chars.len()]
}

/// Pads plain text by character width before passing it to ANSI `Painter` helpers.
fn pad_right(raw: &str, width: usize) -> String {
    let visible = raw.chars().count();
    if visible >= width {
        raw.to_string()
    } else {
        format!("{raw}{}", " ".repeat(width - visible))
    }
}

fn truncate_chars(s: &str, max_chars: usize) -> String {
    let mut chars = s.chars();
    let head: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{}...", head.trim_end())
    } else {
        head
    }
}

struct InitArgs<'a> {
    name: Option<String>,
    lang: &'a str,
    zero_mode: bool,
    include: Vec<String>,
    exclude: Vec<String>,
    ignore: Vec<String>,
    force: bool,
    bin_name: &'a str,
}

fn cmd_init(root: &Path, args: InitArgs<'_>) -> Result<()> {
    let mela_dir = root.join(MELA_DIR);
    let cfg_path = mela_dir.join(CONFIG_FILE);
    let prompt_path = mela_dir.join(PROMPT_FILE);
    let bootstrap_path = mela_dir.join(BOOTSTRAP_FILE);
    let gitignore_path = mela_dir.join(".gitignore");
    let melaignore_path = root.join(".melaignore");

    if cfg_path.exists() && !args.force {
        bail!(
            "{} already exists (pass `--force` to overwrite)",
            cfg_path.display()
        );
    }

    fs::create_dir_all(&mela_dir)?;

    if let Some(outer) = root.ancestors().skip(1).find(|a| a.join(MELA_DIR).is_dir()) {
        eprintln!(
            "warning: creating a nested Meta-lang project inside {} (commands run below {} will use this nested `.mela/` instead)",
            outer.display(),
            root.display()
        );
    }

    let mut cfg = MelaConfig::default();
    cfg.project.name = args.name.unwrap_or_else(|| {
        root.file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("project")
            .to_string()
    });
    cfg.intent.language = args.lang.to_string();
    if args.zero_mode {
        cfg.language.mode = AdapterMode::Zero;
    }
    if !args.include.is_empty() {
        cfg.project.include = args.include;
    }
    if !args.exclude.is_empty() {
        for pat in args.exclude {
            if !cfg.project.exclude.contains(&pat) {
                cfg.project.exclude.push(pat);
            }
        }
    }

    fs::write(&cfg_path, cfg.to_commented_toml()?)?;
    fs::write(&prompt_path, render_prompt(&cfg, args.bin_name))?;
    fs::write(
        &bootstrap_path,
        render_bootstrap_prompt(&cfg, args.bin_name),
    )?;
    if !gitignore_path.exists() {
        fs::write(&gitignore_path, "cache.json\n")?;
    }

    if !args.ignore.is_empty() {
        let mut content = if melaignore_path.exists() {
            fs::read_to_string(&melaignore_path)?
        } else {
            "# Paths ignored by Meta-lang (`mela`)\n".to_string()
        };
        if !content.ends_with('\n') {
            content.push('\n');
        }
        for pat in &args.ignore {
            if !content.lines().any(|l| l.trim() == pat.trim()) {
                content.push_str(pat);
                content.push('\n');
            }
        }
        fs::write(&melaignore_path, content)?;
    }

    outln!(
        "Initialized Meta-lang in {} (mode: {:?}, language: {})",
        mela_dir.display(),
        cfg.language.mode,
        cfg.intent.language
    );
    outln!("  Config:    {}", cfg_path.display());
    outln!("  Prompt:    {}", prompt_path.display());
    outln!("  Bootstrap: {}", bootstrap_path.display());
    if !args.ignore.is_empty() {
        outln!("  Ignore:    {}", melaignore_path.display());
    }
    outln!(
        "Next: run `{} prompt` (greenfield) or `{} prompt --bootstrap` & `{} status --untracked` (existing repo).",
        args.bin_name,
        args.bin_name,
        args.bin_name
    );
    Ok(())
}

#[derive(Serialize)]
struct UntrackedSymbolItem {
    name: String,
    kind: String,
    is_public: bool,
    line: usize,
    governed_by_file_scope: bool,
}

#[derive(Serialize)]
struct DirectoryCoverageSummary {
    directory: String,
    scanned_files: usize,
    governed_files: usize,
    untracked_files: usize,
    coverage_pct: u8,
    untracked_public_symbols: usize,
    untracked_private_symbols: usize,
}

#[derive(Serialize)]
struct StatusReport {
    root: String,
    cli_version: String,
    annotation_spec: String,
    data_spec: String,
    project_name: String,
    mode: String,
    language: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    filter_paths: Vec<String>,
    scanned_files: usize,
    scanned_by_ext: BTreeMap<String, usize>,
    ignored_files: usize,
    governed_files: usize,
    scope_count: usize,
    synced_scopes: usize,
    unsynced_scopes: usize,
    reference_count: usize,
    stale_references: usize,
    valid: bool,
    error_count: usize,
    warning_count: usize,
    total_symbols: usize,
    scoped_symbols: usize,
    file_scoped_symbols: usize,
    untracked_public_symbols: usize,
    untracked_private_symbols: usize,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    directory_summary: Vec<DirectoryCoverageSummary>,
    untracked_by_file: BTreeMap<String, Vec<UntrackedSymbolItem>>,
}

struct StatusArgs<'a> {
    paths: &'a [PathBuf],
    show_untracked: bool,
    show_summary: bool,
    summary_depth: Option<usize>,
    all_symbols: bool,
    format: BasicFormat,
    painter: Painter,
    bin_name: &'a str,
}

fn normalize_status_filter_paths(
    root: &Path,
    cwd: &Path,
    paths: &[PathBuf],
) -> Result<Vec<String>> {
    let mut filters = Vec::new();
    for p in paths {
        let candidate = if p.is_absolute() {
            p.clone()
        } else {
            let from_cwd = cwd.join(p);
            if from_cwd.exists() && canonical_path(&from_cwd).is_ok_and(|abs| abs.starts_with(root))
            {
                from_cwd
            } else {
                root.join(p)
            }
        };
        let rel = if candidate.exists() {
            let abs = canonical_path(&candidate)?;
            if !abs.starts_with(root) {
                bail!(
                    "path `{}` is outside the project root {}",
                    p.display(),
                    root.display()
                );
            }
            abs.strip_prefix(root)
                .unwrap_or(Path::new(""))
                .to_string_lossy()
                .replace('\\', "/")
        } else {
            p.to_string_lossy()
                .replace('\\', "/")
                .trim_start_matches("./")
                .trim_matches('/')
                .to_string()
        };
        let clean = rel.trim_matches('/').to_string();
        if !clean.is_empty() && clean != "." {
            filters.push(clean);
        }
    }
    filters.sort();
    filters.dedup();
    Ok(filters)
}

fn matches_path_filters(rel_path: &str, filters: &[String]) -> bool {
    if filters.is_empty() {
        return true;
    }
    filters.iter().any(|prefix| {
        rel_path == prefix
            || (rel_path.len() > prefix.len()
                && rel_path.starts_with(prefix.as_str())
                && rel_path.as_bytes()[prefix.len()] == b'/')
    })
}

fn directory_bucket(rel_path: &str, depth: usize) -> String {
    let Some((dir, _)) = rel_path.rsplit_once('/') else {
        return ".".to_string();
    };
    let take = depth.max(1);
    dir.split('/').take(take).collect::<Vec<_>>().join("/")
}

fn cmd_status(root: &Path, cwd: &Path, cfg: &MelaConfig, args: StatusArgs<'_>) -> Result<()> {
    let StatusArgs {
        paths,
        show_untracked,
        show_summary,
        summary_depth,
        all_symbols,
        format,
        painter: p,
        bin_name,
    } = args;

    let filter_paths = normalize_status_filter_paths(root, cwd, paths)?;
    let index = ProjectIndex::build_for_query(root, &[], cfg, true)?;
    let scanned_by_ext = index.scanned_by_ext.clone();
    let check = validate_project(&index, cfg, false);

    let synced_scopes = index.scopes.values().filter(|s| s.hash_matches()).count();
    let unsynced_scopes = index.scopes.len().saturating_sub(synced_scopes);
    let stale_references = index
        .edges
        .iter()
        .filter(|e| matches!(e.kind, RelationKind::Depends | RelationKind::Implements) && e.stale)
        .count();

    let governed_files_set: BTreeSet<&str> = index
        .scopes
        .values()
        .map(|s| s.span.file.as_str())
        .collect();

    // Index scopes and ignored spans per file so symbol classification is O(symbols) instead of O(symbols * scopes).
    let mut scopes_by_file: BTreeMap<&str, Vec<&Scope>> = BTreeMap::new();
    for s in index.scopes.values() {
        scopes_by_file
            .entry(s.span.file.as_str())
            .or_default()
            .push(s);
    }
    let mut ignored_spans_by_file: BTreeMap<&str, Vec<(usize, usize)>> = BTreeMap::new();
    for (f, s, e) in &index.ignored_symbol_spans {
        ignored_spans_by_file
            .entry(f.as_str())
            .or_default()
            .push((*s, *e));
    }

    let mut scoped_symbols = 0usize;
    let mut file_scoped_symbols = 0usize;
    let mut untracked_public = 0usize;
    let mut untracked_private = 0usize;
    let mut untracked_by_file: BTreeMap<String, Vec<UntrackedSymbolItem>> = BTreeMap::new();
    let mut file_untracked_counts: BTreeMap<&str, (usize, usize)> = BTreeMap::new();

    for sym in &index.symbols {
        if !matches_path_filters(&sym.file, &filter_paths) {
            continue;
        }
        let explicitly_ignored =
            ignored_spans_by_file
                .get(sym.file.as_str())
                .is_some_and(|spans| {
                    spans
                        .iter()
                        .any(|&(s, e)| s <= sym.start_line && sym.end_line <= e)
                });
        if explicitly_ignored {
            continue;
        }

        let file_scopes = scopes_by_file
            .get(sym.file.as_str())
            .map(Vec::as_slice)
            .unwrap_or(&[]);

        let directly_scoped = file_scopes.iter().any(|s| {
            s.boundary_style != BoundaryStyle::WholeFile
                && s.kind != "module"
                && s.span.start_line <= sym.start_line
                && s.span.end_line >= sym.end_line
        });
        if directly_scoped {
            scoped_symbols += 1;
            continue;
        }

        let governed_by_file_scope = file_scopes.iter().any(|s| {
            (s.boundary_style == BoundaryStyle::WholeFile || s.kind == "module")
                && s.span.start_line <= sym.start_line
                && s.span.end_line >= sym.end_line
        });
        if governed_by_file_scope {
            file_scoped_symbols += 1;
            if all_symbols {
                untracked_by_file
                    .entry(sym.file.clone())
                    .or_default()
                    .push(UntrackedSymbolItem {
                        name: sym.name.clone(),
                        kind: sym.kind.clone(),
                        is_public: sym.is_public,
                        line: sym.start_line,
                        governed_by_file_scope: true,
                    });
            }
            continue;
        }

        // Constants are indexed for `mela search`, not as standalone scope onboarding targets
        if sym.kind == "const" {
            if all_symbols {
                untracked_by_file
                    .entry(sym.file.clone())
                    .or_default()
                    .push(UntrackedSymbolItem {
                        name: sym.name.clone(),
                        kind: sym.kind.clone(),
                        is_public: sym.is_public,
                        line: sym.start_line,
                        governed_by_file_scope: false,
                    });
            }
            continue;
        }

        let counts = file_untracked_counts.entry(sym.file.as_str()).or_default();
        if sym.is_public {
            untracked_public += 1;
            counts.0 += 1;
        } else {
            untracked_private += 1;
            counts.1 += 1;
        }

        if sym.is_public || all_symbols {
            untracked_by_file
                .entry(sym.file.clone())
                .or_default()
                .push(UntrackedSymbolItem {
                    name: sym.name.clone(),
                    kind: sym.kind.clone(),
                    is_public: sym.is_public,
                    line: sym.start_line,
                    governed_by_file_scope: false,
                });
        }
    }

    let effective_summary_depth = summary_depth.unwrap_or_else(|| {
        if filter_paths.is_empty() {
            3
        } else {
            filter_paths
                .iter()
                .map(|fp| fp.split('/').count() + 1)
                .max()
                .unwrap_or(3)
        }
    });

    let directory_summary = if show_summary {
        let mut buckets: BTreeMap<String, (usize, usize, usize, usize)> = BTreeMap::new();
        for rel in &index.scanned_file_paths {
            if !matches_path_filters(rel, &filter_paths) {
                continue;
            }
            let dir = directory_bucket(rel, effective_summary_depth);
            let entry = buckets.entry(dir).or_default();
            entry.0 += 1;
            if governed_files_set.contains(rel.as_str()) {
                entry.1 += 1;
            }
            if let Some(&(pub_c, priv_c)) = file_untracked_counts.get(rel.as_str()) {
                entry.2 += pub_c;
                entry.3 += priv_c;
            }
        }
        let mut rows: Vec<DirectoryCoverageSummary> = buckets
            .into_iter()
            .map(|(directory, (scanned, governed, pub_syms, priv_syms))| {
                let untracked_files = scanned.saturating_sub(governed);
                let coverage_pct = (governed * 100)
                    .checked_div(scanned)
                    .map_or(100, |p| p.min(100) as u8);
                DirectoryCoverageSummary {
                    directory,
                    scanned_files: scanned,
                    governed_files: governed,
                    untracked_files,
                    coverage_pct,
                    untracked_public_symbols: pub_syms,
                    untracked_private_symbols: priv_syms,
                }
            })
            .collect();
        rows.sort_by(|a, b| {
            b.untracked_public_symbols
                .cmp(&a.untracked_public_symbols)
                .then_with(|| b.untracked_files.cmp(&a.untracked_files))
                .then_with(|| a.directory.cmp(&b.directory))
        });
        rows
    } else {
        Vec::new()
    };

    let filtered_scanned_files = if filter_paths.is_empty() {
        index.scanned_files
    } else {
        index
            .scanned_file_paths
            .iter()
            .filter(|f| matches_path_filters(f, &filter_paths))
            .count()
    };
    let filtered_governed_files = if filter_paths.is_empty() {
        governed_files_set.len()
    } else {
        governed_files_set
            .iter()
            .filter(|f| matches_path_filters(f, &filter_paths))
            .count()
    };

    let report = StatusReport {
        root: root.display().to_string(),
        cli_version: CLI_VERSION.to_string(),
        annotation_spec: cfg.versions.annotation_spec.clone(),
        data_spec: cfg.versions.data_spec.clone(),
        project_name: cfg.project.name.clone(),
        mode: format!("{:?}", cfg.language.mode).to_lowercase(),
        language: cfg.intent.language.clone(),
        filter_paths: filter_paths.clone(),
        scanned_files: filtered_scanned_files,
        scanned_by_ext,
        ignored_files: index.ignored_files.len(),
        governed_files: filtered_governed_files,
        scope_count: index.scopes.len(),
        synced_scopes,
        unsynced_scopes,
        reference_count: index.references.len(),
        stale_references,
        valid: check.valid,
        error_count: check.error_count,
        warning_count: check.warning_count,
        total_symbols: index.symbols.len(),
        scoped_symbols,
        file_scoped_symbols,
        untracked_public_symbols: untracked_public,
        untracked_private_symbols: untracked_private,
        directory_summary,
        untracked_by_file,
    };

    match format {
        BasicFormat::Json => {
            outln!("{}", serde_json::to_string_pretty(&report)?);
        }
        BasicFormat::Text => {
            let health = if report.valid {
                p.green("VALID")
            } else {
                p.red(&format!("INVALID ({} error(s))", report.error_count))
            };
            outln!(
                "Project:    {} (mode: {}, lang: {}) [{}]",
                p.bold(&report.project_name),
                report.mode,
                report.language,
                health
            );
            outln!("{} {}", p.dim("Root:      "), report.root);
            if !report.filter_paths.is_empty() {
                outln!("Filter:     {}", report.filter_paths.join(", "));
            }
            outln!(
                "Versions:   cli v{} | annotation-spec v{} | .mela data-spec v{}",
                report.cli_version,
                report.annotation_spec,
                report.data_spec
            );
            outln!(
                "Files:      {} scanned{}, {} with Scopes, {} ignored via @scope.ignore-file",
                report.scanned_files,
                if report.filter_paths.is_empty() {
                    format_ext_breakdown(&report.scanned_by_ext)
                } else {
                    String::new()
                },
                report.governed_files,
                report.ignored_files
            );
            outln!(
                "Scopes:     {} total ({} synced, {} unsynced)",
                report.scope_count,
                report.synced_scopes,
                report.unsynced_scopes
            );
            outln!(
                "References: {} total ({} stale)",
                report.reference_count,
                report.stale_references
            );
            if report.file_scoped_symbols > 0 {
                outln!(
                    "Symbols:    {} directly scoped, {} in file/module scopes | {} public untracked, {} internal untracked",
                    report.scoped_symbols,
                    report.file_scoped_symbols,
                    report.untracked_public_symbols,
                    report.untracked_private_symbols
                );
            } else {
                outln!(
                    "Symbols:    {} directly scoped | {} public untracked, {} internal untracked",
                    report.scoped_symbols,
                    report.untracked_public_symbols,
                    report.untracked_private_symbols
                );
            }

            if show_summary {
                if report.directory_summary.is_empty() {
                    outln!(
                        "\n{}",
                        p.dim("No scanned files matched the specified path filter.")
                    );
                } else {
                    outln!(
                        "\nDirectory Coverage Summary (depth {}, sorted by remaining untracked work):",
                        effective_summary_depth
                    );
                    let dir_width = report
                        .directory_summary
                        .iter()
                        .map(|d| d.directory.chars().count())
                        .max()
                        .unwrap_or(9)
                        .clamp(12, 48);
                    outln!(
                        "  {}  {:>6}  {:>6}  {:>5}  {:>9}  {:>8}",
                        pad_right("Directory", dir_width),
                        "Files",
                        "Scoped",
                        "Cov%",
                        "Untracked",
                        "Pub Syms"
                    );
                    for row in &report.directory_summary {
                        let cov = format!("{}%", row.coverage_pct);
                        let cov_colored =
                            if row.untracked_public_symbols == 0 && row.untracked_files == 0 {
                                p.green(&format!("{cov:>5}"))
                            } else if row.governed_files > 0 {
                                p.yellow(&format!("{cov:>5}"))
                            } else {
                                p.dim(&format!("{cov:>5}"))
                            };
                        outln!(
                            "  {}  {:>6}  {:>6}  {}  {:>9}  {:>8}",
                            pad_right(&row.directory, dir_width),
                            row.scanned_files,
                            row.governed_files,
                            cov_colored,
                            row.untracked_files,
                            row.untracked_public_symbols
                        );
                    }
                }
            }

            if show_untracked || all_symbols {
                if report.untracked_by_file.is_empty() {
                    outln!(
                        "\n{}",
                        p.green("No untracked symbols matching filter (all symbols governed or ignored).")
                    );
                } else {
                    outln!("\nUntracked Candidate Symbols (leaf-first onboarding candidates):");
                    for (file, syms) in &report.untracked_by_file {
                        outln!("  {} ({} symbol(s)):", p.cyan(file), syms.len());
                        let kind_width = syms
                            .iter()
                            .map(|s| {
                                let vis = if s.is_public { "pub" } else { "priv" };
                                vis.len() + 3 + s.kind.chars().count()
                            })
                            .max()
                            .unwrap_or(0)
                            .max(14);
                        let name_width = syms
                            .iter()
                            .map(|s| s.name.chars().count())
                            .max()
                            .unwrap_or(0)
                            .min(48);
                        for sym in syms {
                            let vis = if sym.is_public { "pub" } else { "priv" };
                            let kind_tag = pad_right(&format!("[{vis} {}]", sym.kind), kind_width);
                            let padded_name = pad_right(&sym.name, name_width);
                            let mod_note = if sym.governed_by_file_scope {
                                " (inside file/module scope)"
                            } else {
                                ""
                            };
                            outln!(
                                "    - {} {} @ {}:{}{}",
                                kind_tag,
                                p.bold(&padded_name),
                                file,
                                sym.line,
                                p.dim(mod_note)
                            );
                        }
                    }
                }
            } else if !show_summary && report.untracked_public_symbols > 0 {
                outln!(
                    "Hint:       run `{bin_name} status --summary` for directory coverage or `{bin_name} status --untracked [dir]` to inspect {} untracked public symbol(s).",
                    report.untracked_public_symbols
                );
            }
            if !cfg.project.include.is_empty() {
                outln!(
                    "Note:       [project] include restricts scanning to {} explicit entry(ies); prefer whole-repo scanning + `.melaignore` so new implementation files are tracked automatically.",
                    cfg.project.include.len()
                );
            }
        }
    }

    Ok(())
}

fn format_ext_breakdown(by_ext: &BTreeMap<String, usize>) -> String {
    if by_ext.is_empty() {
        return String::new();
    }
    let mut items: Vec<(&str, usize)> = by_ext.iter().map(|(k, v)| (k.as_str(), *v)).collect();
    items.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)));
    let max_shown = if items.len() <= 6 { items.len() } else { 5 };
    let mut parts: Vec<String> = items[..max_shown]
        .iter()
        .map(|(ext, count)| format!("{count} {ext}"))
        .collect();
    if items.len() > max_shown {
        let rest: usize = items[max_shown..].iter().map(|(_, c)| *c).sum();
        parts.push(format!("+{rest} other"));
    }
    format!(" ({})", parts.join(", "))
}

#[derive(Serialize)]
struct ScopeLocalIssue {
    code: DiagnosticCode,
    location: String,
    message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    hint: Option<String>,
}

#[derive(Serialize)]
struct HashEntryReport {
    id: String,
    file: String,
    line: usize,
    declared_hash: Option<String>,
    computed_hash: String,
    status: String,
    updated: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    local_issues: Vec<ScopeLocalIssue>,
    stale_callers: Vec<StaleCallerInfo>,
}

#[derive(Serialize)]
struct StaleCallerInfo {
    caller: String,
    location: String,
    declared_version: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    source_line: Option<String>,
}

#[derive(Serialize)]
struct HashCommandReport {
    root: String,
    updated_count: usize,
    entries: Vec<HashEntryReport>,
}

#[derive(Serialize)]
struct SearchHit {
    id: String,
    kind: String,
    location: String,
    hash: String,
    intent: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    matched_symbols: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    matched_lines: Vec<String>,
    callers: Vec<String>,
    callees: Vec<String>,
    #[serde(skip)]
    matched_groups: usize,
    #[serde(skip)]
    rank_score: usize,
}

struct UntrackedSearchHit {
    name: String,
    kind: String,
    location: String,
    matched_lines: Vec<String>,
    rank_score: usize,
}

fn split_identifier_words(s: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut cur = String::new();
    let chars: Vec<char> = s.chars().collect();
    for i in 0..chars.len() {
        let c = chars[i];
        if c == '_' || c == '-' {
            if !cur.is_empty() {
                words.push(std::mem::take(&mut cur));
            }
            continue;
        }
        if i > 0 && c.is_ascii_uppercase() {
            let prev = chars[i - 1];
            let next_lower = chars.get(i + 1).is_some_and(|n| n.is_ascii_lowercase());
            if (prev.is_ascii_lowercase()
                || prev.is_ascii_digit()
                || (prev.is_ascii_uppercase() && next_lower))
                && !cur.is_empty()
            {
                words.push(std::mem::take(&mut cur));
            }
        }
        cur.push(c.to_ascii_lowercase());
    }
    if !cur.is_empty() {
        words.push(cur);
    }
    words
}

fn expand_identifier_regex_branch(part: &str) -> String {
    let is_ident = part.len() >= 3
        && part
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
    if !is_ident {
        return part.to_string();
    }
    let words = split_identifier_words(part);
    if words.len() >= 2 {
        let flex = words
            .iter()
            .map(|w| regex::escape(w))
            .collect::<Vec<_>>()
            .join("[_-]?");
        format!("(?:{}|{flex})", regex::escape(part))
    } else {
        part.to_string()
    }
}

fn expand_raw_search_terms(terms: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for raw in terms {
        let t = raw.trim();
        let has_regex_meta = t.contains([
            '|', '.', '*', '+', '?', '(', ')', '[', ']', '{', '}', '^', '$', '\\',
        ]);
        if !has_regex_meta && t.chars().any(char::is_whitespace) {
            for sub in t.split_whitespace() {
                out.push(sub.to_string());
            }
        } else {
            out.push(raw.clone());
        }
    }
    out
}

enum QueryGroup {
    Regex { re: regex::Regex, alts: Vec<String> },
    LiteralAlts(Vec<String>),
}

impl QueryGroup {
    fn compile(raw_term: &str) -> Option<Self> {
        let trimmed = raw_term.trim();
        if trimmed.is_empty() {
            return None;
        }
        let raw_parts: Vec<&str> = trimmed
            .split('|')
            .map(str::trim)
            .filter(|part| !part.is_empty())
            .collect();
        if raw_parts.is_empty() {
            return None;
        }
        let mut alts: Vec<String> = Vec::new();
        for part in &raw_parts {
            let low = part.to_lowercase();
            if !alts.contains(&low) {
                alts.push(low);
            }
            let words = split_identifier_words(part);
            if words.len() >= 2 {
                for variant in [words.join("_"), words.join("-"), words.join("")] {
                    if !alts.contains(&variant) {
                        alts.push(variant);
                    }
                }
            }
        }
        let build = |pattern: &str| {
            regex::RegexBuilder::new(pattern)
                .case_insensitive(true)
                .multi_line(true)
                .build()
                .ok()
                .filter(|re| !re.is_match(""))
        };
        let expanded_branches: Vec<String> = raw_parts
            .iter()
            .map(|part| expand_identifier_regex_branch(part))
            .collect();
        // Patterns matching the empty string (e.g. a trailing `foo|`) would match every Scope.
        let regex = build(&expanded_branches.join("|"))
            .or_else(|| build(&raw_parts.join("|")))
            .or_else(|| build(trimmed));
        match regex {
            Some(re) => Some(Self::Regex { re, alts }),
            None if !alts.is_empty() => Some(Self::LiteralAlts(alts)),
            None => None,
        }
    }

    fn is_match(&self, text: &str) -> bool {
        match self {
            Self::Regex { re, .. } => re.is_match(text),
            Self::LiteralAlts(alts) => {
                let low = text.to_lowercase();
                alts.iter().any(|alt| low.contains(alt))
            }
        }
    }

    fn alts(&self) -> &[String] {
        match self {
            Self::Regex { alts, .. } | Self::LiteralAlts(alts) => alts,
        }
    }
}

fn cmd_search(
    root: &Path,
    cfg: &MelaConfig,
    terms: &[String],
    match_any: bool,
    format: BasicFormat,
    p: Painter,
) -> Result<()> {
    let expanded_terms = expand_raw_search_terms(terms);
    let groups: Vec<QueryGroup> = expanded_terms
        .iter()
        .filter_map(|t| QueryGroup::compile(t))
        .collect();
    if groups.is_empty() {
        bail!(
            "search pattern {:?} is empty (pass a keyword, regex, or `a|b` alternation)",
            terms.join(" ")
        );
    }
    let index = ProjectIndex::build(root, &[], cfg)?;

    let mut file_lines_cache: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let scopes_by_file: BTreeMap<&str, Vec<&Scope>> = {
        let mut map: BTreeMap<&str, Vec<&Scope>> = BTreeMap::new();
        for s in index.scopes.values() {
            map.entry(s.span.file.as_str()).or_default().push(s);
        }
        map
    };
    let symbols_by_file: BTreeMap<&str, Vec<&crate::model::AstSymbol>> = {
        let mut map: BTreeMap<&str, Vec<&crate::model::AstSymbol>> = BTreeMap::new();
        for sym in &index.symbols {
            map.entry(sym.file.as_str()).or_default().push(sym);
        }
        map
    };
    let (outgoing_by_scope, incoming_by_scope) = {
        let mut out_map: BTreeMap<&str, Vec<&crate::model::GraphEdge>> = BTreeMap::new();
        let mut in_map: BTreeMap<&str, Vec<&crate::model::GraphEdge>> = BTreeMap::new();
        for e in &index.edges {
            out_map.entry(e.from.as_str()).or_default().push(e);
            in_map.entry(e.to.as_str()).or_default().push(e);
        }
        (out_map, in_map)
    };

    let all_alts: Vec<&str> = groups
        .iter()
        .flat_map(|g| g.alts().iter().map(String::as_str))
        .collect();

    let mut full_hits = Vec::new();
    let mut partial_hits = Vec::new();
    for s in index.scopes.values() {
        let out_edges = outgoing_by_scope
            .get(s.id.as_str())
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        let refs_text: String = out_edges
            .iter()
            .map(|e| format!("{} {}", e.to, e.intent))
            .collect::<Vec<_>>()
            .join(" ");

        let siblings = scopes_by_file
            .get(s.span.file.as_str())
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        let my_len = s.span.end_line.saturating_sub(s.span.start_line);

        let inner_symbols: Vec<&crate::model::AstSymbol> = symbols_by_file
            .get(s.span.file.as_str())
            .map(Vec::as_slice)
            .unwrap_or(&[])
            .iter()
            .copied()
            .filter(|sym| {
                s.span.start_line <= sym.start_line
                    && sym.end_line <= s.span.end_line
                    && !(s.symbol_name.as_deref() == Some(sym.name.as_str())
                        && sym.end_line == s.span.end_line)
                    && !siblings.iter().any(|other| {
                        other.id != s.id
                            && other.span.start_line <= sym.start_line
                            && sym.end_line <= other.span.end_line
                            && other.span.end_line.saturating_sub(other.span.start_line) < my_len
                    })
            })
            .collect();
        let inner_sym_names: String = inner_symbols
            .iter()
            .map(|sym| sym.name.as_str())
            .collect::<Vec<_>>()
            .join(" ");

        let meta_hay = format!(
            "{} {} {} {} {} {}",
            s.id,
            s.span.file,
            s.symbol_name.as_deref().unwrap_or(""),
            inner_sym_names,
            s.intent,
            refs_text
        );

        let lines = file_lines_cache
            .entry(s.span.file.clone())
            .or_insert_with(|| {
                fs::read_to_string(root.join(&s.span.file))
                    .map(|src| src.lines().map(str::to_string).collect())
                    .unwrap_or_default()
            });

        let mut own_body_raw = String::new();
        let mut own_body_lines: Vec<(usize, &str)> = Vec::new();
        if !lines.is_empty() && s.span.start_line >= 1 {
            let end_idx = s.span.end_line.min(lines.len());
            for (idx0, raw_line) in lines
                .iter()
                .enumerate()
                .take(end_idx)
                .skip(s.span.start_line - 1)
            {
                let ln = idx0 + 1;
                let claimed_by_inner = siblings.iter().any(|other| {
                    other.id != s.id
                        && other.span.start_line <= ln
                        && ln <= other.span.end_line
                        && other.span.end_line.saturating_sub(other.span.start_line) < my_len
                });
                if !claimed_by_inner {
                    own_body_raw.push_str(raw_line);
                    own_body_raw.push('\n');
                    own_body_lines.push((ln, raw_line.as_str()));
                }
            }
        }

        let combined_hay = format!("{meta_hay}\n{own_body_raw}");
        let group_matches: Vec<bool> = groups.iter().map(|g| g.is_match(&combined_hay)).collect();
        let matched_groups = group_matches.iter().filter(|&&m| m).count();
        if matched_groups == 0 {
            continue;
        }
        let is_full_match = if match_any {
            matched_groups >= 1
        } else {
            matched_groups == groups.len()
        };

        let mut matched_symbols = Vec::new();
        for sym in &inner_symbols {
            if groups.iter().any(|g| g.is_match(&sym.name)) {
                matched_symbols.push(format!(
                    "[{}] {} @ {}:{}-{}",
                    sym.kind, sym.name, sym.file, sym.start_line, sym.end_line
                ));
                if matched_symbols.len() >= 5 {
                    break;
                }
            }
        }

        let meta_low = meta_hay.to_lowercase();
        let combined_low = combined_hay.to_lowercase();
        let meta_group_hits = groups.iter().filter(|g| g.is_match(&meta_hay)).count();
        let meta_alt_hits = all_alts
            .iter()
            .filter(|alt| meta_low.contains(**alt))
            .count();
        let total_alt_hits = all_alts
            .iter()
            .filter(|alt| combined_low.contains(**alt))
            .count();
        let id_l = s.id.to_lowercase();
        let file_l = s.span.file.to_lowercase();
        let sym_l = s.symbol_name.as_deref().map(str::to_lowercase);
        let id_exact_bonus = usize::from(all_alts.iter().any(|alt| {
            id_l == *alt
                || id_l.ends_with(&format!(".{alt}"))
                || sym_l.as_deref() == Some(*alt)
                || file_l == *alt
                || file_l.ends_with(&format!("/{alt}"))
        })) * 20;
        let sym_bonus = usize::from(!matched_symbols.is_empty()) * 15;

        let rank_score =
            id_exact_bonus + sym_bonus + (meta_group_hits + meta_alt_hits) * 5 + total_alt_hits + 1;

        let mut matched_lines = Vec::new();
        for (ln, raw) in &own_body_lines {
            let trimmed = raw.trim();
            if trimmed.is_empty()
                || trimmed.starts_with('#')
                || trimmed.starts_with("//")
                || trimmed.starts_with("<!--")
                || trimmed.starts_with("/*")
            {
                continue;
            }
            if groups.iter().any(|g| g.is_match(raw)) {
                matched_lines.push(format!("L{ln}: {}", truncate_chars(trimmed, 180)));
                if matched_lines.len() >= 3 {
                    break;
                }
            }
        }

        let mut seen_callers = BTreeSet::new();
        let callers: Vec<String> = incoming_by_scope
            .get(s.id.as_str())
            .map(Vec::as_slice)
            .unwrap_or(&[])
            .iter()
            .filter(|e| e.kind == RelationKind::Depends && seen_callers.insert(e.from.as_str()))
            .map(|e| format!("{} ({})", e.from, e.location))
            .collect();

        let mut seen_callees = BTreeSet::new();
        let callees: Vec<String> = out_edges
            .iter()
            .filter(|e| e.kind == RelationKind::Depends && seen_callees.insert(e.to.as_str()))
            .map(|e| {
                if let Some(ts) = index.scopes.get(&e.to) {
                    format!("{} ({}:{})", e.to, ts.span.file, ts.span.start_line)
                } else {
                    e.to.clone()
                }
            })
            .collect();

        let hit = SearchHit {
            id: s.id.clone(),
            kind: s.kind.clone(),
            location: format!("{}:{}-{}", s.span.file, s.span.start_line, s.span.end_line),
            hash: s.computed_hash.clone(),
            intent: s.intent.clone(),
            matched_symbols,
            matched_lines,
            callers,
            callees,
            matched_groups,
            rank_score,
        };
        if is_full_match {
            full_hits.push(hit);
        } else {
            partial_hits.push(hit);
        }
    }

    let used_partial_fallback =
        !match_any && groups.len() >= 2 && full_hits.is_empty() && !partial_hits.is_empty();
    let mut hits = if used_partial_fallback {
        partial_hits
    } else {
        full_hits
    };
    hits.sort_by(|a, b| {
        b.matched_groups
            .cmp(&a.matched_groups)
            .then_with(|| b.rank_score.cmp(&a.rank_score))
            .then_with(|| a.id.cmp(&b.id))
    });

    // Also search untracked AST symbols (symbols not covered by any Scope) so brownfield
    // codebases surface helper functions/classes without requiring a fallback `rg`.
    let mut untracked_hits = Vec::new();
    for sym in &index.symbols {
        let covered_by_scope = scopes_by_file
            .get(sym.file.as_str())
            .map(|v| {
                v.iter()
                    .any(|s| s.span.start_line <= sym.start_line && sym.end_line <= s.span.end_line)
            })
            .unwrap_or(false);
        if covered_by_scope {
            continue;
        }

        let lines = file_lines_cache.entry(sym.file.clone()).or_insert_with(|| {
            fs::read_to_string(root.join(&sym.file))
                .map(|src| src.lines().map(str::to_string).collect())
                .unwrap_or_default()
        });
        if lines.is_empty() || sym.start_line == 0 || sym.start_line > lines.len() {
            continue;
        }

        let is_container = matches!(
            sym.kind.as_str(),
            "class" | "struct" | "impl" | "trait" | "interface" | "enum" | "mod"
        );
        let end_idx = if is_container {
            sym.start_line.min(lines.len())
        } else {
            sym.end_line.min(lines.len())
        };

        let mut sym_raw = format!("{} {} {}\n", sym.name, sym.kind, sym.file);
        let mut sym_lines: Vec<(usize, &str)> = Vec::new();
        for (idx0, raw_line) in lines
            .iter()
            .enumerate()
            .take(end_idx)
            .skip(sym.start_line - 1)
        {
            sym_raw.push_str(raw_line);
            sym_raw.push('\n');
            sym_lines.push((idx0 + 1, raw_line.as_str()));
        }

        let group_matches: Vec<bool> = groups.iter().map(|g| g.is_match(&sym_raw)).collect();
        let matched = if groups.is_empty() {
            false
        } else if match_any {
            group_matches.iter().any(|&m| m)
        } else {
            group_matches.iter().all(|&m| m)
        };
        if !matched {
            continue;
        }

        let mut matched_lines = Vec::new();
        for (ln, raw) in &sym_lines {
            let trimmed = raw.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with("//") {
                continue;
            }
            if groups.iter().any(|g| g.is_match(raw)) {
                matched_lines.push(format!("L{ln}: {}", truncate_chars(trimmed, 180)));
                if matched_lines.len() >= 2 {
                    break;
                }
            }
        }
        let name_bonus = usize::from(groups.iter().any(|g| g.is_match(&sym.name))) * 10;
        untracked_hits.push(UntrackedSearchHit {
            name: sym.name.clone(),
            kind: sym.kind.clone(),
            location: format!("{}:{}-{}", sym.file, sym.start_line, sym.end_line),
            matched_lines,
            rank_score: name_bonus + group_matches.iter().filter(|&&m| m).count(),
        });
    }
    untracked_hits.sort_by(|a, b| {
        b.rank_score
            .cmp(&a.rank_score)
            .then_with(|| a.location.cmp(&b.location))
    });

    match format {
        BasicFormat::Json => outln!("{}", serde_json::to_string_pretty(&hits)?),
        BasicFormat::Text => {
            if hits.is_empty() && untracked_hits.is_empty() {
                outln!(
                    "No Scopes or AST symbols matched query `{}` (root: {}).",
                    terms.join(" "),
                    root.display()
                );
            } else {
                let fallback_note = if used_partial_fallback {
                    format!(" (partial matches across {} terms)", groups.len())
                } else {
                    String::new()
                };
                outln!(
                    "Found {} Scope(s) matching `{}`{fallback_note} (root: {}):",
                    hits.len(),
                    p.bold(&terms.join(" ")),
                    p.dim(&root.display().to_string())
                );
                for (idx, h) in hits.iter().enumerate() {
                    outln!(
                        "\n{} ({}) @ {} | {}",
                        p.cyan(&h.id),
                        h.kind,
                        p.bold(&h.location),
                        p.dim(&h.hash)
                    );
                    if idx < 8 {
                        for l in h.intent.lines() {
                            outln!("  | {l}");
                        }
                    } else if let Some(first) =
                        h.intent.lines().map(str::trim).find(|l| !l.is_empty())
                    {
                        outln!("  | {first}");
                    }
                    for sym_span in &h.matched_symbols {
                        outln!("  {} {sym_span}", p.green("symbol:"));
                    }
                    for ml in &h.matched_lines {
                        outln!("  {} {ml}", p.dim("match:"));
                    }
                    if !h.callees.is_empty() {
                        let shown = h.callees.len().min(8);
                        let tail = if h.callees.len() > shown {
                            format!(" (+{} more)", h.callees.len() - shown)
                        } else {
                            String::new()
                        };
                        outln!("  -> calls: {}{tail}", h.callees[..shown].join(", "));
                    }
                    if !h.callers.is_empty() {
                        let shown = h.callers.len().min(8);
                        let tail = if h.callers.len() > shown {
                            format!(" (+{} more)", h.callers.len() - shown)
                        } else {
                            String::new()
                        };
                        outln!("  <- called by: {}{tail}", h.callers[..shown].join(", "));
                    }
                }
                if !untracked_hits.is_empty() {
                    let shown = untracked_hits.len().min(15);
                    outln!(
                        "\nUntracked AST symbol(s) matching query ({}{}):",
                        shown,
                        if untracked_hits.len() > shown {
                            format!(" of {}", untracked_hits.len())
                        } else {
                            String::new()
                        }
                    );
                    for u in untracked_hits.iter().take(shown) {
                        outln!(
                            "  [{}] {} @ {}",
                            u.kind,
                            p.bold(&u.name),
                            p.bold(&u.location)
                        );
                        for ml in &u.matched_lines {
                            outln!("    {} {ml}", p.dim("match:"));
                        }
                    }
                }
            }
        }
    }
    Ok(())
}

#[derive(Serialize)]
struct TextSearchHit {
    file: String,
    line: usize,
    text: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    context: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    scope_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    scope_kind: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    scope_location: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    scope_intent: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    implements: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    used_by: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    calls: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    untracked_symbol: Option<String>,
}

#[allow(clippy::too_many_arguments)]
fn cmd_search_text(
    root: &Path,
    cfg: &MelaConfig,
    terms: &[String],
    match_any: bool,
    context_lines: usize,
    limit: usize,
    format: BasicFormat,
    p: Painter,
) -> Result<()> {
    let expanded_terms = expand_raw_search_terms(terms);
    let groups: Vec<QueryGroup> = expanded_terms
        .iter()
        .filter_map(|t| QueryGroup::compile(t))
        .collect();
    if groups.is_empty() {
        bail!(
            "search pattern {:?} is empty (pass a keyword, regex, or `a|b` alternation)",
            terms.join(" ")
        );
    }

    let index = ProjectIndex::build(root, &[], cfg)?;

    let scopes_by_file: BTreeMap<&str, Vec<&Scope>> = {
        let mut map: BTreeMap<&str, Vec<&Scope>> = BTreeMap::new();
        for s in index.scopes.values() {
            map.entry(s.span.file.as_str()).or_default().push(s);
        }
        map
    };
    let symbols_by_file: BTreeMap<&str, Vec<&crate::model::AstSymbol>> = {
        let mut map: BTreeMap<&str, Vec<&crate::model::AstSymbol>> = BTreeMap::new();
        for sym in &index.symbols {
            map.entry(sym.file.as_str()).or_default().push(sym);
        }
        map
    };
    let (outgoing_by_scope, incoming_by_scope) = {
        let mut out_map: BTreeMap<&str, Vec<&crate::model::GraphEdge>> = BTreeMap::new();
        let mut in_map: BTreeMap<&str, Vec<&crate::model::GraphEdge>> = BTreeMap::new();
        for e in &index.edges {
            out_map.entry(e.from.as_str()).or_default().push(e);
            in_map.entry(e.to.as_str()).or_default().push(e);
        }
        (out_map, in_map)
    };

    let mut hits = Vec::new();
    let mut total_matches = 0usize;

    for rel_file in &index.scanned_file_paths {
        let Ok(src) = fs::read_to_string(root.join(rel_file)) else {
            continue;
        };
        // Fast whole-file pre-filter: skip splitting lines and per-line regex checks on non-matching files.
        let file_could_match = if match_any {
            groups.iter().any(|g| g.is_match(&src))
        } else {
            groups.iter().all(|g| g.is_match(&src))
        };
        if !file_could_match {
            continue;
        }
        let lines: Vec<&str> = src.lines().collect();
        let file_scopes = scopes_by_file
            .get(rel_file.as_str())
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        let file_syms = symbols_by_file
            .get(rel_file.as_str())
            .map(Vec::as_slice)
            .unwrap_or(&[]);

        for (idx0, &raw_line) in lines.iter().enumerate() {
            let matched = if match_any {
                groups.iter().any(|g| g.is_match(raw_line))
            } else {
                groups.iter().all(|g| g.is_match(raw_line))
            };
            if !matched {
                continue;
            }
            total_matches += 1;
            if limit > 0 && hits.len() >= limit {
                continue;
            }

            let ln = idx0 + 1;
            // Enclosing innermost Scope covering this line
            let enclosing = file_scopes
                .iter()
                .copied()
                .filter(|s| s.span.start_line <= ln && ln <= s.span.end_line)
                .min_by_key(|s| s.span.end_line.saturating_sub(s.span.start_line));

            let context = if context_lines > 0 {
                let lo = ln.saturating_sub(context_lines).max(1);
                let hi = (ln + context_lines).min(lines.len());
                (lo..=hi)
                    .map(|c| {
                        let marker = if c == ln { ">" } else { " " };
                        format!("{marker} {c:>4} | {}", lines[c - 1])
                    })
                    .collect()
            } else {
                Vec::new()
            };

            if let Some(scope) = enclosing {
                let mut seen_callers = BTreeSet::new();
                let used_by: Vec<String> = incoming_by_scope
                    .get(scope.id.as_str())
                    .map(Vec::as_slice)
                    .unwrap_or(&[])
                    .iter()
                    .filter(|e| {
                        matches!(e.kind, RelationKind::Depends | RelationKind::Implements)
                            && seen_callers.insert(e.from.as_str())
                    })
                    .map(|e| format!("{} ({})", e.from, e.location))
                    .collect();
                let mut seen_callees = BTreeSet::new();
                let calls: Vec<String> = outgoing_by_scope
                    .get(scope.id.as_str())
                    .map(Vec::as_slice)
                    .unwrap_or(&[])
                    .iter()
                    .filter(|e| {
                        e.kind == RelationKind::Depends && seen_callees.insert(e.to.as_str())
                    })
                    .map(|e| e.to.clone())
                    .collect();
                let implements: Vec<String> =
                    scope.implements.iter().map(|i| i.target.clone()).collect();
                hits.push(TextSearchHit {
                    file: rel_file.clone(),
                    line: ln,
                    text: truncate_chars(raw_line.trim(), 200),
                    context,
                    scope_id: Some(scope.id.clone()),
                    scope_kind: Some(scope.kind.clone()),
                    scope_location: Some(format!(
                        "{}:{}-{}",
                        scope.span.file, scope.span.start_line, scope.span.end_line
                    )),
                    scope_intent: Some(
                        scope.intent.lines().next().unwrap_or("").trim().to_string(),
                    ),
                    implements,
                    used_by,
                    calls,
                    untracked_symbol: None,
                });
            } else {
                let enclosing_sym = file_syms
                    .iter()
                    .copied()
                    .filter(|sym| sym.start_line <= ln && ln <= sym.end_line)
                    .min_by_key(|sym| sym.end_line.saturating_sub(sym.start_line))
                    .map(|sym| {
                        format!(
                            "[{}] {} (L{}-L{})",
                            sym.kind, sym.name, sym.start_line, sym.end_line
                        )
                    });
                hits.push(TextSearchHit {
                    file: rel_file.clone(),
                    line: ln,
                    text: truncate_chars(raw_line.trim(), 200),
                    context,
                    scope_id: None,
                    scope_kind: None,
                    scope_location: None,
                    scope_intent: None,
                    implements: Vec::new(),
                    used_by: Vec::new(),
                    calls: Vec::new(),
                    untracked_symbol: enclosing_sym,
                });
            }
        }
    }

    match format {
        BasicFormat::Json => {
            #[derive(Serialize)]
            struct JsonTextOut {
                root: String,
                query: String,
                total_matches: usize,
                shown: usize,
                hits: Vec<TextSearchHit>,
            }
            outln!(
                "{}",
                serde_json::to_string_pretty(&JsonTextOut {
                    root: root.display().to_string(),
                    query: terms.join(" "),
                    total_matches,
                    shown: hits.len(),
                    hits,
                })?
            );
        }
        BasicFormat::Text => {
            outln!(
                "Full-text search for {:?}: {} match(es){}",
                terms.join(" "),
                total_matches,
                if total_matches > hits.len() {
                    format!(" (showing first {}; pass `--limit 0` for all)", hits.len())
                } else {
                    String::new()
                }
            );
            outln!("Root: {}", p.dim(&root.display().to_string()));
            for h in &hits {
                outln!("\n{}:{}  {}", p.bold(&h.file), h.line, h.text);
                if !h.context.is_empty() {
                    for cl in &h.context {
                        outln!("    {cl}");
                    }
                }
                if let Some(sid) = &h.scope_id {
                    let kind = h.scope_kind.as_deref().unwrap_or("scope");
                    let loc = h.scope_location.as_deref().unwrap_or("");
                    outln!("  scope: {} ({}) @ {}", p.cyan(sid), kind, p.dim(loc));
                    if let Some(intent) = h.scope_intent.as_deref()
                        && !intent.is_empty()
                    {
                        outln!("  intent: {intent}");
                    }
                    if !h.implements.is_empty() {
                        outln!("  implements: {}", h.implements.join(", "));
                    }
                    if !h.used_by.is_empty() {
                        outln!("  used by: {}", h.used_by.join(", "));
                    }
                    if !h.calls.is_empty() {
                        outln!("  calls: {}", h.calls.join(", "));
                    }
                } else {
                    let sym_note = h
                        .untracked_symbol
                        .as_deref()
                        .map(|s| format!(" — {s}"))
                        .unwrap_or_default();
                    outln!(
                        "  {}",
                        p.yellow(&format!(
                            "[untracked{sym_note}] — candidate for `@scope` onboarding"
                        ))
                    );
                }
            }
        }
    }

    Ok(())
}

struct HashArgs<'a> {
    filter_scopes: &'a [String],
    write: bool,
    show_all: bool,
    format: BasicFormat,
    painter: Painter,
    bin_name: &'a str,
}

fn cmd_hash(root: &Path, cfg: &MelaConfig, args: HashArgs<'_>) -> Result<()> {
    let HashArgs {
        filter_scopes,
        write,
        show_all,
        format,
        painter: p,
        bin_name,
    } = args;
    let mut index = ProjectIndex::build_for_query(root, &[], cfg, false)?;

    let prev_declared: BTreeMap<String, Option<String>> = index
        .scopes
        .iter()
        .map(|(id, s)| (id.clone(), s.declared_hash.as_ref().map(|d| d.raw.clone())))
        .collect();

    if !filter_scopes.is_empty() {
        for id in filter_scopes {
            if !index.scopes.contains_key(id) {
                return Err(scope_not_found(&index, id));
            }
        }
    }

    // Group scopes to write by file
    let mut updated_ids = BTreeSet::new();
    if write {
        let mut by_file: BTreeMap<&str, Vec<&Scope>> = BTreeMap::new();
        for s in index.scopes.values() {
            if (filter_scopes.is_empty() || filter_scopes.contains(&s.id)) && !s.hash_matches() {
                by_file.entry(s.span.file.as_str()).or_default().push(s);
            }
        }
        for (rel_file, scopes_in_file) in by_file {
            let abs_file = root.join(rel_file);
            let source = fs::read_to_string(&abs_file)
                .with_context(|| format!("failed to read {}", abs_file.display()))?;
            let (new_source, count) = rewrite_scope_hashes_in_source_with_prefix(
                &source,
                &scopes_in_file,
                &cfg.annotation.tag_prefix,
            );
            if count > 0 {
                fs::write(&abs_file, new_source)
                    .with_context(|| format!("failed to write {}", abs_file.display()))?;
                for s in scopes_in_file {
                    updated_ids.insert(s.id.clone());
                }
            }
        }
        // Rebuild index when files changed so post-insertion line numbers & `.mela/cache.json` stay exact
        if !updated_ids.is_empty() {
            index = ProjectIndex::build_for_query(root, &[], cfg, false)?;
        }
        let _ = index.save_cache_if_initialized();
    }

    let check = validate_project(&index, cfg, false);
    let mut local_issues_by_scope: BTreeMap<String, Vec<ScopeLocalIssue>> = BTreeMap::new();
    for d in &check.diagnostics {
        if matches!(
            d.code,
            DiagnosticCode::EmptyScopeIntent
                | DiagnosticCode::MissingIntentSection
                | DiagnosticCode::ScopeIntentTooLong
                | DiagnosticCode::UnreferencedCall
                | DiagnosticCode::EmptyRefIntent
                | DiagnosticCode::RefTargetNotFound
                | DiagnosticCode::ImplementsTargetNotFound
                | DiagnosticCode::ParentTargetNotFound
        ) && let Some(sid) = &d.scope_id
        {
            let location = match (&d.file, d.line) {
                (Some(f), Some(l)) => format!("{f}:{l}"),
                (Some(f), None) => f.clone(),
                _ => sid.clone(),
            };
            local_issues_by_scope
                .entry(sid.clone())
                .or_default()
                .push(ScopeLocalIssue {
                    code: d.code,
                    location,
                    message: d.message.clone(),
                    hint: d.hint.clone(),
                });
        }
    }

    let selected: Vec<&Scope> = if filter_scopes.is_empty() {
        index.scopes.values().collect()
    } else {
        filter_scopes
            .iter()
            .filter_map(|id| index.scopes.get(id))
            .collect()
    };

    let mut file_lines_cache: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut entries = Vec::new();
    let mut total_stale_callers = 0usize;
    let mut total_local_issues = 0usize;
    for s in &selected {
        let updated = updated_ids.contains(&s.id);
        let original_decl = prev_declared.get(&s.id).cloned().flatten();
        let status = if updated {
            "updated"
        } else if s.hash_matches() {
            "up-to-date"
        } else if original_decl.is_none() {
            "missing"
        } else {
            "modified"
        };

        let stale_callers: Vec<StaleCallerInfo> = index
            .edges
            .iter()
            .filter(|e| {
                matches!(e.kind, RelationKind::Depends | RelationKind::Implements)
                    && e.to == s.id
                    && e.stale
            })
            .map(|e| {
                let source_line = e.location.rsplit_once(':').and_then(|(f, l_str)| {
                    let ln = l_str.parse::<usize>().ok()?;
                    if ln == 0 {
                        return None;
                    }
                    let lines = file_lines_cache.entry(f.to_string()).or_insert_with(|| {
                        fs::read_to_string(root.join(f))
                            .map(|src| src.lines().map(str::to_string).collect())
                            .unwrap_or_default()
                    });
                    lines.get(ln - 1).cloned()
                });
                StaleCallerInfo {
                    caller: e.from.clone(),
                    location: e.location.clone(),
                    declared_version: e.declared_version.clone(),
                    source_line,
                }
            })
            .collect();
        total_stale_callers += stale_callers.len();
        let local_issues = local_issues_by_scope.remove(&s.id).unwrap_or_default();
        if !compact_hide_local_issues(show_all, filter_scopes, status, &stale_callers, write) {
            total_local_issues += local_issues.len();
        }

        entries.push(HashEntryReport {
            id: s.id.clone(),
            file: s.span.file.clone(),
            line: s.span.start_line,
            declared_hash: original_decl,
            computed_hash: s.computed_hash.clone(),
            status: status.to_string(),
            updated,
            local_issues,
            stale_callers,
        });
    }

    let report = HashCommandReport {
        root: root.display().to_string(),
        updated_count: updated_ids.len(),
        entries,
    };

    match format {
        BasicFormat::Json => {
            outln!("{}", serde_json::to_string_pretty(&report)?);
        }
        BasicFormat::Text => {
            let compact = !show_all && filter_scopes.is_empty();
            let visible_entries: Vec<&HashEntryReport> = report
                .entries
                .iter()
                .filter(|e| {
                    !compact
                        || e.status != "up-to-date"
                        || !e.stale_callers.is_empty()
                        || (write && !e.local_issues.is_empty())
                })
                .collect();
            let hidden_synced = report.entries.len().saturating_sub(visible_entries.len());
            if !visible_entries.is_empty() {
                outln!("{} {}", p.dim("Root:"), report.root);
            }
            let id_width = visible_entries
                .iter()
                .map(|e| e.id.chars().count())
                .max()
                .unwrap_or(0)
                .clamp(16, 48);
            for e in visible_entries {
                let decl = e.declared_hash.as_deref().unwrap_or("<none>");
                let padded_tag = pad_right(&format!("[{}]", e.status), 12);
                let styled_tag = match e.status.as_str() {
                    "up-to-date" => p.green(&padded_tag),
                    "updated" => p.cyan(&padded_tag),
                    _ => p.yellow(&padded_tag),
                };
                let padded_id = pad_right(&e.id, id_width);
                outln!(
                    "{} {} computed={} (declared={}) @ {}:{}",
                    styled_tag,
                    p.bold(&padded_id),
                    e.computed_hash,
                    p.dim(decl),
                    e.file,
                    e.line
                );
                for li in &e.local_issues {
                    let hint_suffix = li
                        .hint
                        .as_deref()
                        .map(|h| format!(" ({h})"))
                        .unwrap_or_default();
                    outln!(
                        "             {} [{:?}] @ {}: {}{}",
                        p.yellow("!"),
                        li.code,
                        li.location,
                        li.message,
                        p.dim(&hint_suffix)
                    );
                }
                let provisional_note = if e.local_issues.is_empty() {
                    ""
                } else {
                    " [provisional: fix local issue(s) above first]"
                };
                for sc in &e.stale_callers {
                    outln!(
                        "             {} stale reference in `{}` @ {} (has {}, target is now {}{})",
                        p.yellow("!"),
                        sc.caller,
                        sc.location,
                        sc.declared_version.as_deref().unwrap_or("<missing>"),
                        e.computed_hash,
                        p.yellow(provisional_note)
                    );
                    if let Some(raw_line) = &sc.source_line {
                        let ln_label = sc
                            .location
                            .rsplit_once(':')
                            .map(|(_, l)| format!("line {l}:"))
                            .unwrap_or_else(|| "line:".to_string());
                        outln!("               {} {}", p.dim(&ln_label), raw_line);
                    }
                }
            }
            if hidden_synced > 0 {
                outln!(
                    "{} scope(s) already up-to-date (pass `--all` to list every scope).",
                    hidden_synced
                );
            }
            if write {
                outln!(
                    "Updated {} Scope hash(es). (Reference hashes are never auto-modified.)",
                    report.updated_count
                );
            }
            if total_local_issues > 0 {
                outln!(
                    "{} {} scope-local issue(s) reported above; adding Intent or `@ref` changes that Scope's hash — fix those first and re-run `{bin_name} hash --write` before finalizing caller `@ref` hashes.",
                    p.yellow("Hint:"),
                    total_local_issues
                );
            }
            if total_stale_callers > 0 {
                outln!(
                    "{} {} downstream reference(s) now point to older Scope hashes; review compatibility and update their `@ref` hashes manually.",
                    p.yellow("Note:"),
                    total_stale_callers
                );
            }
        }
    }

    Ok(())
}

fn compact_hide_local_issues(
    show_all: bool,
    filter_scopes: &[String],
    status: &str,
    stale_callers: &[StaleCallerInfo],
    write: bool,
) -> bool {
    let compact = !show_all && filter_scopes.is_empty();
    compact && status == "up-to-date" && stale_callers.is_empty() && !write
}
