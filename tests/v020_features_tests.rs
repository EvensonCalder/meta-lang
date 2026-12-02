// Integration and performance tests for v0.2.0 features:
// - `inspect --code` / `show` alias / `--with-deps` / `--with-callers` / `--max-lines`
// - `search --text` (`-t`, `-C`, `--limit`, `--any`, scoped + untracked enrichment)
// - `impact` (`git diff` working-tree, `--staged`, `--base`, `--code`, `--relative` subdir root)
// - Whole-repo scanning `status` note & progressive full-coverage EN/ZH prompts
// - Multi-hundred-file scaling & latency regression checks

use std::fs;
use std::path::Path;
use std::process::{Command, Output};
use std::time::Instant;

use tempfile::TempDir;

const MELA: &str = env!("CARGO_BIN_EXE_mela");
const MELAO: &str = env!("CARGO_BIN_EXE_melao");

fn run(bin: &str, root: &Path, args: &[&str]) -> Output {
    Command::new(bin)
        .arg("--root")
        .arg(root)
        .env("NO_COLOR", "1")
        .args(args)
        .output()
        .expect("run mela/melao binary")
}

fn stdout(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

fn git(dir: &Path, args: &[&str]) {
    let out = Command::new("git")
        .current_dir(dir)
        .args(args)
        .output()
        .expect("run git");
    assert!(
        out.status.success(),
        "git {:?} failed:\nstdout: {}\nstderr: {}",
        args,
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}

fn init_git_repo(dir: &Path) {
    git(dir, &["init", "-q"]);
    git(dir, &["config", "user.email", "test@meta-lang.dev"]);
    git(dir, &["config", "user.name", "Meta-lang Test"]);
}

/// Build a small polyglot workspace with specs, a 3-hop call chain, untracked symbols, CSS, and `.melaignore`.
fn build_demo_workspace(root: &Path) {
    fs::create_dir_all(root.join("src")).unwrap();
    fs::create_dir_all(root.join("generated")).unwrap();

    fs::write(root.join(".melaignore"), "generated/\n").unwrap();

    fs::write(
        root.join("DESIGN.md"),
        r#"<!-- @scope.begin spec.auth kind=spec -->
<!-- @hash pending -->
Tokens must be verified with constant-time signature checks before any user read.
<!-- @scope.end -->
"#,
    )
    .unwrap();

    fs::write(
        root.join("src/auth.ts"),
        r#"// @scope auth.verify
// @hash pending
// @implements spec.auth pending
// Verify session token signature and return subject id.
export function verifyToken(raw: string): string {
    const marker = "HMAC_SHA256_SIG";
    if (!raw.startsWith("tok_")) {
        throw new Error("invalid token");
    }
    return `${marker}:${raw.slice(4)}`;
}
"#,
    )
    .unwrap();

    fs::write(
        root.join("src/api.ts"),
        r#"import { verifyToken } from "./auth";

// @scope api.profile
// @hash pending
// @ref auth.verify pending : Authenticate caller before loading profile
// Load caller profile after authenticating token.
export function getProfile(raw: string): { id: string; tag: string } {
    const sub = verifyToken(raw);
    return { id: sub, tag: "PROFILE_VIEW" };
}
"#,
    )
    .unwrap();

    fs::write(
        root.join("src/ui.ts"),
        r#"import { getProfile } from "./api";

// @scope ui.header
// @hash pending
// @ref api.profile pending : Display signed-in user badge
// Render top navigation bar badge for the active user.
export function renderHeader(raw: string): string {
    const profile = getProfile(raw);
    return `Header(${profile.id})`;
}

export function untrackedHelper(x: number): number {
    const needle = "HMAC_SHA256_SIG";
    return x + needle.length;
}
"#,
    )
    .unwrap();

    fs::write(
        root.join("src/styles.css"),
        r#".chat-scroll {
    /* HMAC_SHA256_SIG style marker */
    overflow-anchor: none;
}
"#,
    )
    .unwrap();

    fs::write(
        root.join("generated/noisy.ts"),
        "export const IGNORED = 'HMAC_SHA256_SIG';\n",
    )
    .unwrap();

    // Sync hashes and update pending refs cleanly
    let hash_out = run(MELA, root, &["hash", "--write"]);
    assert!(hash_out.status.success(), "{}", stderr(&hash_out));

    // Read computed hashes via JSON inspect and plug them into @implements / @ref
    let spec_json: serde_json::Value = serde_json::from_str(&stdout(&run(
        MELA,
        root,
        &["inspect", "spec.auth", "--format", "json"],
    )))
    .unwrap();
    let spec_hash = spec_json["scope"]["computed_hash"]
        .as_str()
        .unwrap()
        .to_string();

    let auth_src = fs::read_to_string(root.join("src/auth.ts"))
        .unwrap()
        .replace(
            "@implements spec.auth pending",
            &format!("@implements spec.auth {spec_hash}"),
        );
    fs::write(root.join("src/auth.ts"), auth_src).unwrap();

    let auth_json: serde_json::Value = serde_json::from_str(&stdout(&run(
        MELA,
        root,
        &["inspect", "auth.verify", "--format", "json"],
    )))
    .unwrap();
    let auth_hash = auth_json["scope"]["computed_hash"]
        .as_str()
        .unwrap()
        .to_string();

    let api_src = fs::read_to_string(root.join("src/api.ts"))
        .unwrap()
        .replace(
            "@ref auth.verify pending",
            &format!("@ref auth.verify {auth_hash}"),
        );
    fs::write(root.join("src/api.ts"), api_src).unwrap();

    let api_json: serde_json::Value = serde_json::from_str(&stdout(&run(
        MELA,
        root,
        &["inspect", "api.profile", "--format", "json"],
    )))
    .unwrap();
    let api_hash = api_json["scope"]["computed_hash"]
        .as_str()
        .unwrap()
        .to_string();

    let ui_src = fs::read_to_string(root.join("src/ui.ts")).unwrap().replace(
        "@ref api.profile pending",
        &format!("@ref api.profile {api_hash}"),
    );
    fs::write(root.join("src/ui.ts"), ui_src).unwrap();

    let check_out = run(MELA, root, &["check", "--strict"]);
    assert!(
        check_out.status.success(),
        "demo workspace should pass strict check:\n{}\n{}",
        stdout(&check_out),
        stderr(&check_out)
    );
}

#[test]
fn inspect_code_optional_flags_show_alias_and_json() {
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    build_demo_workspace(root);

    // 1. Default inspect omits Source Code (preserves compact coordinates mode)
    let compact = run(MELA, root, &["inspect", "api.profile"]);
    assert!(compact.status.success(), "{}", stderr(&compact));
    let compact_text = stdout(&compact);
    assert!(
        compact_text.contains("Scope:") && compact_text.contains("api.profile"),
        "{compact_text}"
    );
    assert!(
        !compact_text.contains("Source Code"),
        "default inspect must stay compact without --code:\n{compact_text}"
    );
    assert!(!compact_text.contains("Dependency Details"));
    assert!(!compact_text.contains("Caller Context"));

    // 2. `show` alias + `--code` outputs line-numbered source code
    let with_code = run(MELA, root, &["show", "api.profile", "--code"]);
    assert!(with_code.status.success(), "{}", stderr(&with_code));
    let code_text = stdout(&with_code);
    assert!(code_text.contains("Source Code"), "{code_text}");
    assert!(
        code_text.contains("export function getProfile"),
        "{code_text}"
    );
    assert!(code_text.contains("PROFILE_VIEW"), "{code_text}");

    // 3. `--max-lines` truncates cleanly with hint; `--max-lines 0` returns full scope
    let trunc = run(
        MELA,
        root,
        &["inspect", "auth.verify", "--code", "--max-lines", "2"],
    );
    assert!(trunc.status.success(), "{}", stderr(&trunc));
    let trunc_text = stdout(&trunc);
    assert!(
        trunc_text.contains("more line(s) truncated; pass `--max-lines 0`"),
        "expected truncation hint:\n{trunc_text}"
    );

    let full = run(
        MELA,
        root,
        &["inspect", "auth.verify", "--code", "--max-lines", "0"],
    );
    assert!(full.status.success(), "{}", stderr(&full));
    let full_text = stdout(&full);
    assert!(!full_text.contains("more line(s) truncated"), "{full_text}");
    assert!(
        full_text.contains("return `${marker}:${raw.slice(4)}`;"),
        "{full_text}"
    );

    // 4. `--with-deps --with-callers` without `--code` prints intents without source snippets
    let rels_only = run(
        MELA,
        root,
        &["inspect", "api.profile", "--with-deps", "--with-callers"],
    );
    assert!(rels_only.status.success(), "{}", stderr(&rels_only));
    let rels_text = stdout(&rels_only);
    assert!(rels_text.contains("Dependency Details (1):"), "{rels_text}");
    assert!(rels_text.contains("auth.verify"), "{rels_text}");
    assert!(rels_text.contains("Caller Context (1):"), "{rels_text}");
    assert!(rels_text.contains("ui.header"), "{rels_text}");
    assert!(
        !rels_text.contains("export function verifyToken"),
        "should not emit dep source code when --code is omitted:\n{rels_text}"
    );

    // 5. `--code --with-deps --with-callers` includes dependency & caller snippets in text AND JSON
    let rich = run(
        MELA,
        root,
        &[
            "inspect",
            "api.profile",
            "--code",
            "--with-deps",
            "--with-callers",
        ],
    );
    assert!(rich.status.success(), "{}", stderr(&rich));
    let rich_text = stdout(&rich);
    assert!(
        rich_text.contains("export function verifyToken"),
        "{rich_text}"
    );
    assert!(rich_text.contains("@ref api.profile"), "{rich_text}");

    let rich_json_out = run(
        MELA,
        root,
        &[
            "inspect",
            "api.profile",
            "--code",
            "--with-deps",
            "--with-callers",
            "--format",
            "json",
        ],
    );
    assert!(rich_json_out.status.success(), "{}", stderr(&rich_json_out));
    let j: serde_json::Value = serde_json::from_str(&stdout(&rich_json_out)).unwrap();
    assert!(j["code"]["lines"].as_array().unwrap().len() >= 4);
    assert_eq!(j["dep_details"][0]["id"], "auth.verify");
    assert!(j["dep_details"][0]["code"]["lines"].is_array());
    assert_eq!(j["caller_details"][0]["id"], "ui.header");
    assert!(j["caller_details"][0]["code"]["lines"].is_array());

    // Compact JSON must omit optional code/dep_details/caller_details keys
    let compact_json_out = run(MELA, root, &["inspect", "api.profile", "--format", "json"]);
    let cj: serde_json::Value = serde_json::from_str(&stdout(&compact_json_out)).unwrap();
    assert!(cj.get("code").is_none());
    assert!(cj.get("dep_details").is_none());
    assert!(cj.get("caller_details").is_none());

    // 6. Verify `melao` parity for `show --code --with-deps --with-callers`
    let melao_out = run(
        MELAO,
        root,
        &[
            "show",
            "api.profile",
            "--code",
            "--with-deps",
            "--with-callers",
        ],
    );
    assert!(melao_out.status.success(), "{}", stderr(&melao_out));
    let melao_text = stdout(&melao_out);
    assert!(melao_text.contains("Source Code"), "{melao_text}");
    assert!(
        melao_text.contains("Dependency Details (1):"),
        "{melao_text}"
    );
    assert!(melao_text.contains("Caller Context (1):"), "{melao_text}");
}

#[test]
fn search_text_enriches_scoped_and_untracked_matches_and_respects_ignore() {
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    build_demo_workspace(root);

    // Full-text search for `HMAC_SHA256_SIG` hits:
    // - src/auth.ts (inside scoped `auth.verify`, implements `spec.auth`, used by `api.profile`)
    // - src/ui.ts (inside untracked fn `untrackedHelper`)
    // - src/styles.css (untracked non-AST file)
    // - MUST NOT hit generated/noisy.ts (excluded by `.melaignore`)
    let out = run(MELA, root, &["search", "-t", "HMAC_SHA256_SIG"]);
    assert!(out.status.success(), "{}", stderr(&out));
    let text = stdout(&out);
    assert!(text.contains("src/auth.ts:"), "{text}");
    assert!(text.contains("scope: auth.verify"), "{text}");
    assert!(text.contains("implements: spec.auth"), "{text}");
    assert!(text.contains("used by: api.profile"), "{text}");
    assert!(text.contains("src/ui.ts:"), "{text}");
    assert!(text.contains("[untracked]"), "{text}");
    assert!(text.contains("untrackedHelper"), "{text}");
    assert!(text.contains("src/styles.css:"), "{text}");
    assert!(
        !text.contains("generated/noisy.ts"),
        ".melaignore must exclude generated/noisy.ts:\n{text}"
    );

    // Context lines (`-C 1`) render marked match line and surrounding lines
    let ctx_out = run(MELA, root, &["search", "--text", "-C", "1", "PROFILE_VIEW"]);
    assert!(ctx_out.status.success(), "{}", stderr(&ctx_out));
    let ctx_text = stdout(&ctx_out);
    assert!(
        ctx_text.contains("> "),
        "expected `>` marker for match line:\n{ctx_text}"
    );
    assert!(
        ctx_text.contains("const sub = verifyToken(raw);"),
        "{ctx_text}"
    );
    assert!(ctx_text.contains("calls: auth.verify"), "{ctx_text}");

    // `--limit 1` + JSON output verifies `total_matches` vs `shown`
    let lim_out = run(
        MELA,
        root,
        &[
            "search",
            "--text",
            "HMAC_SHA256_SIG",
            "--limit",
            "1",
            "--format",
            "json",
        ],
    );
    assert!(lim_out.status.success(), "{}", stderr(&lim_out));
    let j: serde_json::Value = serde_json::from_str(&stdout(&lim_out)).unwrap();
    assert_eq!(
        j["total_matches"], 3,
        "expected 3 matches across auth.ts/ui.ts/styles.css: {j}"
    );
    assert_eq!(j["shown"], 1);
    assert_eq!(j["hits"].as_array().unwrap().len(), 1);
    assert_eq!(j["hits"][0]["scope_id"], "auth.verify");
    assert_eq!(j["hits"][0]["implements"][0], "spec.auth");

    // Multi-term AND vs `--any` OR
    let and_out = run(MELA, root, &["search", "--text", "verifyToken", "raw"]);
    assert!(and_out.status.success());
    assert!(stdout(&and_out).contains("src/api.ts:"));

    let or_out = run(
        MELA,
        root,
        &[
            "search",
            "--text",
            "--any",
            "PROFILE_VIEW",
            "overflow-anchor",
        ],
    );
    assert!(or_out.status.success());
    let or_text = stdout(&or_out);
    assert!(or_text.contains("src/api.ts:"), "{or_text}");
    assert!(or_text.contains("src/styles.css:"), "{or_text}");

    // `melao` parity
    let melao_out = run(MELAO, root, &["search", "--text", "HMAC_SHA256_SIG"]);
    assert!(melao_out.status.success(), "{}", stderr(&melao_out));
    let melao_text = stdout(&melao_out);
    assert!(melao_text.contains("scope: auth.verify"), "{melao_text}");
    assert!(melao_text.contains("src/styles.css:"), "{melao_text}");
}

#[test]
fn impact_maps_git_diff_staged_base_untracked_and_subdirectory_root() {
    let dir = TempDir::new().unwrap();
    let repo_root = dir.path();
    init_git_repo(repo_root);

    // Put the project inside a subdirectory `apps/demo` to also verify `--relative` git diff handling!
    let proj_root = repo_root.join("apps/demo");
    fs::create_dir_all(&proj_root).unwrap();
    build_demo_workspace(&proj_root);

    // Initial commit
    git(repo_root, &["add", "."]);
    git(repo_root, &["commit", "-q", "-m", "initial"]);

    // Clean working tree -> no changes detected
    let clean = run(MELA, &proj_root, &["impact"]);
    assert!(clean.status.success(), "{}", stderr(&clean));
    assert!(
        stdout(&clean).contains("No tracked or scannable file changes detected"),
        "{}",
        stdout(&clean)
    );

    // 1. Modify scoped `auth.verify` body (making its hash stale and impacting api.profile [d=1] & ui.header [d=2])
    let auth_path = proj_root.join("src/auth.ts");
    let auth_modified = fs::read_to_string(&auth_path)
        .unwrap()
        .replace("HMAC_SHA256_SIG", "HMAC_SHA256_V2");
    fs::write(&auth_path, auth_modified).unwrap();

    // 2. Modify ONLY the untracked helper in `src/ui.ts` (scoped `ui.header` in same file is untouched)
    let ui_path = proj_root.join("src/ui.ts");
    let ui_modified = fs::read_to_string(&ui_path)
        .unwrap()
        .replace("return x + needle.length;", "return x + needle.length + 1;");
    fs::write(&ui_path, ui_modified).unwrap();

    // 3. Create a brand-new untracked implementation file
    fs::write(
        proj_root.join("src/new_feature.ts"),
        "export function brandNewFeature(): boolean {\n    return true;\n}\n",
    )
    .unwrap();

    // Working-tree `mela impact --code`
    let imp = run(MELA, &proj_root, &["impact", "--code"]);
    assert!(imp.status.success(), "{}", stderr(&imp));
    let imp_text = stdout(&imp);
    assert!(imp_text.contains("auth.verify"), "{imp_text}");
    assert!(imp_text.contains("HASH STALE"), "{imp_text}");
    assert!(imp_text.contains("HMAC_SHA256_V2"), "{imp_text}");
    assert!(
        imp_text.contains("[d=1] api.profile"),
        "expected direct caller api.profile:\n{imp_text}"
    );
    assert!(
        imp_text.contains("[d=2] ui.header"),
        "expected transitive caller ui.header:\n{imp_text}"
    );
    assert!(
        imp_text.contains("Untracked Implementation Changes"),
        "{imp_text}"
    );
    assert!(
        imp_text.contains("untrackedHelper"),
        "expected untrackedHelper symbol in untracked changes:\n{imp_text}"
    );
    assert!(
        !imp_text.contains("renderHeader"),
        "untouched scoped sibling renderHeader must not appear in untracked changes:\n{imp_text}"
    );
    assert!(
        imp_text.contains("src/new_feature.ts"),
        "expected newly created untracked file:\n{imp_text}"
    );
    assert!(imp_text.contains("brandNewFeature"), "{imp_text}");

    // JSON output check
    let imp_json_out = run(MELA, &proj_root, &["impact", "--format", "json"]);
    assert!(imp_json_out.status.success(), "{}", stderr(&imp_json_out));
    let ij: serde_json::Value = serde_json::from_str(&stdout(&imp_json_out)).unwrap();
    assert_eq!(ij["touched_scopes"][0]["id"], "auth.verify");
    assert_eq!(ij["touched_scopes"][0]["hash_valid"], false);
    assert_eq!(ij["impacted_callers"].as_array().unwrap().len(), 2);
    assert_eq!(ij["impacted_callers"][0]["id"], "api.profile");
    assert_eq!(ij["impacted_callers"][0]["depth"], 1);
    assert_eq!(ij["impacted_callers"][1]["id"], "ui.header");
    assert_eq!(ij["impacted_callers"][1]["depth"], 2);

    // Stage ONLY `src/auth.ts` -> `--staged` must report `auth.verify` and NOT `src/new_feature.ts` or `src/ui.ts`
    git(repo_root, &["add", "apps/demo/src/auth.ts"]);
    let staged_out = run(
        MELA,
        &proj_root,
        &["impact", "--staged", "--format", "json"],
    );
    assert!(staged_out.status.success(), "{}", stderr(&staged_out));
    let sj: serde_json::Value = serde_json::from_str(&stdout(&staged_out)).unwrap();
    assert_eq!(sj["diff_mode"], "staged");
    assert_eq!(sj["changed_files"], serde_json::json!(["src/auth.ts"]));
    assert!(sj["untracked_changes"].as_array().unwrap().is_empty());

    // `--base HEAD` works cleanly and `melao impact` works cleanly
    let base_out = run(MELA, &proj_root, &["impact", "--base", "HEAD"]);
    assert!(base_out.status.success(), "{}", stderr(&base_out));
    assert!(stdout(&base_out).contains("base:HEAD"));

    let melao_imp = run(MELAO, &proj_root, &["impact"]);
    assert!(melao_imp.status.success(), "{}", stderr(&melao_imp));
    assert!(stdout(&melao_imp).contains("[d=2] ui.header"));
}

#[test]
fn status_manual_include_note_and_v020_prompts_en_zh() {
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    assert!(run(MELA, root, &["init"]).status.success());

    // Default config has empty `include` -> no manual-include note
    let st_whole = stdout(&run(MELA, root, &["status"]));
    assert!(
        !st_whole.contains("restricts scanning to"),
        "empty include should not warn:\n{st_whole}"
    );

    // Configure explicit `[project] include` -> note surfaces advising whole-repo + `.melaignore`
    let cfg_path = root.join(".mela/config.toml");
    let cfg = fs::read_to_string(&cfg_path)
        .unwrap()
        .replace("include = []", "include = [\"src/**\"]");
    fs::write(&cfg_path, cfg).unwrap();
    fs::create_dir_all(root.join("src")).unwrap();
    fs::write(root.join("src/a.rs"), "pub fn a() {}\n").unwrap();

    let st_narrow = stdout(&run(MELA, root, &["status"]));
    assert!(
        st_narrow.contains("restricts scanning to 1 explicit entry(ies)"),
        "expected manual-include guidance note:\n{st_narrow}"
    );

    // EN workflow & bootstrap prompts
    let en_wf = stdout(&run(MELA, root, &["prompt"]));
    assert!(en_wf.contains("--code"), "{en_wf}");
    assert!(en_wf.contains("search --text"), "{en_wf}");
    assert!(en_wf.contains("impact"), "{en_wf}");

    let en_boot = stdout(&run(MELA, root, &["prompt", "--bootstrap"]));
    assert!(en_boot.contains("100%"), "{en_boot}");
    assert!(en_boot.contains(".melaignore"), "{en_boot}");

    // ZH workflow & bootstrap prompts
    let zh_cfg = fs::read_to_string(&cfg_path)
        .unwrap()
        .replace("language = \"en\"", "language = \"zh\"");
    fs::write(&cfg_path, zh_cfg).unwrap();
    assert!(run(MELA, root, &["prompt", "--write"]).status.success());
    assert!(
        run(MELA, root, &["prompt", "--bootstrap", "--write"])
            .status
            .success()
    );

    let zh_wf = stdout(&run(MELA, root, &["prompt"]));
    assert!(zh_wf.contains("--code"), "{zh_wf}");
    assert!(zh_wf.contains("search --text"), "{zh_wf}");
    assert!(zh_wf.contains("impact"), "{zh_wf}");

    let zh_boot = stdout(&run(MELA, root, &["prompt", "--bootstrap"]));
    assert!(zh_boot.contains("100%"), "{zh_boot}");
    assert!(zh_boot.contains(".melaignore"), "{zh_boot}");
    assert!(zh_boot.contains("逐步"), "{zh_boot}");
}

#[test]
fn perf_v020_large_polyglot_repo_search_text_inspect_code_and_impact() {
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    init_git_repo(root);

    fs::create_dir_all(root.join("src/leaf")).unwrap();
    fs::create_dir_all(root.join("src/mid")).unwrap();
    fs::create_dir_all(root.join("src/app")).unwrap();
    fs::create_dir_all(root.join("src/untracked")).unwrap();
    fs::create_dir_all(root.join("vendor")).unwrap();
    fs::write(root.join(".melaignore"), "vendor/\n").unwrap();

    // Generate 250 files / ~450 Scopes:
    // - 100 leaf TS files (2 scopes each = 200 scopes)
    // - 80 mid Rust files (2 scopes each = 160 scopes, referencing leaf)
    // - 50 app TS files (2 scopes each = 100 scopes, referencing mid)
    // - 20 untracked TS/CSS files
    // - 20 ignored vendor files (must be skipped cleanly)
    for i in 0..100 {
        let marker = if i == 42 || i == 84 {
            "RARE_PERF_SENTINEL_TOKEN"
        } else {
            "COMMON_WORKLOAD_VALUE"
        };
        let content = format!(
            r#"// @scope leaf.fn_{i}_a
// @hash pending
// Leaf computation unit A #{i}.
export function leafA_{i}(x: number): number {{
    const tag = "{marker}";
    return x + tag.length + {i};
}}

// @scope leaf.fn_{i}_b
// @hash pending
// Leaf computation unit B #{i}.
export function leafB_{i}(x: number): number {{
    return x * 2 + {i};
}}
"#
        );
        fs::write(root.join(format!("src/leaf/leaf_{i:03}.ts")), content).unwrap();
    }

    for i in 0..80 {
        let content = format!(
            r#"// @scope mid.svc_{i}_a
// @hash pending
// @ref leaf.fn_{i}_a pending : Calls leaf A #{i}
// Mid-layer orchestration service A #{i}.
pub fn mid_a_{i}(v: i32) -> i32 {{
    let _k = "COMMON_WORKLOAD_VALUE";
    v + {i}
}}

// @scope mid.svc_{i}_b
// @hash pending
// @ref leaf.fn_{i}_b pending : Calls leaf B #{i}
// Mid-layer orchestration service B #{i}.
pub fn mid_b_{i}(v: i32) -> i32 {{
    v + {i} + 1
}}
"#
        );
        fs::write(root.join(format!("src/mid/mid_{i:03}.rs")), content).unwrap();
    }

    for i in 0..50 {
        let content = format!(
            r#"// @scope app.handler_{i}_a
// @hash pending
// @ref mid.svc_{i}_a pending : Dispatches to mid service A #{i}
// Top-level handler A #{i}.
export function handleA_{i}(v: number): number {{
    return v + {i};
}}

// @scope app.handler_{i}_b
// @hash pending
// @ref mid.svc_{i}_b pending : Dispatches to mid service B #{i}
// Top-level handler B #{i}.
export function handleB_{i}(v: number): number {{
    return v + {i} + 2;
}}
"#
        );
        fs::write(root.join(format!("src/app/app_{i:03}.ts")), content).unwrap();
    }

    for i in 0..20 {
        let extra = if i == 7 {
            "RARE_PERF_SENTINEL_TOKEN"
        } else {
            "UNTRACKED_HELPER"
        };
        fs::write(
            root.join(format!("src/untracked/u_{i:02}.ts")),
            format!("export function helper_{i}(): string {{\n    return \"{extra}\";\n}}\n"),
        )
        .unwrap();
    }

    for i in 0..20 {
        fs::write(
            root.join(format!("vendor/v_{i:02}.ts")),
            "export const V = 'RARE_PERF_SENTINEL_TOKEN';\n",
        )
        .unwrap();
    }

    // Write hashes and commit baseline
    assert!(run(MELA, root, &["hash", "--write"]).status.success());
    git(root, &["add", "."]);
    git(
        root,
        &["commit", "-q", "-m", "perf baseline 250 files / 460 scopes"],
    );

    // Modify 10 leaf files so `impact` has a realistic multi-file diff with transitive callers
    for i in 0..10 {
        let p = root.join(format!("src/leaf/leaf_{i:03}.ts"));
        let updated = fs::read_to_string(&p)
            .unwrap()
            .replace("return x + tag.length", "return x + tag.length + 7");
        fs::write(&p, updated).unwrap();
    }

    // 1. `mela search --text` rare sentinel (3 matches across 250 files, ignoring 20 vendor files)
    let t0 = Instant::now();
    let search_rare = run(
        MELA,
        root,
        &[
            "search",
            "--text",
            "RARE_PERF_SENTINEL_TOKEN",
            "--format",
            "json",
        ],
    );
    let search_rare_ms = t0.elapsed().as_millis();
    assert!(search_rare.status.success(), "{}", stderr(&search_rare));
    let sr_json: serde_json::Value = serde_json::from_str(&stdout(&search_rare)).unwrap();
    assert_eq!(
        sr_json["total_matches"], 3,
        "expected 3 matches (2 scoped + 1 untracked, 0 vendor)"
    );

    // 2. `mela search --text` broad needle with `--limit 20`
    let t1 = Instant::now();
    let search_broad = run(
        MELA,
        root,
        &[
            "search",
            "--text",
            "COMMON_WORKLOAD_VALUE",
            "--limit",
            "20",
            "--format",
            "json",
        ],
    );
    let search_broad_ms = t1.elapsed().as_millis();
    assert!(search_broad.status.success(), "{}", stderr(&search_broad));
    let sb_json: serde_json::Value = serde_json::from_str(&stdout(&search_broad)).unwrap();
    assert_eq!(sb_json["total_matches"], 178);
    assert_eq!(sb_json["shown"], 20);

    // 3. `mela inspect --code --with-deps --with-callers` on a mid-layer scope
    let t2 = Instant::now();
    let insp = run(
        MELA,
        root,
        &[
            "inspect",
            "mid.svc_5_a",
            "--code",
            "--with-deps",
            "--with-callers",
        ],
    );
    let inspect_ms = t2.elapsed().as_millis();
    assert!(insp.status.success(), "{}", stderr(&insp));
    let insp_text = stdout(&insp);
    assert!(insp_text.contains("leaf.fn_5_a"), "{insp_text}");
    assert!(insp_text.contains("app.handler_5_a"), "{insp_text}");

    // 4. `mela impact --code` on 10 modified leaf files -> 10 touched + 20 impacted callers (10 d=1 + 10 d=2)
    let t3 = Instant::now();
    let imp = run(MELA, root, &["impact", "--code", "--format", "json"]);
    let impact_ms = t3.elapsed().as_millis();
    assert!(imp.status.success(), "{}", stderr(&imp));
    let imp_json: serde_json::Value = serde_json::from_str(&stdout(&imp)).unwrap();
    assert_eq!(imp_json["touched_scopes"].as_array().unwrap().len(), 10);
    assert_eq!(imp_json["impacted_callers"].as_array().unwrap().len(), 20);

    // 5. `melao` zero-AST latency on the same 250-file repo (warm up binary once like `mela` above)
    let _ = run(MELAO, root, &["--version"]);
    let t4 = Instant::now();
    let melao_search = run(
        MELAO,
        root,
        &[
            "search",
            "--text",
            "RARE_PERF_SENTINEL_TOKEN",
            "--format",
            "json",
        ],
    );
    let melao_search_ms = t4.elapsed().as_millis();
    assert!(melao_search.status.success(), "{}", stderr(&melao_search));
    let ms_json: serde_json::Value = serde_json::from_str(&stdout(&melao_search)).unwrap();
    assert_eq!(ms_json["total_matches"], 3);

    // 6. `mela status --summary` O(symbols) directory aggregation on the 250-file repo
    let t5 = Instant::now();
    let status_sum = run(MELA, root, &["status", "--summary", "--format", "json"]);
    let status_summary_ms = t5.elapsed().as_millis();
    assert!(status_sum.status.success(), "{}", stderr(&status_sum));
    let st_json: serde_json::Value = serde_json::from_str(&stdout(&status_sum)).unwrap();
    let dirs = st_json["directory_summary"].as_array().unwrap();
    assert!(!dirs.is_empty());
    assert_eq!(dirs[0]["directory"], "src/untracked");
    assert_eq!(dirs[0]["untracked_public_symbols"], 20);

    eprintln!(
        "[perf 250 files / 460 scopes] mela search --text (rare): {search_rare_ms}ms | (broad): {search_broad_ms}ms | inspect --code: {inspect_ms}ms | impact --code: {impact_ms}ms | status --summary: {status_summary_ms}ms | melao search --text: {melao_search_ms}ms"
    );

    // Generous ceilings for unoptimized debug binary (release is typically <50-150ms) while catching O(N^2) regressions.
    let ceiling_ms: u128 = if cfg!(debug_assertions) { 5_000 } else { 1_000 };
    assert!(
        search_rare_ms < ceiling_ms,
        "mela search --text (rare) too slow: {search_rare_ms}ms >= {ceiling_ms}ms"
    );
    assert!(
        search_broad_ms < ceiling_ms,
        "mela search --text (broad) too slow: {search_broad_ms}ms >= {ceiling_ms}ms"
    );
    assert!(
        inspect_ms < ceiling_ms,
        "mela inspect --code too slow: {inspect_ms}ms >= {ceiling_ms}ms"
    );
    assert!(
        impact_ms < ceiling_ms,
        "mela impact --code too slow: {impact_ms}ms >= {ceiling_ms}ms"
    );
    assert!(
        status_summary_ms < ceiling_ms,
        "mela status --summary too slow: {status_summary_ms}ms >= {ceiling_ms}ms"
    );
    assert!(
        melao_search_ms < ceiling_ms,
        "melao search --text too slow: {melao_search_ms}ms >= {ceiling_ms}ms"
    );
}

#[test]
fn status_summary_and_directory_path_filtering() {
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join("apps/web/src/components")).unwrap();
    fs::create_dir_all(root.join("apps/web/src/hooks")).unwrap();
    fs::create_dir_all(root.join("packages/sdk/src")).unwrap();

    fs::write(
        root.join("apps/web/src/components/Button.ts"),
        "// @scope.file ui.button\n// @hash pending\n// Primary button component.\nexport function Button() { return 1 }\n",
    )
    .unwrap();
    fs::write(
        root.join("apps/web/src/components/Modal.ts"),
        "export function Modal() { return 1 }\nexport function ModalHeader() { return 2 }\n",
    )
    .unwrap();
    fs::write(
        root.join("apps/web/src/hooks/useTheme.ts"),
        "export function useTheme() { return 'dark' }\n",
    )
    .unwrap();
    fs::write(
        root.join("packages/sdk/src/client.ts"),
        "export function connect() {}\nexport function disconnect() {}\nexport function send() {}\n",
    )
    .unwrap();

    assert!(run(MELA, root, &["hash", "--write"]).status.success());

    // 1. Default `--summary` groups at depth 3, sorted by untracked public symbols DESC
    let sum_out = run(MELA, root, &["status", "--summary", "--format", "json"]);
    assert!(sum_out.status.success(), "{}", stderr(&sum_out));
    let j: serde_json::Value = serde_json::from_str(&stdout(&sum_out)).unwrap();
    let rows = j["directory_summary"].as_array().unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0]["directory"], "apps/web/src");
    assert_eq!(rows[0]["scanned_files"], 3);
    assert_eq!(rows[0]["governed_files"], 1);
    assert_eq!(rows[0]["untracked_files"], 2);
    assert_eq!(rows[0]["coverage_pct"], 33);
    assert_eq!(rows[0]["untracked_public_symbols"], 3);
    assert_eq!(rows[1]["directory"], "packages/sdk/src");
    assert_eq!(rows[1]["untracked_public_symbols"], 3);

    // 2. Filtering `--summary apps/web/src` auto-drills to depth 4 (`components` vs `hooks`)
    let drill = run(
        MELA,
        root,
        &["status", "--summary", "apps/web/src", "--format", "json"],
    );
    assert!(drill.status.success(), "{}", stderr(&drill));
    let dj: serde_json::Value = serde_json::from_str(&stdout(&drill)).unwrap();
    assert_eq!(dj["filter_paths"], serde_json::json!(["apps/web/src"]));
    let drows = dj["directory_summary"].as_array().unwrap();
    assert_eq!(drows.len(), 2);
    assert_eq!(drows[0]["directory"], "apps/web/src/components");
    assert_eq!(drows[0]["untracked_public_symbols"], 2);
    assert_eq!(drows[1]["directory"], "apps/web/src/hooks");
    assert_eq!(drows[1]["untracked_public_symbols"], 1);

    // 3. `--untracked apps/web/src/hooks` lists ONLY hooks and excludes sdk/components
    let hooks_out = run(MELA, root, &["status", "--untracked", "apps/web/src/hooks"]);
    assert!(hooks_out.status.success(), "{}", stderr(&hooks_out));
    let hooks_text = stdout(&hooks_out);
    assert!(hooks_text.contains("useTheme"), "{hooks_text}");
    assert!(!hooks_text.contains("Modal"), "{hooks_text}");
    assert!(!hooks_text.contains("disconnect"), "{hooks_text}");

    // 4. Explicit `--depth 1` aggregates top-level buckets (`apps`, `packages`)
    let d1 = run(
        MELA,
        root,
        &["status", "--summary", "--depth", "1", "--format", "json"],
    );
    assert!(d1.status.success(), "{}", stderr(&d1));
    let d1j: serde_json::Value = serde_json::from_str(&stdout(&d1)).unwrap();
    let d1rows = d1j["directory_summary"].as_array().unwrap();
    assert_eq!(d1rows[0]["directory"], "apps");
    assert_eq!(d1rows[1]["directory"], "packages");
}

