use std::fs;
use tempfile::TempDir;

use meta_lang::config::{MelaConfig, RequireFnScope};
use meta_lang::graph::{
    GraphExpand, NavDirection, build_context_view, build_graph_data, build_inspect_view,
};
use meta_lang::hash::rewrite_scope_hashes_in_source;
use meta_lang::index::ProjectIndex;
use meta_lang::model::DiagnosticCode;
use meta_lang::render::mermaid::{format_dot, format_markdown_atlas, format_mermaid};
use meta_lang::render::text::format_graph_text;
use meta_lang::validator::validate_project;

fn write_all_scope_hashes(root: &std::path::Path, cfg: &MelaConfig) {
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
fn end_to_end_chain_propagation_without_cascade() {
    // Tests Section 5.5: A -> B -> C
    // 1. C changes -> B's ref to C becomes stale, A's ref to B stays valid.
    // 2. B updates ONLY its Reference Hash to C -> B's own ScopeHash does NOT change, so A stays valid!
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();
    let cfg = MelaConfig::default();

    fs::write(
        root.join("c.py"),
        r#"# @scope c.compute
# Low-level checksum helper.
def compute(data: str) -> int:
    return len(data)
"#,
    )
    .unwrap();

    write_all_scope_hashes(root, &cfg);
    let idx1 = ProjectIndex::build(root, &[], &cfg).unwrap();
    let c_hash_v1 = idx1.scopes["c.compute"].computed_hash.clone();

    fs::write(
        root.join("b.py"),
        format!(
            r#"# @scope b.process
# Transform payload and verify checksum.
def process(payload: str) -> int:
    # @ref default c.compute {c_hash_v1}
    return compute(payload)
"#
        ),
    )
    .unwrap();

    write_all_scope_hashes(root, &cfg);
    let idx2 = ProjectIndex::build(root, &[], &cfg).unwrap();
    let b_hash_v1 = idx2.scopes["b.process"].computed_hash.clone();

    fs::write(
        root.join("a.py"),
        format!(
            r#"# @scope a.handler
# Entry-point request handler.
def handler(req: str) -> int:
    # @ref b.process {b_hash_v1}
    # Delegate payload validation to processing layer.
    return process(req)
"#
        ),
    )
    .unwrap();

    write_all_scope_hashes(root, &cfg);
    let idx3 = ProjectIndex::build(root, &[], &cfg).unwrap();
    let rep_clean = validate_project(&idx3, &cfg, false);
    assert!(
        rep_clean.valid,
        "initial A->B->C should be valid: {rep_clean:?}"
    );

    // Modify C's implementation and update C's own ScopeHash
    fs::write(
        root.join("c.py"),
        r#"# @scope c.compute
# Low-level checksum helper using weighted sum.
def compute(data: str) -> int:
    return sum(ord(ch) for ch in data)
"#,
    )
    .unwrap();
    write_all_scope_hashes(root, &cfg);

    let idx4 = ProjectIndex::build(root, &[], &cfg).unwrap();
    let c_hash_v2 = idx4.scopes["c.compute"].computed_hash.clone();
    assert_ne!(c_hash_v1, c_hash_v2);

    let rep_stale = validate_project(&idx4, &cfg, false);
    assert!(!rep_stale.valid);
    assert_eq!(rep_stale.error_count, 1);
    assert_eq!(rep_stale.diagnostics[0].code, DiagnosticCode::RefHashStale);
    assert_eq!(
        rep_stale.diagnostics[0].scope_id.as_deref(),
        Some("b.process")
    );

    // AI updates ONLY the Reference Hash in B (from c_hash_v1 -> c_hash_v2), without touching B's code/intent
    let b_src = fs::read_to_string(root.join("b.py")).unwrap();
    fs::write(root.join("b.py"), b_src.replace(&c_hash_v1, &c_hash_v2)).unwrap();

    let idx5 = ProjectIndex::build(root, &[], &cfg).unwrap();
    assert_eq!(
        idx5.scopes["b.process"].computed_hash, b_hash_v1,
        "B's ScopeHash must NOT change when only its Reference Hash to C changed"
    );
    let rep_converged = validate_project(&idx5, &cfg, false);
    assert!(
        rep_converged.valid,
        "Project must be completely valid without touching A: {rep_converged:?}"
    );
}

#[test]
fn cyclic_dependencies_converge_and_form_scc() {
    // Tests Section 5.6 & 7.4: Mutual recursion A <-> B
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();
    let cfg = MelaConfig::default();

    fs::write(
        root.join("cycle.rs"),
        r#"// @scope cycle.ping
// Mutual recursion step ping.
pub fn ping(n: u32) -> u32 {
    if n == 0 { return 0; }
    // @ref default cycle.pong <reference>
    pong(n - 1)
}

// @scope cycle.pong
// Mutual recursion step pong.
pub fn pong(n: u32) -> u32 {
    if n == 0 { return 1; }
    // @ref default cycle.ping <reference>
    ping(n - 1)
}
"#,
    )
    .unwrap();

    write_all_scope_hashes(root, &cfg);
    let idx1 = ProjectIndex::build(root, &[], &cfg).unwrap();
    let h_ping = idx1.scopes["cycle.ping"].computed_hash.clone();
    let h_pong = idx1.scopes["cycle.pong"].computed_hash.clone();

    // Fill in each other's Reference Hashes
    let src = fs::read_to_string(root.join("cycle.rs")).unwrap();
    let filled = src
        .replacen("<reference>", &h_pong, 1)
        .replacen("<reference>", &h_ping, 1);
    fs::write(root.join("cycle.rs"), filled).unwrap();

    let idx2 = ProjectIndex::build(root, &[], &cfg).unwrap();
    let report = validate_project(&idx2, &cfg, false);
    assert!(
        report.valid,
        "mutual recursion must converge cleanly: {report:?}"
    );

    let graph = build_graph_data(&idx2, &cfg, None, 4, NavDirection::Both);
    assert_eq!(graph.scc_groups.len(), 1);
    assert_eq!(
        graph.scc_groups[0].members,
        vec!["cycle.ping".to_string(), "cycle.pong".to_string()]
    );

    let mmd = format_mermaid(&graph);
    assert!(mmd.contains("cycle.ping"));
    assert!(mmd.contains("SCC"));
    let dot = format_dot(&graph);
    assert!(dot.contains("cycle.ping"));
    assert!(dot.contains("SCC"));
    let atlas = format_markdown_atlas(&graph);
    assert!(atlas.contains("```mermaid"));
    assert!(atlas.contains("SCC #"));
}

#[test]
fn detects_unreferenced_ast_calls_and_external_dep_mismatch() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();
    let mut cfg = MelaConfig::default();
    cfg.scope.require_fn_scope = RequireFnScope::Public;

    fs::write(root.join("requirements.txt"), "pyjwt==2.9.0\n").unwrap();
    fs::write(
        root.join("app.py"),
        r#"# @scope auth.verify
# Verify JWT signature.
def verify(tok: str) -> bool:
    # @ref default pyjwt@1.0.0
    return len(tok) > 0

# @scope api.endpoint
# Public endpoint calling verify without @ref.
def endpoint(tok: str) -> bool:
    return verify(tok)

def missing_scope_public_fn():
    return 42
"#,
    )
    .unwrap();

    write_all_scope_hashes(root, &cfg);
    let idx = ProjectIndex::build(root, &[], &cfg).unwrap();
    let rep = validate_project(&idx, &cfg, false);

    assert!(!rep.valid);
    assert!(
        rep.diagnostics
            .iter()
            .any(|d| d.code == DiagnosticCode::UnreferencedCall),
        "expected UnreferencedCall diagnostic: {rep:?}"
    );
    assert!(
        rep.diagnostics
            .iter()
            .any(|d| d.code == DiagnosticCode::ExternalDepMismatch),
        "expected ExternalDepMismatch for pyjwt@1.0.0 vs 2.9.0: {rep:?}"
    );
    assert!(
        rep.diagnostics
            .iter()
            .any(|d| d.code == DiagnosticCode::MissingFnScope),
        "expected MissingFnScope for unannotated public function: {rep:?}"
    );
}

