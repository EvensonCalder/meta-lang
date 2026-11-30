use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;
use tempfile::TempDir;

use meta_lang::config::{MelaConfig, RequireFnScope, RuleSeverity};
use meta_lang::hash::rewrite_scope_hashes_in_source;
use meta_lang::index::ProjectIndex;
use meta_lang::model::{DiagnosticCode, Severity};
use meta_lang::validator::validate_project;

fn write_all_scope_hashes(root: &Path, cfg: &MelaConfig) {
    let index = ProjectIndex::build(root, &[], cfg).unwrap();
    let mut by_file: std::collections::BTreeMap<String, Vec<&meta_lang::model::Scope>> =
        std::collections::BTreeMap::new();
    for s in index.scopes.values() {
        by_file.entry(s.span.file.clone()).or_default().push(s);
    }
    for (rel, scopes) in by_file {
        let p = root.join(rel);
        let src = fs::read_to_string(&p).unwrap();
        let (updated, count) = rewrite_scope_hashes_in_source(&src, &scopes);
        if count > 0 {
            fs::write(&p, updated).unwrap();
        }
    }
}

#[test]
fn ts_new_expression_es_private_methods_optional_chaining_and_strict_warning_rule() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();

    fs::write(
        root.join("errors.ts"),
        r#"// @scope errors.ResponseSizeError
// @hash pending
// Raised when response body exceeds configured maxBytes limit.
export class ResponseSizeError extends Error {
    constructor(limit: number) {
        super(`Exceeded ${limit}`);
    }
}
"#,
    )
    .unwrap();

    fs::write(
        root.join("Ky.ts"),
        r#"import {ResponseSizeError} from './errors.js';

export class Ky {
    static create(limit: number): Promise<string> {
        // @scope core.Ky.create
        // @hash pending
        // Instantiate Ky client and race body read against timeout.
        function runCreate(): Promise<string> {
            const ky = new Ky();
            return ky
                .#raceBodyRead(limit);
        }
        return runCreate();
    }

    // @scope core.Ky.getEffectiveTimeout
    // @hash pending
    // Resolve active per-request timeout budget.
    #getEffectiveTimeout(): number {
        return 1000;
    }

    // @scope.begin core.Ky.raceBodyRead kind=method
    // @hash pending
    // Enforce timeout and response size limits while streaming body.
    async #raceBodyRead(limit: number): Promise<string> {
        const t = this?.#getEffectiveTimeout();
        if (t > limit) {
            throw new ResponseSizeError(limit);
        }
        return 'ok';
    }
    // @scope.end core.Ky.raceBodyRead
}
"#,
    )
    .unwrap();

    // Default config: `unreferenced_call_severity` is `Warning` and stays `Warning` under `--strict`
    let cfg_default = MelaConfig::default();
    assert_eq!(
        cfg_default.validation.unreferenced_call_severity,
        RuleSeverity::Warning
    );
    write_all_scope_hashes(root, &cfg_default);

    let idx = ProjectIndex::build(root, &[], &cfg_default).unwrap();
    let rep_strict = validate_project(&idx, &cfg_default, true);
    assert!(
        rep_strict.valid,
        "default Warning severity must NOT fail --strict: {rep_strict:?}"
    );
    assert_eq!(rep_strict.error_count, 0);

    let unref: Vec<_> = rep_strict
        .diagnostics
        .iter()
        .filter(|d| d.code == DiagnosticCode::UnreferencedCall)
        .collect();
    assert_eq!(
        unref.len(),
        3,
        "expected 3 unreferenced calls (ky.#raceBodyRead, this?.#getEffectiveTimeout, new ResponseSizeError): {unref:?}"
    );
    assert!(unref.iter().all(|d| d.severity == Severity::Warning));
    assert!(
        unref
            .iter()
            .all(|d| d.hint.as_deref().is_some_and(|h| h.contains("@ref.ignore"))),
        "hint should advertise @ref.ignore escape hatch: {unref:?}"
    );

    // Explicit `unreferenced_call_severity = "error"` promotes UnreferencedCall to Error
    let mut cfg_err = cfg_default.clone();
    cfg_err.validation.unreferenced_call_severity = RuleSeverity::Error;
    let rep_err = validate_project(&idx, &cfg_err, true);
    assert!(!rep_err.valid);
    assert_eq!(rep_err.error_count, 3);

    // Silencing by target Scope ID with `: <reason>` prose must ignore only that target
    let ky_src = fs::read_to_string(root.join("Ky.ts")).unwrap().replace(
        "throw new ResponseSizeError(limit);",
        "// @ref.ignore errors.ResponseSizeError : surfaced to caller catch handler\n            throw new ResponseSizeError(limit);",
    );
    fs::write(root.join("Ky.ts"), ky_src).unwrap();
    write_all_scope_hashes(root, &cfg_err);

    let idx2 = ProjectIndex::build(root, &[], &cfg_err).unwrap();
    let rep2 = validate_project(&idx2, &cfg_err, true);
    assert_eq!(
        rep2.error_count, 2,
        "expected ResponseSizeError to be silenced by `@ref.ignore <target_id> : <reason>`: {rep2:?}"
    );
}

