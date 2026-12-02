// @scope.file core.config
// @hash sha256:a4a15e135f20636d
// @implements spec.brownfield sha256:4e5b07c8e9446a1f
// `.mela/config.toml` schema, decoupled `[versions]` metadata, and ancestor root discovery.

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::{ANNOTATION_SPEC_VERSION, CLI_VERSION, DATA_SPEC_VERSION};

pub const MELA_DIR: &str = ".mela";
pub const CONFIG_FILE: &str = "config.toml";
pub const PROMPT_FILE: &str = "prompt.md";
pub const CACHE_FILE: &str = "cache.json";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
#[derive(Default)]
pub struct MelaConfig {
    pub versions: VersionsConfig,
    pub project: ProjectConfig,
    pub language: LanguageConfig,
    pub scope: ScopeConfig,
    pub annotation: AnnotationConfig,
    pub hash: HashConfig,
    pub validation: ValidationConfig,
    pub intent: IntentConfig,
    pub graph: GraphConfig,
    pub prompt: PromptConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct VersionsConfig {
    pub annotation_spec: String,
    pub data_spec: String,
    pub cli: String,
}

impl Default for VersionsConfig {
    fn default() -> Self {
        Self {
            annotation_spec: ANNOTATION_SPEC_VERSION.to_string(),
            data_spec: DATA_SPEC_VERSION.to_string(),
            cli: CLI_VERSION.to_string(),
        }
    }
}

pub fn is_supported_0_1_spec(ver: &str) -> bool {
    let trimmed = ver.trim().trim_start_matches('v');
    trimmed == "0.1" || trimmed.starts_with("0.1.")
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ProjectConfig {
    pub name: String,
    pub include: Vec<String>,
    pub exclude: Vec<String>,
}

impl Default for ProjectConfig {
    fn default() -> Self {
        Self {
            name: "project".to_string(),
            include: Vec::new(),
            exclude: vec![
                ".git/**".to_string(),
                ".mela/**".to_string(),
                "target/**".to_string(),
                "node_modules/**".to_string(),
                "dist/**".to_string(),
                "build/**".to_string(),
                ".venv/**".to_string(),
                "__pycache__/**".to_string(),
            ],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AdapterMode {
    Auto,
    Zero,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct LanguageConfig {
    pub mode: AdapterMode,
    pub adapters: Vec<String>,
}

impl Default for LanguageConfig {
    fn default() -> Self {
        Self {
            mode: AdapterMode::Auto,
            adapters: vec![
                "rust".to_string(),
                "python".to_string(),
                "go".to_string(),
                "typescript".to_string(),
                "javascript".to_string(),
                "markdown".to_string(),
            ],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RequireFnScope {
    None,
    Public,
    All,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum NestedBoundaryRule {
    Exclusive,
    Inclusive,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ScopeConfig {
    pub require_fn_scope: RequireFnScope,
    pub hierarchy_by_id: bool,
    pub nested_boundary: NestedBoundaryRule,
}

impl Default for ScopeConfig {
    fn default() -> Self {
        Self {
            require_fn_scope: RequireFnScope::None,
            hierarchy_by_id: true,
            nested_boundary: NestedBoundaryRule::Exclusive,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AnnotationConfig {
    pub tag_prefix: String,
    pub allow_header_scope: bool,
    pub allow_default_ref: bool,
}

impl Default for AnnotationConfig {
    fn default() -> Self {
        Self {
            tag_prefix: "@".to_string(),
            allow_header_scope: true,
            allow_default_ref: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct HashConfig {
    pub algorithm: String,
    pub hex_length: usize,
}

impl Default for HashConfig {
    fn default() -> Self {
        Self {
            algorithm: "sha256".to_string(),
            hex_length: 16,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RuleSeverity {
    Error,
    Warning,
    Off,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ValidationConfig {
    pub check_calls: bool,
    pub report_unresolved_calls: bool,
    pub check_external_deps: bool,
    pub require_implements_hash: bool,
    pub unreferenced_call_severity: RuleSeverity,
    pub external_dep_severity: RuleSeverity,
    pub ignore_calls: Vec<String>,
}

impl Default for ValidationConfig {
    fn default() -> Self {
        Self {
            check_calls: true,
            report_unresolved_calls: false,
            check_external_deps: true,
            require_implements_hash: false,
            unreferenced_call_severity: RuleSeverity::Warning,
            external_dep_severity: RuleSeverity::Warning,
            ignore_calls: vec![
                // Rust / generic stdlib
                "new".to_string(),
                "default".to_string(),
                "clone".to_string(),
                "from".to_string(),
                "into".to_string(),
                "unwrap".to_string(),
                "unwrap_or".to_string(),
                "unwrap_or_else".to_string(),
                "expect".to_string(),
                "ok".to_string(),
                "ok_or".to_string(),
                "err".to_string(),
                "some".to_string(),
                "len".to_string(),
                "is_empty".to_string(),
                "to_string".to_string(),
                "to_owned".to_string(),
                "as_str".to_string(),
                "as_ref".to_string(),
                "as_mut".to_string(),
                "iter".to_string(),
                "into_iter".to_string(),
                "collect".to_string(),
                "and_then".to_string(),
                "insert".to_string(),
                "remove".to_string(),
                "contains".to_string(),
                "starts_with".to_string(),
                "ends_with".to_string(),
                "elapsed".to_string(),
                "print".to_string(),
                "println".to_string(),
                "eprintln".to_string(),
                "format".to_string(),
                "vec".to_string(),
                // Python / Go built-ins
                "super".to_string(),
                "__init__".to_string(),
                "str".to_string(),
                "int".to_string(),
                "float".to_string(),
                "bool".to_string(),
                "list".to_string(),
                "dict".to_string(),
                "set".to_string(),
                "tuple".to_string(),
                "min".to_string(),
                "max".to_string(),
                "sum".to_string(),
                "sorted".to_string(),
                "enumerate".to_string(),
                "zip".to_string(),
                "range".to_string(),
                "isinstance".to_string(),
                "make".to_string(),
                "append".to_string(),
                "panic".to_string(),
                // JS / TS / DOM collection & runtime built-ins
                "get".to_string(),
                "has".to_string(),
                "delete".to_string(),
                "clear".to_string(),
                "keys".to_string(),
                "values".to_string(),
                "entries".to_string(),
                "push".to_string(),
                "pop".to_string(),
                "shift".to_string(),
                "unshift".to_string(),
                "slice".to_string(),
                "splice".to_string(),
                "map".to_string(),
                "filter".to_string(),
                "reduce".to_string(),
                "forEach".to_string(),
                "find".to_string(),
                "every".to_string(),
                "includes".to_string(),
                "indexOf".to_string(),
                "join".to_string(),
                "split".to_string(),
                "trim".to_string(),
                "replace".to_string(),
                "match".to_string(),
                "exec".to_string(),
                "toString".to_string(),
                "valueOf".to_string(),
                "then".to_string(),
                "catch".to_string(),
                "finally".to_string(),
                "addEventListener".to_string(),
                "removeEventListener".to_string(),
                "preventDefault".to_string(),
                "stopPropagation".to_string(),
                "observe".to_string(),
                "unobserve".to_string(),
                "focus".to_string(),
                "blur".to_string(),
            ],
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct IntentConfig {
    pub language: String,
    pub require_non_empty: bool,
    pub required_sections: Vec<String>,
    pub max_lines: usize,
}

impl Default for IntentConfig {
    fn default() -> Self {
        Self {
            language: "en".to_string(),
            require_non_empty: true,
            required_sections: Vec::new(),
            max_lines: 0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct GraphConfig {
    pub default_depth: usize,
    pub detect_scc: bool,
}

impl Default for GraphConfig {
    fn default() -> Self {
        Self {
            default_depth: 3,
            detect_scc: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct PromptConfig {
    pub file: String,
    pub focus_areas: Vec<String>,
    pub extra_rules: Vec<String>,
}

impl Default for PromptConfig {
    fn default() -> Self {
        Self {
            file: ".mela/prompt.md".to_string(),
            focus_areas: vec![
                "Correctness invariants and edge-case assumptions".to_string(),
                "Architectural rationale and abstraction boundaries".to_string(),
                "Security, resource, and performance constraints".to_string(),
            ],
            extra_rules: Vec::new(),
        }
    }
}

impl MelaConfig {
    pub fn load_from_root(root: &Path, force_zero: bool) -> Result<Self> {
        let config_path = root.join(MELA_DIR).join(CONFIG_FILE);
        let mut cfg = if config_path.exists() {
            let content = fs::read_to_string(&config_path)
                .with_context(|| format!("failed to read {}", config_path.display()))?;
            toml::from_str::<MelaConfig>(&content)
                .with_context(|| format!("failed to parse {}", config_path.display()))?
        } else {
            let mut default_cfg = MelaConfig::default();
            if let Some(name) = root.file_name().and_then(|s| s.to_str()) {
                default_cfg.project.name = name.to_string();
            }
            default_cfg
        };

        cfg.hash.hex_length = cfg.hash.hex_length.clamp(8, 64);
        if force_zero {
            cfg.language.mode = AdapterMode::Zero;
        }
        Ok(cfg)
    }

    pub fn find_project_root(start: &Path) -> PathBuf {
        let mut cur = start.to_path_buf();
        loop {
            if cur.join(MELA_DIR).is_dir() {
                return cur;
            }
            if !cur.pop() {
                break;
            }
        }
        start.to_path_buf()
    }

    pub fn to_commented_toml(&self) -> Result<String> {
        let raw = toml::to_string_pretty(self)?;
        let header = "# Meta-lang (.mela/config.toml)\n\
                      # Project configuration for code intent and dependency tracking\n\n";
        Ok(format!("{header}{raw}"))
    }
}