#[test]
fn markdown_spec_and_context_navigation_work_bidirectionally() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();
    let cfg = MelaConfig::default();

    fs::write(
        root.join("DESIGN.md"),
        r#"<!-- @scope.begin spec.storage kind=spec -->
## Storage Durability Specification
All writes must be persisted atomically via temp-file rename.
<!-- @scope.end -->
"#,
    )
    .unwrap();

    write_all_scope_hashes(root, &cfg);
    let idx1 = ProjectIndex::build(root, &[], &cfg).unwrap();
    let spec_hash = idx1.scopes["spec.storage"].computed_hash.clone();

    fs::write(
        root.join("store.go"),
        format!(
            r#"package store

// @scope storage.write
// @implements spec.storage {spec_hash}
// Write bytes to temp file and rename atomically.
func WriteAtomic(path string, data []byte) error {{
    return nil
}}
"#
        ),
    )
    .unwrap();

    write_all_scope_hashes(root, &cfg);
    let idx2 = ProjectIndex::build(root, &[], &cfg).unwrap();
    let rep = validate_project(&idx2, &cfg, false);
    assert!(rep.valid, "spec + Go implementation should pass: {rep:?}");

    // Top-down context from spec.storage reaches storage.write
    let ctx_down = build_context_view(&idx2, &cfg, Some("spec.storage"), 2, false, None);
    assert!(ctx_down.items.iter().any(|i| i.id == "storage.write"));

    // Reverse context from storage.write reaches spec.storage
    let ctx_up = build_context_view(&idx2, &cfg, Some("storage.write"), 2, true, None);
    assert!(ctx_up.items.iter().any(|i| i.id == "spec.storage"));

    // Inspect view
    let inspect = build_inspect_view(&idx2, "spec.storage").unwrap();
    assert_eq!(inspect.implemented_by, vec!["storage.write".to_string()]);
}