#[test]
fn go_custom_receiver_cross_package_and_interface_non_collision() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();
    fs::create_dir_all(root.join("middleware")).unwrap();

    fs::write(
        root.join("context.go"),
        r#"package chi

type Context struct{}

// @scope context.route_context
// @hash pending
// Extractchi routing Context from request context.
func RouteContext(ctx any) *Context {
    return &Context{}
}
"#,
    )
    .unwrap();

    fs::write(
        root.join("chain.go"),
        r#"package chi

type ChainHandler struct{}

func Chain(middlewares ...any) ChainHandler {
    return ChainHandler{}
}

// @scope chain.handler
// @hash pending
// Wrap terminal endpoint handler with middleware chain.
func (c ChainHandler) Handler(h any) any {
    return h
}
"#,
    )
    .unwrap();

    fs::write(
        root.join("mux.go"),
        r#"package chi

type Handler interface {
    ServeHTTP(w any, r any)
}

type Mux struct {
    middlewares []any
}

// @scope mux.handle
// @hash pending
// Register route pattern onto routing trie.
func (mx *Mux) handle(pattern string, h Handler) {}

// @scope mux.serve_http
// @hash pending
// Dispatch incoming HTTP request through Mux routing table.
func (mx *Mux) ServeHTTP(w any, r any) {}

// @scope mux.mount
// @hash pending
// Mount sub-router under path prefix and wrap with middleware stack.
func (mx *Mux) Mount(pattern string, h Handler) {
    _ = Chain(mx.middlewares...).Handler(h)
    mx.handle(pattern, h)
    h.ServeHTTP(nil, nil)
}
"#,
    )
    .unwrap();

    fs::write(
        root.join("middleware/strip.go"),
        r#"package middleware

import "example.com/chi"

type Handler interface {
    ServeHTTP(w any, r any)
}

// @scope middleware.strip_slashes
// @hash pending
// Trim trailing slash on RoutePath before forwarding to next handler.
func StripSlashes(next Handler, r any) {
    _ = chi.RouteContext(r)
    next.ServeHTTP(nil, r)
}
"#,
    )
    .unwrap();

    let mut cfg = MelaConfig::default();
    cfg.validation.unreferenced_call_severity = RuleSeverity::Error;
    write_all_scope_hashes(root, &cfg);

    let idx = ProjectIndex::build(root, &[], &cfg).unwrap();
    let rep = validate_project(&idx, &cfg, true);

    let unref: Vec<_> = rep
        .diagnostics
        .iter()
        .filter(|d| d.code == DiagnosticCode::UnreferencedCall)
        .collect();
    assert_eq!(
        unref.len(),
        3,
        "expected mx.handle, Chain(...).Handler, and chi.RouteContext (NOT h.ServeHTTP or next.ServeHTTP): {rep:?}"
    );
    assert!(unref.iter().any(|d| d.message.contains("mux.handle")));
    assert!(unref.iter().any(|d| d.message.contains("chain.handler")));
    assert!(
        unref
            .iter()
            .any(|d| d.message.contains("context.route_context"))
    );
    assert!(
        !rep.diagnostics
            .iter()
            .any(|d| d.message.contains("ServeHTTP")),
        "interface calls h.ServeHTTP / next.ServeHTTP must not trigger false diagnostics: {rep:?}"
    );

    // Add the 3 true `@ref`s and verify `--strict` passes with 0 errors, 0 warnings, 0 info
    let h_handle = idx.scopes["mux.handle"].computed_hash.clone();
    let h_chain = idx.scopes["chain.handler"].computed_hash.clone();
    let h_rctx = idx.scopes["context.route_context"].computed_hash.clone();

    let mux_updated = fs::read_to_string(root.join("mux.go")).unwrap().replace(
        "// @scope mux.mount\n",
        &format!(
            "// @scope mux.mount\n// @ref default mux.handle {h_handle}\n// @ref default chain.handler {h_chain}\n"
        ),
    );
    fs::write(root.join("mux.go"), mux_updated).unwrap();

    let strip_updated = fs::read_to_string(root.join("middleware/strip.go"))
        .unwrap()
        .replace(
            "// @scope middleware.strip_slashes\n",
            &format!(
                "// @scope middleware.strip_slashes\n// @ref default context.route_context {h_rctx}\n"
            ),
        );
    fs::write(root.join("middleware/strip.go"), strip_updated).unwrap();
    write_all_scope_hashes(root, &cfg);

    let idx_clean = ProjectIndex::build(root, &[], &cfg).unwrap();
    let rep_clean = validate_project(&idx_clean, &cfg, true);
    assert!(rep_clean.valid, "expected clean chi check: {rep_clean:?}");
    assert_eq!(rep_clean.error_count, 0);
    assert_eq!(rep_clean.warning_count, 0);
    assert_eq!(rep_clean.info_count, 0);
}

#[test]
fn rust_self_qualified_new_trait_call_multiline_attr_and_visibility() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();

    fs::write(
        root.join("auth.rs"),
        r#"// @scope auth.verify
// @hash pending
// Validate signature with multi-line attribute above doc comments.
#[allow(
    clippy::needless_pass_by_value,
    unused_variables,
)]
/// Verifies caller token.
/// Rejects empty tokens.
pub fn verify(tok: &str) -> bool {
    !tok.is_empty()
}
"#,
    )
    .unwrap();

    fs::write(
        root.join("store.rs"),
        r#"mod external_unloaded;

pub trait Backend {
    fn sig_only(&self);
    type Output;

    // @scope store.Backend.flush
    // @hash pending
    // Flush buffered backend state.
    fn flush(&self) {}
}

pub union RawWord {
    pub u: u64,
    pub i: i64,
}

macro_rules! noop_mac {
    () => {};
}

pub struct Store<T>(pub T);

impl<T: Default> Store<T> {
    // @scope store.Store.new
    // @hash pending
    // Construct an initialized generic Store.
    pub fn new() -> Self {
        Self(T::default())
    }

    pub(self) fn private_to_mod(&self) {}
}

impl<T: Default> Backend for Store<T> {
    type Output = u64;
    fn sig_only(&self) {}
}

impl<T: Default> Store<T> {
    // @scope store.Store.reset_and_flush
    // @hash pending
    // Rebuild Store via Self::new, flush trait, and verify auth token.
    pub fn reset_and_flush(&self, tok: &str) -> Self {
        fn verify(_local_shadow: &str) -> bool {
            true
        }
        let _ = verify(tok);
        let _ = crate::auth::verify(tok);
        <Self as Backend>::flush(self);
        Self::only_on_unrelated();
        Self::new()
    }
}

pub struct Unrelated;

impl Unrelated {
    // @scope store.Unrelated.only_on_unrelated
    // @hash pending
    // Method belonging to a completely separate struct in the same file.
    pub fn only_on_unrelated() {}
}
"#,
    )
    .unwrap();

    let mut cfg = MelaConfig::default();
    cfg.scope.require_fn_scope = RequireFnScope::Public;
    cfg.validation.unreferenced_call_severity = RuleSeverity::Error;
    write_all_scope_hashes(root, &cfg);

    let idx = ProjectIndex::build(root, &[], &cfg).unwrap();
    let rep = validate_project(&idx, &cfg, true);

    assert!(
        !rep.diagnostics
            .iter()
            .any(|d| d.code == DiagnosticCode::HeaderScopeUnbound),
        "multi-line #[allow(...)] above /// doc comments must not cause HeaderScopeUnbound: {rep:?}"
    );
    assert!(
        !rep.diagnostics
            .iter()
            .any(|d| d.code == DiagnosticCode::MissingFnScope
                && d.message.contains("private_to_mod")),
        "pub(self) fn must not be treated as public for MissingFnScope: {rep:?}"
    );

    let unref: Vec<_> = rep
        .diagnostics
        .iter()
        .filter(|d| d.code == DiagnosticCode::UnreferencedCall)
        .collect();
    assert_eq!(
        unref.len(),
        3,
        "expected crate::auth::verify, <Self as Backend>::flush, and Self::new (NOT Unrelated::only_on_unrelated): {unref:?}"
    );
    assert!(unref.iter().any(|d| d.message.contains("auth.verify")));
    assert!(
        unref
            .iter()
            .any(|d| d.message.contains("store.Backend.flush"))
    );
    assert!(unref.iter().any(|d| d.message.contains("store.Store.new")));
    assert!(
        !unref
            .iter()
            .any(|d| d.message.contains("only_on_unrelated")),
        "Self:: inside impl Store must never fall back to impl Unrelated: {unref:?}"
    );
}