#[test]
fn whole_file_private_and_local_closures_do_not_trigger_cross_file_false_positives() {
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join("src")).unwrap();

    fs::write(
        root.join("src/hook.ts"),
        r#"// @scope.file ui.hook
// @hash pending
// Hook with local closure `onChange`, unexported helper `cleanup`, and exported API `exportedApi`.
function cleanup() {
    return 0;
}

export function useHook() {
    const onChange = () => cleanup();
    return onChange;
}

export function exportedApi() {
    return 42;
}
"#,
    )
    .unwrap();

    fs::write(
        root.join("src/unrelated.ts"),
        r#"// @scope.file core.unrelated
// @hash pending
// Unrelated module invoking its own local callback parameters `onChange` and `cleanup`.
export function runWithCallbacks(onChange: () => void, cleanup: () => void) {
    onChange();
    cleanup();
}
"#,
    )
    .unwrap();

    fs::write(
        root.join("src/real_caller.ts"),
        r#"// @scope.file core.real_caller
// @hash pending
// Caller invoking `exportedApi` without declaring `@ref`.
import { exportedApi } from "./hook";
export function callExported() {
    return exportedApi();
}
"#,
    )
    .unwrap();

    assert!(run(MELA, root, &["hash", "--write"]).status.success());

    let check = run(MELA, root, &["check", "--format", "json"]);
    assert!(check.status.success(), "{}", stderr(&check));
    let cj: serde_json::Value = serde_json::from_str(&stdout(&check)).unwrap();
    let diags = cj["diagnostics"].as_array().unwrap();

    assert!(
        !diags
            .iter()
            .any(|d| d["file"].as_str() == Some("src/unrelated.ts")),
        "private/local closures in WholeFile scope must not cause cross-file false positives: {diags:?}"
    );
    assert!(
        diags.iter().any(|d| {
            d["file"].as_str() == Some("src/real_caller.ts")
                && d["code"].as_str() == Some("UNREFERENCED_CALL")
                && d["message"].as_str().is_some_and(|m| m.contains("ui.hook"))
        }),
        "exported symbol in WholeFile scope must still flag UnreferencedCall: {diags:?}"
    );
}