#[test]
fn zero_mode_and_token_budget_and_typescript_adapter() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();

    // 1. Test TypeScript adapter in auto mode
    let cfg_auto = MelaConfig::default();
    fs::write(
        root.join("client.ts"),
        r#"// @scope client.fetchUser
// Fetch user JSON from API endpoint.
export async function fetchUser(id: string): Promise<string> {
    return id;
}

// @scope client.renderProfile
// Render user profile view.
export async function renderProfile(id: string): Promise<string> {
    // @ref default client.fetchUser <reference>
    return await fetchUser(id);
}
"#,
    )
    .unwrap();

    write_all_scope_hashes(root, &cfg_auto);
    let idx1 = ProjectIndex::build(root, &[], &cfg_auto).unwrap();
    let fetch_hash = idx1.scopes["client.fetchUser"].computed_hash.clone();
    let ts_src = fs::read_to_string(root.join("client.ts")).unwrap();
    fs::write(
        root.join("client.ts"),
        ts_src.replace("<reference>", &fetch_hash),
    )
    .unwrap();

    let idx2 = ProjectIndex::build(root, &[], &cfg_auto).unwrap();
    assert!(validate_project(&idx2, &cfg_auto, false).valid);

    // 2. Test zero mode (`melao`) on an arbitrary SQL/Lua-style `--` comment file
    let cfg_zero = MelaConfig::load_from_root(root, true).unwrap();
    fs::write(
        root.join("schema.sql"),
        r#"-- @scope.begin db.users_table kind=schema
-- Core users table storing normalized account identities.
CREATE TABLE users (
    id TEXT PRIMARY KEY
);
-- @scope.end db.users_table
"#,
    )
    .unwrap();

    write_all_scope_hashes(root, &cfg_zero);
    let idx_zero = ProjectIndex::build(root, &[], &cfg_zero).unwrap();
    assert!(idx_zero.scopes.contains_key("db.users_table"));
    assert!(validate_project(&idx_zero, &cfg_zero, false).valid);

    // 3. Test strict token budget truncation on context query
    let ctx_tight = build_context_view(&idx_zero, &cfg_zero, None, 3, false, Some(60));
    assert!(!ctx_tight.items.is_empty());
    assert!(ctx_tight.omitted_scopes >= 1);
}