#[test]
fn scope_ignore_handles_long_doc_comments_single_symbol_and_file_scope_suppression() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();

    fs::write(
        root.join("lib.rs"),
        r#"// @scope.file svc.module
// @hash pending
// Core service module with whole-file governance.

// @scope svc.audit
// @hash pending
// Record security audit event.
pub fn audit() {}

// @scope.ignore
/// Doc comment line 1.
/// Doc comment line 2.
/// Doc comment line 3.
/// Doc comment line 4.
/// Doc comment line 5.
pub fn documented_helper() {
    audit();
}

// @scope.ignore
pub fn one_liner_ignored() {}
pub fn adjacent_unannotated_public() {}

// @scope.ignore
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unit_test_calls_audit_freely() {
        audit();
    }

    // @scope svc.tests.explicit_governed
    // @hash pending
    // Explicitly scoped helper inside ignored mod must still be checked.
    fn explicit_governed() {
        audit();
    }
}
"#,
    )
    .unwrap();

    let mut cfg = MelaConfig::default();
    cfg.scope.require_fn_scope = RequireFnScope::Public;
    cfg.validation.unreferenced_call_severity = RuleSeverity::Error;
    write_all_scope_hashes(root, &cfg);

    let idx = ProjectIndex::build(root, &[], &cfg).unwrap();
    let rep = validate_project(&idx, &cfg, true);

    let missing_fn: Vec<_> = rep
        .diagnostics
        .iter()
        .filter(|d| d.code == DiagnosticCode::MissingFnScope)
        .collect();
    assert_eq!(
        missing_fn.len(),
        1,
        "only `adjacent_unannotated_public` should trigger MissingFnScope: {missing_fn:?}"
    );
    assert!(
        missing_fn[0]
            .message
            .contains("adjacent_unannotated_public")
    );

    let unref: Vec<_> = rep
        .diagnostics
        .iter()
        .filter(|d| d.code == DiagnosticCode::UnreferencedCall)
        .collect();
    assert_eq!(
        unref.len(),
        1,
        "calls in @scope.ignore symbols must be suppressed except narrower explicit @scope: {unref:?}"
    );
    assert_eq!(
        unref[0].scope_id.as_deref(),
        Some("svc.tests.explicit_governed")
    );
}

#[test]
fn glob_normalization_focus_files_and_directory_pruning_work() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();
    fs::create_dir_all(root.join("src")).unwrap();
    fs::create_dir_all(root.join("src/tests")).unwrap();
    fs::create_dir_all(root.join("src/vendor")).unwrap();

    // Broken scopes inside excluded `src/tests/` (trailing slash) and `src\vendor\**` (backslash)
    fs::write(
        root.join("src/tests/bad.py"),
        "# @scope bad.t\n# @ref missing.x sha256:0000\ndef t(): pass\n",
    )
    .unwrap();
    fs::write(
        root.join("src/vendor/bad2.py"),
        "# @scope bad.v\n# @ref missing.y sha256:0000\ndef v(): pass\n",
    )
    .unwrap();

    fs::write(
        root.join("src/callee.py"),
        r#"# @scope core.callee
# @hash pending
# Compute canonical digest.
def callee() -> int:
    return 1
"#,
    )
    .unwrap();

    let mut cfg = MelaConfig::default();
    cfg.project.include = vec!["./src/**".to_string()];
    cfg.project.exclude = vec!["./src/tests/".to_string(), ".\\src\\vendor\\**".to_string()];
    write_all_scope_hashes(root, &cfg);

    let idx0 = ProjectIndex::build(root, &[], &cfg).unwrap();
    let callee_hash = idx0.scopes["core.callee"].computed_hash.clone();

    fs::write(
        root.join("src/caller.py"),
        format!(
            r#"# @scope core.caller
# @hash pending
# @ref default core.callee {callee_hash}
# Delegate to core.callee across files.
def caller() -> int:
    return callee()
"#
        ),
    )
    .unwrap();
    fs::write(
        root.join("src/unfocused_broken.py"),
        "# @scope core.broken\n# @hash pending\n# @ref nonexistent.target sha256:1234567890abcdef\n# Broken.\ndef b(): pass\n",
    )
    .unwrap();
    write_all_scope_hashes(root, &cfg);

    // Focused check on `src/caller.py` must still resolve `core.callee` in `src/callee.py`,
    // while omitting diagnostics from `src/unfocused_broken.py`!
    let idx_focused = ProjectIndex::build(root, &[PathBuf::from("src/caller.py")], &cfg).unwrap();
    assert!(!idx_focused.scopes.contains_key("bad.t"));
    assert!(!idx_focused.scopes.contains_key("bad.v"));
    let rep_focused = validate_project(&idx_focused, &cfg, true);
    assert!(
        rep_focused.valid,
        "focused file check must resolve cross-file @ref and filter unfocused errors: {rep_focused:?}"
    );
}

#[test]
fn nested_ignore_rules_apply_to_includes_and_focused_paths() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();
    fs::create_dir_all(root.join("app/src")).unwrap();
    fs::write(root.join("app/.gitignore"), "src/git_fixture.ts\n").unwrap();
    fs::write(root.join("app/.melaignore"), "src/mela_fixture.ts\n").unwrap();
    for name in ["git_fixture", "mela_fixture", "production"] {
        fs::write(
            root.join(format!("app/src/{name}.ts")),
            format!("// @scope.file {name}\n// Scan fixture.\nexport const value = 1\n"),
        )
        .unwrap();
    }
    let focused_dir = PathBuf::from("app/src");
    let mut cfg = MelaConfig::default();
    for include in [
        vec![],
        vec!["app/src/*.ts".into()],
        vec![
            "app/src/git_fixture.ts".into(),
            "app/src/mela_fixture.ts".into(),
            "app/src/production.ts".into(),
        ],
        vec![
            "app/src".into(),
            "app/src/production.ts".into(),
            "./app/src/production.ts".into(),
            "app/src/missing/fixture.ts".into(),
        ],
    ] {
        cfg.project.include = include;
        for focus in [&[][..], std::slice::from_ref(&focused_dir)] {
            let index = ProjectIndex::build(root, focus, &cfg).unwrap();
            assert_eq!(
                index.scopes.keys().map(String::as_str).collect::<Vec<_>>(),
                ["production"],
                "include: {:?}, focus: {focus:?}",
                cfg.project.include
            );
            assert_eq!(index.scanned_files, 1);
            if !focus.is_empty() {
                assert_eq!(
                    index.focus_files.unwrap(),
                    ["app/src/production.ts".to_owned()].into_iter().collect()
                );
            }
        }
        for name in ["git_fixture", "mela_fixture"] {
            let ignored_file = PathBuf::from(format!("app/src/{name}.ts"));
            let index =
                ProjectIndex::build(root, std::slice::from_ref(&ignored_file), &cfg).unwrap();
            assert!(index.focus_files.unwrap().is_empty());
        }
    }
}