#[test]
fn v023_import_scoped_calls_and_builtin_receiver_filtering() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();
    assert!(
        run(MELA, root, &["init", "--name", "import_scope_demo"])
            .status
            .success()
    );

    // Workspace monorepo layout with `@acme/sdk` local package + external `@xmpp/xml`
    fs::create_dir_all(root.join("packages/sdk/src")).unwrap();
    fs::create_dir_all(root.join("apps/web/src")).unwrap();
    fs::create_dir_all(root.join("native/src")).unwrap();

    fs::write(
        root.join("packages/sdk/package.json"),
        r#"{ "name": "@acme/sdk", "version": "1.0.0" }"#,
    )
    .unwrap();
    fs::write(
        root.join("packages/sdk/src/xml.ts"),
        r#"// @scope.file sdk.xml
// @hash pending
// Internal XML parser helper in the workspace SDK.
export function parseXml(raw: string): string {
    return raw.trim();
}
export function sdkHelper(): number {
    return 42;
}
"#,
    )
    .unwrap();
    fs::write(
        root.join("packages/sdk/src/storage.ts"),
        r#"// @scope.file sdk.connection.sm_session
// @hash pending
// Stream management persistence helper with generic method names.
export class TrustRecordStore {
    subscribe(_cb: () => void) {}
    getState() { return {}; }
    open() {}
}
export function cancel() {}
"#,
    )
    .unwrap();
    fs::write(
        root.join("apps/web/src/app.ts"),
        r#"// @scope.file web.app
// @hash pending
// Web app calling external parseXml, local callback cancel, DOM globals, and workspace sdkHelper.
import { parseXml } from "@xmpp/xml";
import { sdkHelper } from "@acme/sdk";

export function boot(cancel: () => void, store: { subscribe: () => void }, connectionStore: { getState: () => void }) {
    parseXml("<x/>");
    cancel();
    indexedDB.open("db");
    store.subscribe();
    connectionStore.getState();
    return sdkHelper();
}
"#,
    )
    .unwrap();
    fs::write(
        root.join("native/src/startup_recovery.rs"),
        r#"// @scope.file native.startup_recovery
// @hash pending
// Startup timing tracker.
pub struct StartupRecovery;
impl StartupRecovery {
    pub fn elapsed(&self) -> u64 { 0 }
}
"#,
    )
    .unwrap();
    fs::write(
        root.join("native/src/dns.rs"),
        r#"// @scope.file native.dns
// @hash pending
// DNS lookup timing using std::time::Instant::elapsed.
use std::time::Instant;
pub fn resolve() -> u128 {
    let start = Instant::now();
    start.elapsed().as_millis()
}
"#,
    )
    .unwrap();

    assert!(run(MELA, root, &["hash", "--write"]).status.success());

    let check = run(MELA, root, &["check", "--strict", "--format", "json"]);
    assert!(check.status.success(), "{}", stderr(&check));
    let cj: serde_json::Value = serde_json::from_str(&stdout(&check)).unwrap();
    let diags = cj["diagnostics"].as_array().unwrap();

    // 1. Real workspace package call `sdkHelper()` MUST still be reported for `web.app -> sdk.xml`
    assert!(
        diags.iter().any(|d| {
            d["file"].as_str() == Some("apps/web/src/app.ts")
                && d["code"].as_str() == Some("UNREFERENCED_CALL")
                && d["message"]
                    .as_str()
                    .is_some_and(|m| m.contains("sdkHelper") && m.contains("sdk.xml"))
        }),
        "workspace package import call `sdkHelper` must still be flagged: {diags:?}"
    );
    // 2. External `parseXml`, unimported local `cancel()`, `indexedDB.open()`, `store.subscribe()`,
    //    `connectionStore.getState()`, and Rust `start.elapsed()` must NOT trigger false positives!
    assert!(
        !diags.iter().any(|d| {
            d["message"].as_str().is_some_and(|m| {
                m.contains("parseXml")
                    || m.contains("cancel")
                    || m.contains("indexedDB.open")
                    || m.contains("store.subscribe")
                    || m.contains("connectionStore.getState")
                    || m.contains("start.elapsed")
            })
        }),
        "external imports, unimported ES-module bare calls, DOM globals, generic owner nouns, and stdlib elapsed must not false-positive: {diags:?}"
    );
}