#[test]
fn example_auth_service_passes_validation() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("examples")
        .join("auth_service");
    let cfg = MelaConfig::load_from_root(&root, false).unwrap();
    let idx = ProjectIndex::build(&root, &[], &cfg).unwrap();
    assert!(
        idx.scopes.len() >= 5,
        "bundled examples/auth_service must discover its scopes even inside self-hosted repo, got {}",
        idx.scopes.len()
    );
    let rep = validate_project(&idx, &cfg, true);
    assert!(
        rep.valid,
        "bundled examples/auth_service must pass mela check --strict: {rep:?}"
    );
}

#[test]
fn literal_masking_ignores_tags_inside_raw_strings_docstrings_and_fences() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();

    fs::write(
        root.join("doc.md"),
        r#"<!-- @scope.begin spec.demo kind=spec -->
<!-- @hash pending -->
<!-- Demo spec verifying fenced blocks are ignored. -->

```python
# @scope fake.in_fence
# @ref missing.target sha256:0000000000000000
```

<!-- @scope.end spec.demo -->
"#,
    )
    .unwrap();

    fs::write(
        root.join("lib.rs"),
        r##"// @scope demo.template
// @hash pending
// Renders prompt template containing literal tag examples.
pub fn template() -> &'static str {
    r#"
    // @scope fake.inside_raw_string
    // @ref nonexistent.scope sha256:deadbeefdeadbeef
    "#
}
"##,
    )
    .unwrap();

    let cfg = MelaConfig::default();
    write_all_scope_hashes(root, &cfg);

    let idx = ProjectIndex::build(root, &[], &cfg).unwrap();
    assert_eq!(idx.scopes.len(), 2);
    assert!(!idx.scopes.contains_key("fake.in_fence"));
    assert!(!idx.scopes.contains_key("fake.inside_raw_string"));
    let rep = validate_project(&idx, &cfg, false);
    assert!(rep.valid, "literal masking failed: {rep:?}");
}

#[test]
fn grouped_header_refs_inline_reason_and_receiver_non_collision() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();

    fs::write(
        root.join("store.py"),
        r#"# @scope store.get
# @hash pending
# Fetch record from backing store by key.
def get(key: str) -> dict:
    return {"sub": key}
"#,
    )
    .unwrap();

    let cfg = MelaConfig::default();
    write_all_scope_hashes(root, &cfg);
    let idx0 = ProjectIndex::build(root, &[], &cfg).unwrap();
    let store_hash = idx0.scopes["store.get"].computed_hash.clone();

    // `claims.get("sub")` is a method call on local dict `claims`, NOT `store.get`!
    // Meanwhile `store.get` is declared as a grouped header `@ref` with `: <reason>`.
    fs::write(
        root.join("service.py"),
        format!(
            r#"import store

# @scope service.lookup
# @hash pending
# @ref store.get {store_hash} : Load raw record before extracting subject
# Resolve subject identifier from backing store.
def lookup(key: str) -> str:
    claims = store.get(key)
    return claims.get("sub", "")
"#
        ),
    )
    .unwrap();

    write_all_scope_hashes(root, &cfg);
    let idx1 = ProjectIndex::build(root, &[], &cfg).unwrap();
    let rep1 = validate_project(&idx1, &cfg, false);
    assert!(rep1.valid, "expected valid project: {rep1:?}");
    let caller_hash_before = idx1.scopes["service.lookup"].computed_hash.clone();

    // Updating only the reference hash token must NOT change `service.lookup`'s ScopeHash,
    // whereas changing the `: <reason>` rationale MUST change `service.lookup`'s ScopeHash!
    let fake_other_hash = "sha256:1111222233334444";
    let updated_ver = fs::read_to_string(root.join("service.py"))
        .unwrap()
        .replace(&store_hash, fake_other_hash);
    fs::write(root.join("service.py"), updated_ver).unwrap();
    let idx2 = ProjectIndex::build(root, &[], &cfg).unwrap();
    assert_eq!(
        idx2.scopes["service.lookup"].computed_hash, caller_hash_before,
        "changing only @ref hash token should not alter caller ScopeHash"
    );

    let updated_reason = fs::read_to_string(root.join("service.py"))
        .unwrap()
        .replace("Load raw record", "Fetch user profile record");
    fs::write(root.join("service.py"), updated_reason).unwrap();
    let idx3 = ProjectIndex::build(root, &[], &cfg).unwrap();
    assert_ne!(
        idx3.scopes["service.lookup"].computed_hash, caller_hash_before,
        "changing inline @ref rationale must alter caller ScopeHash"
    );
}