#[cfg(unix)]
#[test]
fn exact_includes_scan_file_symlinks_by_link_path_without_traversing_dir_symlinks() {
    use std::os::unix::fs::symlink;

    let tmp = TempDir::new().unwrap();
    let root = tmp.path();
    fs::create_dir_all(root.join("app/real/nested")).unwrap();
    fs::write(root.join("app/.ignore"), "real/\nignored.py\n").unwrap();
    fs::write(
        root.join("app/real/nested/source.py"),
        "# @scope.file source\n# Scan fixture.\nVALUE = 1\n",
    )
    .unwrap();
    symlink("real/nested/source.py", root.join("app/visible.py")).unwrap();
    symlink("real/nested/source.py", root.join("app/ignored.py")).unwrap();
    symlink("real", root.join("app/linked")).unwrap();
    symlink("missing.py", root.join("app/dangling.py")).unwrap();

    let mut cfg = MelaConfig::default();
    cfg.project.include = [
        "app/real/nested/source.py",
        "app/visible.py",
        "app/ignored.py",
        "app/linked",
        "app/linked/nested/source.py",
        "app/dangling.py",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect();

    let scoped_file = "app/visible.py";
    let whole = ProjectIndex::build(root, &[], &cfg).unwrap();
    assert_eq!(whole.scanned_files, 1);
    assert_eq!(whole.scopes["source"].span.file, scoped_file);

    let focused = ProjectIndex::build(
        root,
        &[
            PathBuf::from(scoped_file),
            PathBuf::from("app/ignored.py"),
            PathBuf::from("app/linked/nested/source.py"),
        ],
        &cfg,
    )
    .unwrap();
    assert_eq!(focused.scanned_files, 1);
    assert_eq!(
        focused.focus_files.unwrap(),
        [scoped_file.to_owned()].into_iter().collect()
    );
}

#[test]
fn heuristic_calls_resolve_within_language_families() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();
    fs::write(
        root.join("digest.ts"),
        "// @scope.file browser.digest\n// Browser implementation.\nexport function update() {}\n",
    )
    .unwrap();
    fs::write(
        root.join("browser.js"),
        "// @scope.file browser.caller\n// Browser caller.\nimport * as digest from './digest.ts';\ndigest.update();\n",
    )
    .unwrap();
    fs::write(
        root.join("native.rs"),
        "// @scope.file native.digest\n// Native implementation.\nfn append(digest: ExternalDigest) { digest.update(); }\n",
    )
    .unwrap();
    let cfg = MelaConfig::default();
    write_all_scope_hashes(root, &cfg);

    let index = ProjectIndex::build(root, &[], &cfg).unwrap();
    let report = validate_project(&index, &cfg, true);
    let callers: Vec<_> = report
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.code == DiagnosticCode::UnreferencedCall)
        .filter_map(|diagnostic| diagnostic.scope_id.as_deref())
        .collect();
    assert_eq!(callers, ["browser.caller"], "{report:?}");
}

#[test]
fn parent_existence_parent_cycles_and_implements_cycles_are_reported() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();

    fs::write(
        root.join("graph_hygiene.py"),
        r#"# @scope orphan.child
# @hash pending
# @parent missing.parent
# Scope declaring a nonexistent @parent.
def orphan():
    pass

# @scope cyc.p1
# @hash pending
# @parent cyc.p2
# First half of @parent cycle.
def p1():
    pass

# @scope cyc.p2
# @hash pending
# @parent cyc.p1
# Second half of @parent cycle.
def p2():
    pass

# @scope spec.self_imp
# @hash pending
# @implements spec.self_imp
# Scope that @implements itself.
def self_imp():
    pass

# @scope spec.a
# @hash pending
# @implements spec.b
# Mutual @implements cycle A -> B.
def a():
    pass

# @scope spec.b
# @hash pending
# @implements spec.a
# Mutual @implements cycle B -> A.
def b():
    pass
"#,
    )
    .unwrap();

    let cfg = MelaConfig::default();
    write_all_scope_hashes(root, &cfg);

    let idx = ProjectIndex::build(root, &[], &cfg).unwrap();
    let rep = validate_project(&idx, &cfg, true);
    assert!(!rep.valid);
    assert!(
        rep.diagnostics
            .iter()
            .any(|d| d.code == DiagnosticCode::ParentTargetNotFound
                && d.scope_id.as_deref() == Some("orphan.child")),
        "expected ParentTargetNotFound: {rep:?}"
    );
    assert!(
        rep.diagnostics
            .iter()
            .any(|d| d.code == DiagnosticCode::ParentCycle),
        "expected ParentCycle: {rep:?}"
    );
    let imp_cycles: Vec<_> = rep
        .diagnostics
        .iter()
        .filter(|d| d.code == DiagnosticCode::ImplementsCycle)
        .collect();
    assert_eq!(
        imp_cycles.len(),
        3,
        "expected self-@implements + both edges of A<->B cycle: {imp_cycles:?}"
    );
}

#[test]
fn requirements_txt_two_char_operators_pep503_dots_and_non_semver_npm_specs() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();

    fs::write(
        root.join("requirements.txt"),
        "httpx<=0.27.2\npydantic~=2.8.2 ; python_version >= '3.10'\ncryptography==43.0.1 --hash=sha256:deadbeef\nzope.interface>=6.4.0\n",
    )
    .unwrap();
    fs::write(
        root.join("package.json"),
        r#"{"dependencies": {"internal-pkg": "workspace:*", "canary-pkg": "latest", "zod": "^3.23.8"}}"#,
    )
    .unwrap();

    fs::write(
        root.join("deps.py"),
        r#"# @scope app.deps
# @hash pending
# @ref default httpx@0.27
# @ref default pydantic@2.8
# @ref default cryptography@43.0.1
# @ref default zope_interface@6.4
# @ref default internal-pkg@1.0.0
# @ref default zod@3.23
# Verify external manifest operator parsing.
def check_deps() -> bool:
    return True
"#,
    )
    .unwrap();

    let cfg = MelaConfig::default();
    write_all_scope_hashes(root, &cfg);

    let idx = ProjectIndex::build(root, &[], &cfg).unwrap();
    let rep = validate_project(&idx, &cfg, true);
    assert!(
        rep.valid,
        "expected <=, ~=, ; markers, --hash, PEP 503 dots, and workspace:* to validate cleanly: {rep:?}"
    );
}

