use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand, ValueEnum};
use serde::Serialize;

use crate::config::{AdapterMode, CONFIG_FILE, MELA_DIR, MelaConfig, PROMPT_FILE};
use crate::graph::{NavDirection, build_context_view, build_graph_data, build_inspect_view};
use crate::hash::rewrite_scope_hashes_in_source;
use crate::index::ProjectIndex;
use crate::model::{RelationKind, Scope};
use crate::prompt::{load_or_render_prompt, render_prompt};
use crate::render::{
    html::format_html,
    mermaid::{format_dot, format_mermaid},
    text::{format_check_report, format_context, format_graph_text, format_inspect},
};
use crate::validator::validate_project;

#[derive(Debug, Parser)]
#[command(
    version,
    about = "AI-native, language-agnostic code intent and dependency tracking CLI"
)]
pub struct Cli {
    /// Project root directory (defaults to nearest ancestor with `.mela/`, or CWD)
    #[arg(long, global = true)]
    pub root: Option<PathBuf>,

    /// Run in language-agnostic `zero` mode (universal comment scanner only)
    #[arg(long, global = true)]
    pub zero: bool,

    #[command(subcommand)]
    pub command: Commands,
}

#[derive(Debug, Subcommand)]
pub enum Commands {
    /// Initialize `.mela/` configuration and AI prompt template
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