#[test]
fn melaignore_scope_ignore_and_custom_tag_prefix_work() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();

    fs::write(root.join(".melaignore"), "legacy/\n").unwrap();
    fs::create_dir_all(root.join("legacy")).unwrap();
    // Broken annotation inside ignored directory must be completely skipped
    fs::write(
        root.join("legacy/old.py"),
        "# @mela.scope broken\n# @mela.ref missing sha256:0000\ndef old(): pass\n",
    )
    .unwrap();

    fs::write(
        root.join("generated.py"),
        "# @mela.scope.ignore-file\ndef auto_gen():\n    return 1\n",
    )
    .unwrap();

    fs::write(
        root.join("core.py"),
        r#"# @mela.scope core.compute
# @mela.hash pending
# Compute canonical score.
def compute(x: int) -> int:
    return x * 2

# @mela.scope.ignore
def trivial_debug_helper(x: int) -> int:
    return x
"#,
    )
    .unwrap();

    let mut cfg = MelaConfig::default();
    cfg.annotation.tag_prefix = "@mela.".to_string();
    cfg.scope.require_fn_scope = meta_lang::config::RequireFnScope::Public;

    let idx0 = ProjectIndex::build(root, &[], &cfg).unwrap();
    let scopes_vec: Vec<_> = idx0.scopes.values().collect();
    let src = fs::read_to_string(root.join("core.py")).unwrap();
    let (rewritten, n) = meta_lang::hash::rewrite_scope_hashes_in_source_with_prefix(
        &src,
        &scopes_vec,
        &cfg.annotation.tag_prefix,
    );
    assert_eq!(n, 1);
    fs::write(root.join("core.py"), rewritten).unwrap();

    let idx1 = ProjectIndex::build(root, &[], &cfg).unwrap();
    assert_eq!(idx1.ignored_files, vec!["generated.py".to_string()]);
    let rep = validate_project(&idx1, &cfg, false);
    assert!(
        rep.valid,
        "expected valid custom-prefix & ignore project: {rep:?}"
    );
}

#[test]
fn stale_ref_snippets_zero_placeholder_and_include_pruning_work() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();

    fs::create_dir_all(root.join("pkg")).unwrap();
    fs::create_dir_all(root.join("untracked_huge")).unwrap();
    fs::write(
        root.join("untracked_huge/broken.py"),
        "# @scope broken\n# @ref missing sha256:1234\ndef x(): pass\n",
    )
    .unwrap();

    fs::write(
        root.join("pkg/lib.py"),
        r#"# @scope pkg.callee
# @hash sha256:0000000000000000
# Compute normalized value.
def callee(v: int) -> int:
    return v + 1

# @scope pkg.caller
# @hash pending
# @ref default pkg.callee sha256:deadbeefdeadbeef
# Forward normalized value.
def caller(v: int) -> int:
    return callee(v)
"#,
    )
    .unwrap();

    let mut cfg = MelaConfig::default();
    cfg.project.include = vec!["pkg/**/*.py".to_string()];

    // Before hash --write, `sha256:0000000000000000` is detected as ScopeHashMissing (placeholder)
    let idx0 = ProjectIndex::build(root, &[], &cfg).unwrap();
    assert_eq!(idx0.scanned_files, 1);
    let rep0 = validate_project(&idx0, &cfg, false);
    assert!(
        rep0.diagnostics
            .iter()
            .any(|d| d.code == DiagnosticCode::ScopeHashMissing)
    );

    write_all_scope_hashes(root, &cfg);
    let idx1 = ProjectIndex::build(root, &[], &cfg).unwrap();
    let rep1 = validate_project(&idx1, &cfg, false);
    assert!(!rep1.valid);
    // Exact source-line snippet for the stale `@ref` at pkg/lib.py:9 is included in CheckReport!
    let snip = rep1
        .snippets
        .get("pkg/lib.py:9")
        .expect("expected snippet at pkg/lib.py:9");
    assert!(snip.contains("@ref default pkg.callee sha256:deadbeefdeadbeef"));
}