#[test]
fn linear_scaling_on_multi_hundred_scope_project() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();
    let cfg = MelaConfig::default();

    fs::write(
        root.join("leaf.py"),
        "# @scope leaf.fn_0\n# @hash pending\n# Leaf helper.\ndef fn_0(x: int) -> int:\n    return x + 1\n",
    )
    .unwrap();
    write_all_scope_hashes(root, &cfg);
    let leaf_hash = ProjectIndex::build(root, &[], &cfg).unwrap().scopes["leaf.fn_0"]
        .computed_hash
        .clone();

    for f_idx in 0..25 {
        let mut content =
            format!("# @scope.file pkg.mod_{f_idx}\n# @hash pending\n# Module {f_idx}.\n\n");
        for s_idx in 0..10 {
            content.push_str(&format!(
                "# @scope pkg.mod_{f_idx}.work_{s_idx}\n# @hash pending\n# @ref default leaf.fn_0 {leaf_hash}\n# Worker {s_idx}.\ndef work_{s_idx}(v: int) -> int:\n    return fn_0(v)\n\n"
            ));
        }
        fs::write(root.join(format!("mod_{f_idx}.py")), content).unwrap();
    }
    write_all_scope_hashes(root, &cfg);

    let start = Instant::now();
    let idx = ProjectIndex::build(root, &[], &cfg).unwrap();
    let rep = validate_project(&idx, &cfg, true);
    let elapsed = start.elapsed();

    assert!(
        rep.valid,
        "synthetic 276-scope project should pass: {rep:?}"
    );
    assert_eq!(idx.scopes.len(), 276);
    assert!(
        elapsed.as_secs_f64() < 2.5,
        "expected sub-2.5s build+validate on 276 scopes, took {elapsed:?}"
    );
}

#[test]
fn parallel_index_determinism_unannotated_fast_path_and_readonly_cache() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();
    fs::create_dir_all(root.join(".mela")).unwrap();
    let cfg = MelaConfig::default();
    fs::write(
        root.join(".mela/config.toml"),
        cfg.to_commented_toml().unwrap(),
    )
    .unwrap();

    // 25 unannotated brownfield files that `build_for_query(..., false)` fast-paths past AST parsing
    for i in 0..25 {
        fs::write(
            root.join(format!("legacy_{i:02}.rs")),
            format!("pub fn legacy_fn_{i}(x: i32) -> i32 {{\n    x + {i}\n}}\n"),
        )
        .unwrap();
    }

    // 5 governed files including a deterministic DuplicateScopeId across `gov_1.rs` and `gov_3.rs`
    fs::write(
        root.join("gov_0.rs"),
        "// @scope core.leaf\n// @hash pending\n// Core leaf.\npub fn leaf() -> i32 { 1 }\n",
    )
    .unwrap();
    write_all_scope_hashes(root, &cfg);
    let leaf_hash = ProjectIndex::build(root, &[], &cfg).unwrap().scopes["core.leaf"]
        .computed_hash
        .clone();

    for g in 1..5 {
        let scope_id = if g == 1 || g == 3 {
            "core.dup".to_string()
        } else {
            format!("core.worker_{g}")
        };
        fs::write(
            root.join(format!("gov_{g}.rs")),
            format!(
                "// @scope {scope_id}\n// @hash pending\n// @ref default core.leaf {leaf_hash}\n// Worker {g}.\npub fn run_{g}() -> i32 {{ leaf() }}\n"
            ),
        )
        .unwrap();
    }
    write_all_scope_hashes(root, &cfg);

    // Ensure read-only builds never create `.mela/cache.json`
    let cache_file = root.join(".mela/cache.json");
    assert!(!cache_file.exists());

    let idx_full = ProjectIndex::build_for_query(root, &[], &cfg, true).unwrap();
    let idx_fast = ProjectIndex::build_for_query(root, &[], &cfg, false).unwrap();
    assert!(
        !cache_file.exists(),
        "read-only index builds must not write .mela/cache.json"
    );

    assert_eq!(idx_full.scanned_files, 30);
    assert_eq!(idx_fast.scanned_files, 30);
    assert_eq!(idx_full.scanned_by_ext, idx_fast.scanned_by_ext);
    assert_eq!(idx_full.scopes, idx_fast.scopes);
    assert_eq!(idx_full.edges, idx_fast.edges);
    assert!(
        idx_fast.symbols.len() < idx_full.symbols.len(),
        "fast query mode should skip AST symbol extraction on unannotated brownfield files"
    );

    let rep_full = validate_project(&idx_full, &cfg, true);
    let rep_fast = validate_project(&idx_fast, &cfg, true);
    assert_eq!(rep_full.diagnostics, rep_fast.diagnostics);
    // Deterministic first-file winner (`gov_1.rs` < `gov_3.rs`) regardless of thread scheduling
    let dup = rep_fast
        .diagnostics
        .iter()
        .find(|d| d.code == DiagnosticCode::DuplicateScopeId)
        .expect("expected DuplicateScopeId");
    assert_eq!(dup.file.as_deref(), Some("gov_3.rs"));
    assert!(dup.message.contains("gov_1.rs"));

    idx_fast.save_cache_if_initialized().unwrap();
    assert!(cache_file.exists());
}

