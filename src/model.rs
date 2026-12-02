// @scope.file core.model
// @hash sha256:27080039033e61b9
// @implements spec.architecture sha256:d279535e138ccd5f
// Shared domain types (`Scope`, `Reference`, `GraphEdge`, `Diagnostic`, `Span`).

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BoundaryStyle {
    ExplicitBlock,
    HeaderAttached,
    WholeFile,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Span {
    pub file: String,
    pub start_line: usize,
    pub end_line: usize,
    pub start_byte: usize,
    pub end_byte: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HashEntry {
    pub raw: String,
    pub line: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImplementsLink {
    pub target: String,
    pub declared_hash: Option<String>,
    pub line: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Scope {
    pub id: String,
    pub kind: String,
    pub boundary_style: BoundaryStyle,
    pub span: Span,
    pub header_start_line: usize,
    pub header_end_line: usize,
    pub comment_prefix: String,
    pub comment_suffix: String,
    pub declared_hash: Option<HashEntry>,
    pub computed_hash: String,
    pub intent: String,
    pub explicit_parent: Option<String>,
    pub parent: Option<String>,
    pub children: Vec<String>,
    pub implements: Vec<ImplementsLink>,
    pub symbol_name: Option<String>,
    pub ignored_calls: Vec<String>,
}

impl Scope {
    pub fn hash_matches(&self) -> bool {
        match &self.declared_hash {
            Some(decl) => hashes_match(&decl.raw, &self.computed_hash),
            None => false,
        }
    }
}

pub fn hashes_match(declared: &str, computed: &str) -> bool {
    let d = declared.trim();
    let c = computed.trim();
    if d.is_empty() || d.contains('<') || d == "pending" || d == "todo" {
        return false;
    }
    if d == c {
        return true;
    }
    // Support matching sha256:<prefix> if hex length >= 8 matches exact computed prefix
    let d_hex = d.strip_prefix("sha256:").unwrap_or(d);
    let c_hex = c.strip_prefix("sha256:").unwrap_or(c);
    if d_hex.len() >= 8
        && c_hex.len() >= 8
        && d_hex.chars().all(|ch| ch.is_ascii_hexdigit())
        && c_hex.chars().all(|ch| ch.is_ascii_hexdigit())
    {
        let min_len = d_hex.len().min(c_hex.len());
        return d_hex[..min_len].eq_ignore_ascii_case(&c_hex[..min_len])
            && d_hex.len() == c_hex.len();
    }
    false
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RefStyle {
    Wrapped,
    LeadingBlock,
    Inline,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reference {
    pub source_scope: Option<String>,
    pub target: String,
    pub declared_version: Option<String>,
    pub is_default: bool,
    pub is_external: bool,
    pub ecosystem: Option<String>,
    pub intent: String,
    pub style: RefStyle,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AstSymbol {
    pub name: String,
    pub kind: String,
    pub is_public: bool,
    pub file: String,
    pub attr_start_line: usize,
    pub start_line: usize,
    pub end_line: usize,
    pub start_byte: usize,
    pub end_byte: usize,
    /// Go method receiver variable name (e.g. `mx` in `func (mx *Mux) f()`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub receiver: Option<String>,
    /// Go method receiver type name (e.g. `Mux`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DetectedCall {
    pub callee_text: String,
    pub short_name: String,
    pub qualifier: Option<String>,
    pub file: String,
    pub line: usize,
    pub enclosing_scope: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileImport {
    /// Raw module/package specifier (e.g. `./foo`, `@xmpp/xml`, `@fluux/sdk`, `std::time`, `crate::auth`).
    pub source: String,
    /// Local identifier bindings introduced by this import (aliases when renamed).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub symbols: Vec<String>,
    /// True for wildcard/namespace/dynamic imports (`import *`, `export *`, `use foo::*`, `import(...)`).
    #[serde(default)]
    pub is_wildcard: bool,
    /// True for project-relative imports (`./`, `../`, `@/`, `~/`, Rust `crate::`/`super::`/`self::`, Python `.foo`).
    #[serde(default)]
    pub is_relative: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RelationKind {
    Contains,
    Implements,
    Depends,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GraphEdge {
    pub from: String,
    pub to: String,
    pub kind: RelationKind,
    pub is_external: bool,
    pub declared_version: Option<String>,
    pub target_version: Option<String>,
    pub stale: bool,
    pub is_default: bool,
    pub intent: String,
    pub location: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Error,
    Warning,
    Info,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum DiagnosticCode {
    ScopeUnclosed,
    ScopeEndMismatch,
    DuplicateScopeId,
    HeaderScopeUnbound,
    MissingFnScope,
    EmptyScopeIntent,
    MissingIntentSection,
    ScopeIntentTooLong,
    ScopeHashMissing,
    ScopeHashMismatch,
    RefUnclosed,
    EmptyRefIntent,
    RefHashMissing,
    RefTargetNotFound,
    RefHashStale,
    ParentTargetNotFound,
    ParentCycle,
    ImplementsTargetNotFound,
    ImplementsHashStale,
    ImplementsCycle,
    UnreferencedCall,
    UnresolvedCall,
    ExternalDepMismatch,
    ExternalDepUnverified,
    UnsupportedSpecVersion,
    InvalidConfig,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Diagnostic {
    pub severity: Severity,
    pub code: DiagnosticCode,
    pub message: String,
    pub file: Option<String>,
    pub line: Option<usize>,
    pub scope_id: Option<String>,
    pub hint: Option<String>,
}