        /// Overwrite existing `.mela/config.toml` and `.mela/prompt.md`
        #[arg(long)]
        force: bool,
    },

    /// Validate code annotations, Scope hashes, Reference hashes, calls, and external dependencies
    Check {
        /// Optional subset of files or directories to scan
        paths: Vec<PathBuf>,

        /// Output format
        #[arg(long, value_enum, default_value_t = BasicFormat::Text)]
        format: BasicFormat,

        /// Treat warnings as errors and surface ambiguous/unresolved calls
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

        /// Output format
        #[arg(long, value_enum, default_value_t = BasicFormat::Text)]
        format: BasicFormat,
    },

    /// Inspect detailed metadata, Intent, hierarchy, and references of a Scope
    Inspect {
        /// Scope identity to inspect
        scope: String,

        /// Output format
        #[arg(long, value_enum, default_value_t = BasicFormat::Text)]
        format: BasicFormat,
    },

    /// Query structured hierarchical context or reverse impact for AI agents
    Context {
        /// Optional starting Scope ID (defaults to top-level project specs/modules)
        scope: Option<String>,

        /// Traversal depth
        #[arg(short, long)]
        depth: Option<usize>,

        /// Traverse upward (callers, parent scopes, and higher-level specs)
        #[arg(short, long)]
        reverse: bool,

        /// Approximate token budget cap
        #[arg(long)]
        tokens: Option<usize>,

        /// Output format
        #[arg(long, value_enum, default_value_t = ContextFormat::Text)]
        format: ContextFormat,
    },

    /// Generate architecture & dependency graphs (text, json, mermaid, dot, or interactive html)
    Graph {
        /// Focus on a specific Scope subgraph
        #[arg(long)]
        focus: Option<String>,

        /// Traversal depth
        #[arg(short, long)]
        depth: Option<usize>,

        /// Navigation direction
        #[arg(long, value_enum, default_value_t = GraphDirectionArg::Down)]
        direction: GraphDirectionArg,

        /// Output format (auto-detects `html` if `--output` ends in `.html`)
        #[arg(long, value_enum)]
        format: Option<GraphFormat>,

        /// Write output to a file instead of stdout
        #[arg(short, long)]
        output: Option<PathBuf>,
    },

    /// Print the active AI collaboration prompt for this project
    Prompt,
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
    Html,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum GraphDirectionArg {
    Down,
    Up,
    Both,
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
    let cwd = env::current_dir().context("failed to determine current directory")?;

    match cli.command {
        Commands::Init {
            name,
            lang,
            zero_mode,
            force,
        } => {
            let root = cli.root.unwrap_or(cwd);
            cmd_init(&root, name, &lang, force_zero || zero_mode, force, bin_name)?;
            Ok(ExitCode::SUCCESS)
        }
        Commands::Check {
            paths,
            format,
            strict,
        } => {
            let root = resolve_root(cli.root, &cwd);
            let cfg = MelaConfig::load_from_root(&root, force_zero)?;
            let index = ProjectIndex::build(&root, &paths, &cfg)?;
            let report = validate_project(&index, &cfg, strict);

            match format {
                BasicFormat::Text => print!("{}", format_check_report(&report)),
                BasicFormat::Json => println!("{}", serde_json::to_string_pretty(&report)?),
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
            format,
        } => {
            let root = resolve_root(cli.root, &cwd);
            let cfg = MelaConfig::load_from_root(&root, force_zero)?;
            cmd_hash(&root, &cfg, &scopes, write, format)?;
            Ok(ExitCode::SUCCESS)
        }
        Commands::Inspect { scope, format } => {
            let root = resolve_root(cli.root, &cwd);
            let cfg = MelaConfig::load_from_root(&root, force_zero)?;
            let index = ProjectIndex::build(&root, &[], &cfg)?;
            let Some(view) = build_inspect_view(&index, &scope) else {
                bail!("scope `{scope}` not found in project");
            };
            match format {
                BasicFormat::Text => print!("{}", format_inspect(&view)),
                BasicFormat::Json => println!("{}", serde_json::to_string_pretty(&view)?),
            }
            Ok(ExitCode::SUCCESS)
        }
        Commands::Context {
            scope,
            depth,
            reverse,
            tokens,
            format,
        } => {
            let root = resolve_root(cli.root, &cwd);
            let cfg = MelaConfig::load_from_root(&root, force_zero)?;
            let index = ProjectIndex::build(&root, &[], &cfg)?;
            let effective_depth = depth.unwrap_or_else(|| {
                if scope.is_none() {
                    2
                } else {
                    cfg.graph.default_depth
                }
            });
            let view = build_context_view(
                &index,
                &cfg,
                scope.as_deref(),
                effective_depth,
                reverse,
                tokens,
            );
            match format {
                ContextFormat::Text => print!("{}", format_context(&view, false)),
                ContextFormat::Markdown => print!("{}", format_context(&view, true)),
                ContextFormat::Json => println!("{}", serde_json::to_string_pretty(&view)?),
            }
            Ok(ExitCode::SUCCESS)
        }
        Commands::Graph {
            focus,
            depth,
            direction,
            format,
            output,
        } => {
            let root = resolve_root(cli.root, &cwd);
            let cfg = MelaConfig::load_from_root(&root, force_zero)?;
            let index = ProjectIndex::build(&root, &[], &cfg)?;
            let effective_depth = depth.unwrap_or(cfg.graph.default_depth);
            let effective_dir: NavDirection =
                if focus.is_some() && direction == GraphDirectionArg::Down {
                    NavDirection::Both
                } else {
                    direction.into()
                };

            let graph = build_graph_data(
                &index,
                &cfg,
                focus.as_deref(),
                effective_depth,
                effective_dir,
            );

            let resolved_fmt = format.unwrap_or_else(|| {
                if let Some(out_path) = &output {
                    match out_path.extension().and_then(|s| s.to_str()) {
                        Some("html" | "htm") => GraphFormat::Html,
                        Some("json") => GraphFormat::Json,
                        Some("mmd" | "mermaid") => GraphFormat::Mermaid,
                        Some("dot" | "gv") => GraphFormat::Dot,
                        _ => GraphFormat::Text,
                    }
                } else {
                    GraphFormat::Text
                }
            });

            let rendered = match resolved_fmt {
                GraphFormat::Text => format_graph_text(&graph),
                GraphFormat::Json => serde_json::to_string_pretty(&graph)? + "\n",
                GraphFormat::Mermaid => format_mermaid(&graph),
                GraphFormat::Dot => format_dot(&graph),
                GraphFormat::Html => format_html(&graph)?,
            };

            if let Some(out_path) = output {
                if let Some(parent) = out_path.parent()
                    && !parent.as_os_str().is_empty()
                {
                    fs::create_dir_all(parent)?;
                }
                fs::write(&out_path, rendered)?;
                println!("Wrote graph ({resolved_fmt:?}) to {}", out_path.display());
            } else {
                print!("{rendered}");
            }
            Ok(ExitCode::SUCCESS)
        }
        Commands::Prompt => {
            let root = resolve_root(cli.root, &cwd);
            let cfg = MelaConfig::load_from_root(&root, force_zero)?;
            let prompt = load_or_render_prompt(&root, &cfg, bin_name)?;
            print!("{prompt}");
            Ok(ExitCode::SUCCESS)
        }
    }
}

fn resolve_root(explicit_root: Option<PathBuf>, cwd: &Path) -> PathBuf {
    explicit_root.unwrap_or_else(|| MelaConfig::find_project_root(cwd))
}

fn cmd_init(
    root: &Path,
    name: Option<String>,
    lang: &str,
    zero_mode: bool,
    force: bool,
    bin_name: &str,
) -> Result<()> {
    let mela_dir = root.join(MELA_DIR);
    let cfg_path = mela_dir.join(CONFIG_FILE);
    let prompt_path = mela_dir.join(PROMPT_FILE);
    let gitignore_path = mela_dir.join(".gitignore");

    if cfg_path.exists() && !force {
        bail!(
            "{} already exists (pass `--force` to overwrite)",
            cfg_path.display()
        );
    }

    fs::create_dir_all(&mela_dir)?;

    let mut cfg = MelaConfig::default();
    cfg.project.name = name.unwrap_or_else(|| {
        root.file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("project")
            .to_string()
    });
    cfg.intent.language = lang.to_string();
    if zero_mode {
        cfg.language.mode = AdapterMode::Zero;
    }

    fs::write(&cfg_path, cfg.to_commented_toml()?)?;
    fs::write(&prompt_path, render_prompt(&cfg, bin_name))?;
    if !gitignore_path.exists() {
        fs::write(&gitignore_path, "cache.json\n")?;
    }

    println!(
        "Initialized Meta-lang in {} (mode: {:?}, language: {})",
        mela_dir.display(),
        cfg.language.mode,
        cfg.intent.language
    );
    println!("  Config: {}", cfg_path.display());
    println!("  Prompt: {}", prompt_path.display());
    Ok(())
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
    stale_callers: Vec<StaleCallerInfo>,
}

#[derive(Serialize)]
struct StaleCallerInfo {
    caller: String,
    location: String,
    declared_version: Option<String>,
}

#[derive(Serialize)]
struct HashCommandReport {
    updated_count: usize,
    entries: Vec<HashEntryReport>,
}

fn cmd_hash(
    root: &Path,
    cfg: &MelaConfig,
    filter_scopes: &[String],
    write: bool,
    format: BasicFormat,
) -> Result<()> {
    let index = ProjectIndex::build(root, &[], cfg)?;

    let selected: Vec<&Scope> = if filter_scopes.is_empty() {
        index.scopes.values().collect()
    } else {
        let mut list = Vec::new();
        for id in filter_scopes {
            match index.scopes.get(id) {
                Some(s) => list.push(s),
                None => bail!("scope `{id}` not found in project"),
            }
        }
        list
    };

    // Group scopes to write by file
    let mut updated_ids = std::collections::BTreeSet::new();
    if write {
        let mut by_file: BTreeMap<&str, Vec<&Scope>> = BTreeMap::new();
        for s in &selected {
            if !s.hash_matches() {
                by_file.entry(s.span.file.as_str()).or_default().push(*s);
            }
        }
        for (rel_file, scopes_in_file) in by_file {
            let abs_file = root.join(rel_file);
            let source = fs::read_to_string(&abs_file)
                .with_context(|| format!("failed to read {}", abs_file.display()))?;
            let (new_source, count) = rewrite_scope_hashes_in_source(&source, &scopes_in_file);
            if count > 0 {
                fs::write(&abs_file, new_source)
                    .with_context(|| format!("failed to write {}", abs_file.display()))?;
                for s in scopes_in_file {
                    updated_ids.insert(s.id.clone());
                }
            }
        }
    }

    let mut entries = Vec::new();
    for s in &selected {
        let was_matching = s.hash_matches();
        let updated = updated_ids.contains(&s.id);
        let status = if updated {
            "updated"
        } else if was_matching {
            "up-to-date"
        } else if s.declared_hash.is_none() {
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
            .map(|e| StaleCallerInfo {
                caller: e.from.clone(),
                location: e.location.clone(),
                declared_version: e.declared_version.clone(),
            })
            .collect();

        entries.push(HashEntryReport {
            id: s.id.clone(),
            file: s.span.file.clone(),
            line: s.span.start_line,
            declared_hash: s.declared_hash.as_ref().map(|d| d.raw.clone()),
            computed_hash: s.computed_hash.clone(),
            status: status.to_string(),
            updated,
            stale_callers,
        });
    }

    let report = HashCommandReport {
        updated_count: updated_ids.len(),
        entries,
    };

    match format {
        BasicFormat::Json => {
            println!("{}", serde_json::to_string_pretty(&report)?);
        }
        BasicFormat::Text => {
            for e in &report.entries {
                let decl = e.declared_hash.as_deref().unwrap_or("<none>");
                println!(
                    "{:<11} {:<28} computed={} (declared={}) @ {}:{}",
                    format!("[{}]", e.status),
                    e.id,
                    e.computed_hash,
                    decl,
                    e.file,
                    e.line
                );
                for sc in &e.stale_callers {
                    println!(
                        "            ! stale reference in `{}` @ {} (has {})",
                        sc.caller,
                        sc.location,
                        sc.declared_version.as_deref().unwrap_or("<missing>")
                    );
                }
            }
            if write {
                println!(
                    "Updated {} Scope hash(es). (Reference hashes are never auto-modified.)",
                    report.updated_count
                );
            }
        }
    }

    Ok(())
}