#[test]
fn rust_macro_calls_config_validation_and_graph_root_completeness() {
    use meta_lang::graph::{NavDirection, build_context_view, build_graph_data};
    use meta_lang::render::text::format_context;

    let tmp = TempDir::new().unwrap();
    let root = tmp.path();

    fs::write(
        root.join("spec.md"),
        "<!-- @scope.begin spec.top kind=spec -->\n<!-- @hash pending -->\nTop-level specification.\n<!-- @scope.end -->\n",
    )
    .unwrap();
    fs::write(
        root.join("auth.rs"),
        r#"// @scope auth.verify
// @hash pending
// Verify token inside macro calls.
pub fn verify(tok: &str) -> bool {
    !tok.is_empty()
}

// @scope auth.fake_in_string
// @hash pending
// Must never be matched from inside a string literal.
pub fn fake_in_string() -> bool {
    true
}
"#,
    )
    .unwrap();
    fs::write(
        root.join("caller.rs"),
        r#"// @scope cyc.a
// @hash pending
// @implements cyc.b
// Cycle member A that invokes auth::verify inside assert_eq!.
pub fn run_a(tok: &str) {
    println!("literal mentioning fake_in_string() must be ignored");
    assert_eq!(auth::verify(tok), true);
}

// @scope cyc.b
// @hash pending
// @implements cyc.a
// Cycle member B.
pub fn run_b() {}
"#,
    )
    .unwrap();

    let cfg = MelaConfig::default();
    write_all_scope_hashes(root, &cfg);

    let idx = ProjectIndex::build_for_query(root, &[], &cfg, false).unwrap();
    let rep = validate_project(&idx, &cfg, true);

    // 1. Macro call `auth::verify(tok)` inside `assert_eq!` is detected; `fake_in_string()` in string is NOT!
    let unref: Vec<_> = rep
        .diagnostics
        .iter()
        .filter(|d| d.code == DiagnosticCode::UnreferencedCall)
        .collect();
    assert_eq!(unref.len(), 1, "{rep:?}");
    assert!(unref[0].message.contains("auth.verify"), "{unref:?}");
    assert!(
        !rep.diagnostics
            .iter()
            .any(|d| d.message.contains("fake_in_string"))
    );

    // 2. `@implements` cycle component (`cyc.a` <-> `cyc.b`) remains visible alongside `spec.top`
    let graph = build_graph_data(&idx, &cfg, None, 3, NavDirection::Down);
    assert!(graph.nodes.iter().any(|n| n.id == "spec.top"));
    assert!(
        graph.nodes.iter().any(|n| n.id == "cyc.a") && graph.nodes.iter().any(|n| n.id == "cyc.b"),
        "implements-cycle component must not disappear from root graph: {:?}",
        graph.nodes
    );

    // 3. Invalid config algorithm & whitespace tag_prefix report InvalidConfig
    let mut bad_cfg = MelaConfig::default();
    bad_cfg.hash.algorithm = "blake3".to_string();
    bad_cfg.annotation.tag_prefix = "@ bad".to_string();
    let bad_rep = validate_project(&idx, &bad_cfg, true);
    let invalid_cfg: Vec<_> = bad_rep
        .diagnostics
        .iter()
        .filter(|d| d.code == DiagnosticCode::InvalidConfig)
        .collect();
    assert_eq!(invalid_cfg.len(), 2, "{bad_rep:?}");

    // 4. `ContextLink.peer_location` includes target `file:start-end` in context view & text output
    let h_verify = idx.scopes["auth.verify"].computed_hash.clone();
    let caller_with_ref = fs::read_to_string(root.join("caller.rs")).unwrap().replace(
        "// @scope cyc.a\n",
        &format!("// @scope cyc.a\n// @ref default auth.verify {h_verify}\n"),
    );
    fs::write(root.join("caller.rs"), caller_with_ref).unwrap();
    write_all_scope_hashes(root, &cfg);
    let idx2 = ProjectIndex::build_for_query(root, &[], &cfg, false).unwrap();
    let ctx = build_context_view(&idx2, &cfg, Some("cyc.a"), 1, false, Some(2000));
    assert_eq!(
        ctx.items[0].outgoing_calls[0].peer_location.as_deref(),
        Some("auth.rs:1-6")
    );
    let rendered = format_context(&ctx, false);
    assert!(rendered.contains("auth.verify @ auth.rs:1-6"), "{rendered}");
}

#[test]
fn parent_cycle_wholefile_calls_index_root_anchoring_and_semver_ranges() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();

    // Bug 6.1: `src/target/emit.rs` must NOT be pruned by default root-anchored `target/**`!
    fs::create_dir_all(root.join("src/target")).unwrap();
    fs::write(
        root.join("src/target/emit.rs"),
        "// @scope.file core.emit\n\
         // @hash pending\n\
         // Emit helper governed via WholeFile scope.\n\
         pub fn emit_event() -> usize { 42 }\n",
    )
    .unwrap();

    // Bug V1 (mixed physical-enclosure + `@parent` cycle) + WholeFile inner-symbol `UnreferencedCall` + Bug 7.1/7.2
    fs::write(
        root.join("src/caller.rs"),
        "// @scope.begin cyc.parent_a\n\
         // @parent cyc.parent_b\n\
         // @hash pending\n\
         // @ref default react@18.3.1\n\
         // @ref default pyjwt@2.9.0\n\
         // Outer container that mistakenly sets its own physical child as `@parent`.\n\
         pub mod outer {\n\
             // @scope cyc.parent_b\n\
             // @hash pending\n\
             // Nested child invoking WholeFile inner function `emit_event()`.\n\
             pub fn run_caller() -> usize {\n\
                 crate::target::emit::emit_event()\n\
             }\n\
         }\n\
         // @scope.end\n",
    )
    .unwrap();

    fs::write(
        root.join("package.json"),
        r#"{"dependencies": {"react": "^18.2.0"}}"#,
    )
    .unwrap();
    fs::write(
        root.join("pyproject.toml"),
        "[project]\nname = \"demo\"\ndependencies = [\"pyjwt>=2.7.0,<3.0.0,!=2.8.0; sys_platform == 'linux'\"]\n",
    )
    .unwrap();

    let cfg = MelaConfig::default();
    write_all_scope_hashes(root, &cfg);

    let idx = ProjectIndex::build(root, &[], &cfg).unwrap();
    assert!(
        idx.scopes.contains_key("core.emit"),
        "nested `src/target/` must not be pruned by root `target/**`"
    );

    let rep = validate_project(&idx, &cfg, true);
    // 1. `ParentCycle` detected!
    assert!(
        rep.diagnostics
            .iter()
            .any(|d| d.code == DiagnosticCode::ParentCycle),
        "expected ParentCycle diagnostic: {rep:?}"
    );
    // 2. WholeFile inner function `emit_event()` detected as UnreferencedCall pointing to `core.emit`!
    assert!(
        rep.diagnostics.iter().any(|d| {
            d.code == DiagnosticCode::UnreferencedCall && d.message.contains("core.emit")
        }),
        "expected WholeFile inner symbol call to resolve to `core.emit`: {rep:?}"
    );
    // 3. `react@18.3.1` satisfies `^18.2.0` and `pyjwt@2.9.0` satisfies `>=2.7.0,<3.0.0,!=2.8.0`!
    assert!(
        !rep.diagnostics.iter().any(|d| matches!(
            d.code,
            DiagnosticCode::ExternalDepMismatch | DiagnosticCode::ExternalDepUnverified
        )),
        "semver range deps should validate cleanly: {rep:?}"
    );
    // 4. Excluded `!=2.8.0` and out-of-range `react@19.0.0` are rejected!
    assert!(idx.external_deps.verify("pyjwt", "2.8.0").is_err());
    assert!(idx.external_deps.verify("react", "19.0.0").is_err());
    assert!(idx.external_deps.verify("react", "18.1.0").is_err());

    // 5. Bug V5: path-filtered `ProjectIndex` scopes `scope_count` and `reference_count` to focused file
    let focused_idx = ProjectIndex::build(
        root,
        &[std::path::PathBuf::from("src/target/emit.rs")],
        &cfg,
    )
    .unwrap();
    let focused_rep = validate_project(&focused_idx, &cfg, false);
    assert_eq!(focused_rep.scope_count, 1);
    assert_eq!(focused_rep.reference_count, 0);
}