#[test]
fn cli_search_supports_regex_alternation_and_untracked_symbols() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();

    fs::write(
        root.join("client.py"),
        r#"def _is_https_redirect(url: str, location: str) -> bool:
    return url.startswith("http://") and location.startswith("https://")

# @scope client.send
# @hash pending
# Dispatch request and handle HTTPS redirect upgrades.
def send(url: str, location: str) -> bool:
    return _is_https_redirect(url, location)
"#,
    )
    .unwrap();

    let cfg = MelaConfig::default();
    write_all_scope_hashes(root, &cfg);

    let bin = env!("CARGO_BIN_EXE_mela");
    let out = std::process::Command::new(bin)
        .args([
            "--root",
            root.to_str().unwrap(),
            "--color",
            "never",
            "search",
            r"def send\(|_is_https_redirect",
        ])
        .output()
        .unwrap();
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("client.send (fn) @ client.py:4-8"),
        "expected matched scope in search output: {stdout}"
    );
    assert!(
        stdout.contains("[fn] _is_https_redirect @ client.py:1-2"),
        "expected untracked AST symbol in search output: {stdout}"
    );
}

#[test]
fn decoupled_spec_versions_in_mela_config_validate_cleanly() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();

    fs::write(
        root.join("lib.py"),
        r#"# @scope core.add
# @hash pending
# Sum two integers without side effects.
def add(a: int, b: int) -> int:
    return a + b
"#,
    )
    .unwrap();

    let mut cfg = MelaConfig::default();
    assert_eq!(cfg.versions.annotation_spec, "0.1");
    assert_eq!(cfg.versions.data_spec, "0.1");
    write_all_scope_hashes(root, &cfg);

    let idx = ProjectIndex::build(root, &[], &cfg).unwrap();
    assert!(validate_project(&idx, &cfg, true).valid);

    // Future unsupported annotation_spec version raises UnsupportedSpecVersion
    cfg.versions.annotation_spec = "9.0".to_string();
    let rep = validate_project(&idx, &cfg, false);
    assert!(!rep.valid);
    assert!(
        rep.diagnostics
            .iter()
            .any(|d| d.code == DiagnosticCode::UnsupportedSpecVersion),
        "expected UnsupportedSpecVersion diagnostic: {rep:?}"
    );
}

#[test]
fn graph_expand_modes_render_intent_and_edge_rationales() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("examples")
        .join("auth_service");
    let cfg = MelaConfig::load_from_root(&root, false).unwrap();
    let idx = ProjectIndex::build(&root, &[], &cfg).unwrap();

    let mut graph = build_graph_data(&idx, &cfg, None, 4, NavDirection::Down);
    let compact = format_graph_text(&graph);
    assert!(compact.contains("Root:"));
    assert!(compact.contains("@ src/api.py:7-17"));
    assert!(!compact.contains("intent:"));

    graph.expand = GraphExpand::Summary;
    let summary = format_graph_text(&graph);
    assert!(summary.contains("expand=summary"));
    assert!(summary.contains("@ src/api.py:"));
    assert!(summary.contains("intent:"));
    assert!(summary.contains("reason:"));

    graph.expand = GraphExpand::Full;
    let full_mmd = format_mermaid(&graph);
    assert!(full_mmd.contains("src/api.py:"));
    let full_dot = format_dot(&graph);
    assert!(full_dot.contains("Enforce spec.auth"));
}