#[test]
fn top_roots_ext_implements_cycle_hidden_dirs_ts_go_consts_and_hash_local_issues() {
    use meta_lang::graph::{NavDirection, build_graph_data};
    use std::process::Command;

    let tmp = TempDir::new().unwrap();
    let root = tmp.path();

    // 1. External deps + `@implements` cycle: `compute_top_roots` must not terminate early
    // when `"ext:*"` nodes inflate `reachable.len() >= index.scopes.len()`.
    fs::write(
        root.join("package.json"),
        r#"{ "dependencies": { "ky": "^1.7.0", "zod": "^3.23.0" } }"#,
    )
    .unwrap();
    fs::create_dir_all(root.join("src")).unwrap();
    fs::write(
        root.join("src/constants.ts"),
        r#"export const kyOptionKeys = {
    retry: true,
    timeout: true,
} as const;

export const beforeRetryOptionKeys = ['timeout', 'headers'] as const;

export enum RetryPhase {
    Fetch = 'fetch',
    Body = 'body',
}

// @scope core.leaf
// @hash pending
// Leaf helper invoked by app.entry.
export function runLeaf(): number {
    return 42;
}

// @scope app.entry
// @hash pending
// @ref default ky@1.7.2
// @ref default zod@3.23.8
export function entryPoint(): number {
    return runLeaf();
}
"#,
    )
    .unwrap();
    fs::write(
        root.join("src/table.go"),
        r#"package routing

var reverseMethodMap = map[int]string{
    1: "GET",
}

const MaxSegments = 16
"#,
    )
    .unwrap();
    fs::write(
        root.join("DESIGN.md"),
        r#"<!-- @scope.begin spec.alpha kind=spec -->
<!-- @hash pending -->
<!-- @implements spec.beta pending -->
Alpha spec in cyclic realization pair.
<!-- @scope.end -->

<!-- @scope.begin spec.beta kind=spec -->
<!-- @hash pending -->
<!-- @implements spec.alpha pending -->
Beta spec in cyclic realization pair.
<!-- @scope.end -->
"#,
    )
    .unwrap();

    // 2. Hidden AI-agent harness directories (`.deja/`, `.codex/`) must be ignored by default
    fs::create_dir_all(root.join(".deja")).unwrap();
    fs::write(
        root.join(".deja/live_rules.jsonl"),
        "// @scope leaked.hidden\n// @hash pending\n// Should never be scanned.\n",
    )
    .unwrap();

    let cfg = MelaConfig::default();
    let idx = ProjectIndex::build(root, &[], &cfg).unwrap();
    assert!(
        !idx.scopes.contains_key("leaked.hidden"),
        "hidden harness dot-directories must be pruned by default"
    );
    assert_eq!(idx.scopes.len(), 4);

    // Verify TS top-level `const` / `enum` and Go package-level `var` / `const` symbols are indexed
    let sym_names: Vec<(&str, &str, bool)> = idx
        .symbols
        .iter()
        .map(|s| (s.name.as_str(), s.kind.as_str(), s.is_public))
        .collect();
    assert!(
        sym_names.contains(&("kyOptionKeys", "const", true)),
        "expected exported TS const symbol, got: {sym_names:?}"
    );
    assert!(
        sym_names.contains(&("beforeRetryOptionKeys", "const", true)),
        "expected exported TS array const symbol, got: {sym_names:?}"
    );
    assert!(
        sym_names.contains(&("RetryPhase", "enum", true)),
        "expected exported TS enum symbol, got: {sym_names:?}"
    );
    assert!(
        sym_names.contains(&("reverseMethodMap", "const", false)),
        "expected Go package var symbol, got: {sym_names:?}"
    );
    assert!(
        sym_names.contains(&("MaxSegments", "const", true)),
        "expected Go exported const symbol, got: {sym_names:?}"
    );

    // Verify `build_graph_data` anchors the `spec.alpha <-> spec.beta` cycle despite 2 `ext:*` nodes
    let graph = build_graph_data(&idx, &cfg, None, 10, NavDirection::Down);
    let node_ids: Vec<&str> = graph.nodes.iter().map(|n| n.id.as_str()).collect();
    assert!(
        node_ids.contains(&"spec.alpha") && node_ids.contains(&"spec.beta"),
        "expected @implements cycle nodes to remain reachable in graph: {node_ids:?}"
    );

    // 3. Verify `mela search` finds TS `const` declarations & `mela hash --write` surfaces local issues
    let mela_bin = env!("CARGO_BIN_EXE_mela");
    let search_out = Command::new(mela_bin)
        .args([
            "--root",
            root.to_str().unwrap(),
            "search",
            "kyOptionKeys|beforeRetryOptionKeys|reverseMethodMap",
        ])
        .output()
        .unwrap();
    assert!(search_out.status.success());
    let search_stdout = String::from_utf8_lossy(&search_out.stdout);
    assert!(
        search_stdout.contains("[const] kyOptionKeys @ src/constants.ts:1-4")
            && search_stdout.contains("[const] beforeRetryOptionKeys @ src/constants.ts:6-6")
            && search_stdout.contains("[const] reverseMethodMap @ src/table.go:3-5"),
        "expected exact const/var symbol spans in mela search: {search_stdout}"
    );

    let hash_out = Command::new(mela_bin)
        .args(["--root", root.to_str().unwrap(), "hash", "--write"])
        .output()
        .unwrap();
    assert!(hash_out.status.success());
    let hash_stdout = String::from_utf8_lossy(&hash_out.stdout);
    assert!(
        hash_stdout.contains("EmptyScopeIntent")
            && hash_stdout.contains("UnreferencedCall")
            && hash_stdout.contains("core.leaf")
            && hash_stdout.contains("scope-local issue(s) reported above"),
        "expected `mela hash --write` to surface EmptyScopeIntent + UnreferencedCall preflight hints: {hash_stdout}"
    );
}

#[test]
fn go_native_onboarding_binary_generated_tests_subpackages_and_receiver_calls() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();

    fs::write(
        root.join("go.mod"),
        "module example.com/mygopia\n\ngo 1.27.4\n\nrequire (\n\tgithub.com/egoist/mygo v0.9.1\n)\n",
    )
    .unwrap();

    // 1. Binary assets (.png + unknown extension containing NUL bytes) must not pollute scanned_files
    fs::create_dir_all(root.join("assets")).unwrap();
    fs::write(root.join("assets/icon.png"), b"\x89PNG\r\n\x1a\n\x00\x00").unwrap();
    fs::write(root.join("assets/blob.custombin"), b"HDR\x00BINARY").unwrap();

    // 2. Generated file (`// Code generated ... DO NOT EDIT.`) must be auto-ignored
    fs::create_dir_all(root.join("locales")).unwrap();
    fs::write(
        root.join("locales/catalog_gen.go"),
        "// Code generated by mygo i18n. DO NOT EDIT.\npackage locales\n\nfunc GeneratedCatalog() string { return \"ok\" }\n",
    )
    .unwrap();

    // 3. Go packages with methods, camelCase owners, prefix qualifiers, and *_test.go files
    fs::create_dir_all(root.join("internal/kopia")).unwrap();
    fs::create_dir_all(root.join("internal/index")).unwrap();
    fs::create_dir_all(root.join("internal/app")).unwrap();

    fs::write(
        root.join("internal/kopia/client.go"),
        r#"// @scope.file kopia.client
// @hash pending
// Kopia HTTP API client.
package kopia

type Client struct{}

func (c *Client) Status() string {
	return "connected"
}
"#,
    )
    .unwrap();

    fs::write(
        root.join("internal/kopia/runner.go"),
        r#"// @scope.file kopia.runner
// @hash pending
// Kopia server subprocess runner.
package kopia

type ServerRunner struct{}

func (r *ServerRunner) Start() error {
	return nil
}
"#,
    )
    .unwrap();

    fs::write(
        root.join("internal/kopia/manager.go"),
        r#"// @scope.file kopia.manager
// @hash pending
// Multi-repo lifecycle manager calling Client, ServerRunner, and constructor receiver method.
package kopia

type Manager struct {
	runner *ServerRunner
}

func NewManager() *Manager {
	m := &Manager{runner: &ServerRunner{}}
	m.pollLoop()
	return m
}

func (m *Manager) Refresh(cli *Client) string {
	_ = m.runner.Start()
	return cli.Status()
}
"#,
    )
    .unwrap();

    fs::write(
        root.join("internal/kopia/worker.go"),
        r#"// @scope.file kopia.worker
// @hash pending
// Background polling loop for Manager.
package kopia

func (m *Manager) pollLoop() {}
"#,
    )
    .unwrap();

    fs::write(
        root.join("internal/index/index.go"),
        r#"// @scope.file index.engine
// @hash pending
// Snapshot DAG index engine.
package index

type Engine struct{}

func (e *Engine) IndexRepo() error {
	return nil
}
"#,
    )
    .unwrap();

    fs::write(
        root.join("internal/index/index_test.go"),
        r#"package index

import "testing"

func TestEngine(t *testing.T) {
	e := &Engine{}
	_ = e.IndexRepo()
}
"#,
    )
    .unwrap();

    fs::write(
        root.join("internal/app/app.go"),
        r#"// @scope.file app.core
// @hash pending
// @ref default github.com/egoist/mygo/ui@0.9.1
// @ref default mygo@0.9.1
// @ref default go@1.27
// Desktop UI controller calling index.Engine via `a.indexer.IndexRepo()`.
package app

import "example.com/mygopia/internal/index"

type App struct {
	indexer *index.Engine
}

func (a *App) RunIndex() error {
	return a.indexer.IndexRepo()
}
"#,
    )
    .unwrap();

    let mut cfg = MelaConfig::default();
    cfg.scope.require_fn_scope = RequireFnScope::Public;
    write_all_scope_hashes(root, &cfg);

    let idx = ProjectIndex::build_for_query(root, &[], &cfg, true).unwrap();
    // Binary files must not be counted in scanned_files or scanned_by_ext
    assert!(!idx.scanned_by_ext.contains_key("png"));
    assert!(!idx.scanned_by_ext.contains_key("custombin"));
    // Generated file must be recorded in ignored_files
    assert!(
        idx.ignored_files
            .iter()
            .any(|f| f == "locales/catalog_gen.go"),
        "expected generated file to be auto-ignored, got: {:?}",
        idx.ignored_files
    );
    // Go *_test.go symbols must have is_public == false
    let test_sym = idx
        .symbols
        .iter()
        .find(|s| s.name == "TestEngine")
        .expect("expected TestEngine symbol");
    assert!(
        !test_sym.is_public,
        "Go Test* functions in *_test.go must not be marked public"
    );

    let rep = validate_project(&idx, &cfg, false);
    let codes: Vec<DiagnosticCode> = rep.diagnostics.iter().map(|d| d.code).collect();
    assert!(
        !rep.diagnostics.iter().any(|d| {
            d.code == DiagnosticCode::MissingFnScope
                && matches!(
                    d.file.as_deref(),
                    Some("locales/catalog_gen.go") | Some("internal/index/index_test.go")
                )
        }),
        "generated files and *_test.go must not trigger MissingFnScope: {:?}",
        rep.diagnostics
    );
    assert!(
        !codes.contains(&DiagnosticCode::ExternalDepMismatch)
            && !codes.contains(&DiagnosticCode::ExternalDepUnverified),
        "Go subpackage and short-name @ref entries must verify against go.mod: {:?}",
        rep.diagnostics
    );

    // Verify all 4 Go call patterns (cli.Status, m.runner.Start, m.pollLoop, a.indexer.IndexRepo) are detected as UnreferencedCall when @ref is omitted
    let unref_msgs: Vec<&str> = rep
        .diagnostics
        .iter()
        .filter(|d| d.code == DiagnosticCode::UnreferencedCall)
        .map(|d| d.message.as_str())
        .collect();
    assert!(
        unref_msgs.iter().any(|m| m.contains("kopia.client"))
            && unref_msgs.iter().any(|m| m.contains("kopia.runner"))
            && unref_msgs.iter().any(|m| m.contains("kopia.worker"))
            && unref_msgs.iter().any(|m| m.contains("index.engine")),
        "expected UnreferencedCall for kopia.client, kopia.runner, kopia.worker, and index.engine, got: {unref_msgs:?}"
    );
}
