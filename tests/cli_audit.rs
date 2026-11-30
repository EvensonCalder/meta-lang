// CLI surface, exit-code, and renderer regression tests.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use tempfile::TempDir;

use meta_lang::config::MelaConfig;
use meta_lang::graph::{NavDirection, build_graph_data};
use meta_lang::hash::rewrite_scope_hashes_in_source;
use meta_lang::index::ProjectIndex;
use meta_lang::render::mermaid::{format_dot, format_markdown_atlas, format_mermaid};

const MELA: &str = env!("CARGO_BIN_EXE_mela");
const MELAO: &str = env!("CARGO_BIN_EXE_melao");

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn auth_example() -> PathBuf {
    repo_root().join("examples").join("auth_service")
}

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

fn copy_dir(src: &Path, dst: &Path) {
    fs::create_dir_all(dst).unwrap();
    for entry in fs::read_dir(src).unwrap() {
        let entry = entry.unwrap();
        let target = dst.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), &target).unwrap();
        }
    }
}

fn run_in(bin: &str, cwd: &Path, args: &[&str]) -> Output {
    Command::new(bin)
        .current_dir(cwd)
        .env_remove("NO_COLOR")
        .args(args)
        .output()
        .unwrap()
}

fn run(bin: &str, root: &Path, args: &[&str]) -> Output {
    Command::new(bin)
        .arg("--root")
        .arg(root)
        .env_remove("NO_COLOR")
        .args(args)
        .output()
        .unwrap()
}

fn stdout(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

fn strip_ansi(s: &str) -> String {
    let re = regex::Regex::new(r"\x1b\[[0-9;]*m").unwrap();
    re.replace_all(s, "").into_owned()
}

/// Fixture whose Scope IDs collide once non-alphanumeric characters are flattened to `_`.
fn colliding_ids_fixture() -> TempDir {
    let tmp = TempDir::new().unwrap();
    fs::write(
        tmp.path().join("mod.py"),
        r#"# @scope.begin a-b.one kind=fn
# Dash namespace "quoted" <tag> | pipe #hash; ```fence``` %% not a comment & amp
def one():
    return 1
# @scope.end a-b.one

# @scope.begin a_b.one kind=fn
# Underscore namespace twin.
# @ref a-b.one sha256:0000000000000000 : calls "one" | with <pipe> #hash; and `tick`
def one2():
    return one()
# @scope.end a_b.one

# @scope.begin 用户.登录 kind=fn
# 登录 😀
# @ref 用户.注册 sha256:1111111111111111 : 注册用户
def login():
    pass
# @scope.end 用户.登录

# @scope.begin 用户.注册 kind=fn
# 注册
def register():
    pass
# @scope.end 用户.注册
"#,
    )
    .unwrap();
    let mut cfg = MelaConfig::default();
    cfg.language.mode = meta_lang::config::AdapterMode::Zero;
    write_all_scope_hashes(tmp.path(), &cfg);
    tmp
}

#[test]
fn broken_stdout_pipe_never_panics() {
    let fixture = colliding_ids_fixture();
    let cases: Vec<(PathBuf, Vec<&str>)> = vec![
        (repo_root(), vec!["search", "scope"]),
        (repo_root(), vec!["hash", "--all"]),
        (repo_root(), vec!["status", "--untracked", "--all-symbols"]),
        (repo_root(), vec!["inspect", "cli.dispatch"]),
        (repo_root(), vec!["context"]),
        (repo_root(), vec!["graph", "-e", "full"]),
        (fixture.path().to_path_buf(), vec!["--zero", "check"]),
    ];
    for (root, args) in cases {
        let mut child = Command::new(MELA)
            .arg("--root")
            .arg(&root)
            .args(&args)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        drop(child.stdout.take());
        let out = child.wait_with_output().unwrap();
        let err = stderr(&out);
        assert!(
            !err.contains("panicked") && !err.contains("failed printing"),
            "{args:?} panicked on a closed stdout pipe: {err}"
        );
        assert_ne!(out.status.code(), Some(101), "{args:?} aborted: {err}");
    }
}

#[test]
fn check_exit_code_survives_closed_stdout_pipe() {
    let fixture = colliding_ids_fixture();
    let mut child = Command::new(MELA)
        .arg("--root")
        .arg(fixture.path())
        .args(["--zero", "check"])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    drop(child.stdout.take());
    let out = child.wait_with_output().unwrap();
    assert_eq!(out.status.code(), Some(1), "{}", stderr(&out));
}

#[test]
fn root_flag_rejects_missing_paths_and_files() {
    let tmp = TempDir::new().unwrap();
    let missing = tmp.path().join("does-not-exist");
    let file = tmp.path().join("file.txt");
    fs::write(&file, "hello").unwrap();

    for bin in [MELA, MELAO] {
        for cmd in [
            vec!["check"],
            vec!["status"],
            vec!["graph"],
            vec!["context"],
            vec!["hash"],
        ] {
            let out = run(bin, &missing, &cmd);
            assert_eq!(out.status.code(), Some(2), "{cmd:?}: {}", stdout(&out));
            assert!(stderr(&out).contains("does not exist"), "{}", stderr(&out));

            let out = run(bin, &file, &cmd);
            assert_eq!(out.status.code(), Some(2), "{cmd:?}: {}", stdout(&out));
            assert!(stderr(&out).contains("not a directory"), "{}", stderr(&out));
        }
    }

    let out = run(MELA, &file, &["init"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(stderr(&out).contains("not a directory"), "{}", stderr(&out));
}

#[test]
fn root_flag_is_normalized_before_printing() {
    let out = run_in(
        MELA,
        &repo_root().join("src"),
        &["--root", "../examples/auth_service", "graph"],
    );
    assert!(out.status.success(), "{}", stderr(&out));
    let text = stdout(&out);
    let root_line = text.lines().find(|l| l.starts_with("Root:")).unwrap();
    assert!(
        !root_line.contains(".."),
        "root not normalized: {root_line}"
    );
    assert!(root_line.ends_with("auth_service"), "{root_line}");
}

#[test]
fn strict_check_uses_workspace_ignores_without_machine_local_git_excludes() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().join("project");
    fs::create_dir_all(root.join("src")).unwrap();
    fs::create_dir_all(root.join(".git/info")).unwrap();
    fs::write(root.join(".git/info/exclude"), "local.py\n").unwrap();
    fs::write(root.join("src/.gitignore"), "git.py\n").unwrap();
    fs::write(root.join("src/.melaignore"), "mela.py\n").unwrap();
    fs::write(root.join("src/.ignore"), "tool.py\n").unwrap();
    let git_config = tmp.path().join("gitconfig");
    fs::write(&git_config, "[core]\nexcludesFile = ~/global-ignore\n").unwrap();
    fs::write(tmp.path().join("global-ignore"), "global.py\n").unwrap();

    for name in ["local", "global", "git", "mela", "tool"] {
        fs::write(
            root.join(format!("src/{name}.py")),
            format!("# @scope.file {name}\n# @hash pending\n# Example value.\nVALUE = 1\n"),
        )
        .unwrap();
    }
    let out = Command::new(MELA)
        .current_dir(&root)
        .env("HOME", tmp.path())
        .env("USERPROFILE", tmp.path())
        .env("GIT_CONFIG_GLOBAL", git_config)
        .args(["check", "--strict", "--format", "json", "src"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1), "{}", stderr(&out));
    let report: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(report["scanned_files"], 2, "{report}");
    let files: Vec<_> = report["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|diagnostic| diagnostic["file"].as_str().unwrap())
        .collect();
    assert_eq!(files, ["src/global.py", "src/local.py"]);
}

#[test]
fn strict_check_reports_invalid_workspace_ignore_rules() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().join("project");
    fs::create_dir(&root).unwrap();
    fs::write(root.join("sample.py"), "VALUE = 1\n").unwrap();
    fs::write(tmp.path().join(".melaignore"), "{bad,rule\n").unwrap();
    let args = ["check", "--strict"];
    let outside = run(MELA, &root, &args);
    assert!(outside.status.success(), "{}", stderr(&outside));

    fs::write(root.join(".melaignore"), "{bad,rule\n").unwrap();
    let inside = run(MELA, &root, &args);
    assert_eq!(inside.status.code(), Some(2), "{}", stdout(&inside));
    assert!(
        stderr(&inside).contains("failed to load ignore rules"),
        "{}",
        stderr(&inside)
    );
    assert!(
        stderr(&inside).contains(".melaignore"),
        "{}",
        stderr(&inside)
    );
}

#[cfg(unix)]
#[test]
fn strict_check_fails_on_read_and_walk_errors_for_included_sources() {
    use std::os::unix::fs::PermissionsExt;

    let tmp = TempDir::new().unwrap();
    let root = tmp.path();
    let private_dir = root.join("src/private");
    fs::create_dir_all(&private_dir).unwrap();
    fs::create_dir(root.join(".mela")).unwrap();
    let config = root.join(".mela/config.toml");
    fs::write(
        &config,
        "[project]\ninclude = [\"src/private/bad.py\", \"other/*.py\"]\n",
    )
    .unwrap();
    let private_file = private_dir.join("bad.py");
    fs::write(
        &private_file,
        "# @scope.file bad\n# @hash pending\n# Example value.\nVALUE = 1\n",
    )
    .unwrap();
    fs::create_dir(root.join("other")).unwrap();
    for number in 0..4 {
        fs::write(
            root.join(format!("other/regular{number}.py")),
            "VALUE = 1\n",
        )
        .unwrap();
    }

    fs::set_permissions(&private_file, fs::Permissions::from_mode(0o000)).unwrap();
    let can_read = fs::File::open(&private_file).is_ok();
    let read = run(MELA, root, &["check", "--strict", "src/private/bad.py"]);
    fs::set_permissions(&private_file, fs::Permissions::from_mode(0o644)).unwrap();
    if can_read {
        return;
    }

    fs::set_permissions(&private_dir, fs::Permissions::from_mode(0o000)).unwrap();
    let walk = run(MELA, root, &["check", "--strict"]);
    fs::write(root.join("src/.melaignore"), "private/\n").unwrap();
    let ignored = run(MELA, root, &["check", "--strict", "--format", "json"]);
    fs::set_permissions(&private_dir, fs::Permissions::from_mode(0o755)).unwrap();

    assert_eq!(read.status.code(), Some(2), "{}", stdout(&read));
    assert!(
        stderr(&read).contains("failed to read"),
        "{}",
        stderr(&read)
    );
    assert!(
        stderr(&read).contains("src/private/bad.py"),
        "{}",
        stderr(&read)
    );
    assert_eq!(walk.status.code(), Some(2), "{}", stdout(&walk));
    assert!(
        stderr(&walk).contains("failed to walk"),
        "{}",
        stderr(&walk)
    );
    assert!(stderr(&walk).contains("src/private"), "{}", stderr(&walk));
    assert!(ignored.status.success(), "{}", stderr(&ignored));
    let report: serde_json::Value = serde_json::from_slice(&ignored.stdout).unwrap();
    assert_eq!(report["scanned_files"], 4, "{report}");
}

#[test]
fn focused_check_reports_duplicate_identity_on_either_declaration() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();
    let source = "# @scope.file collision\n# Example value.\nVALUE = 1\n";
    fs::write(root.join("a.py"), source).unwrap();
    write_all_scope_hashes(root, &MelaConfig::default());
    fs::write(root.join("z.py"), source).unwrap();

    for (selected, other) in [("a.py", "z.py"), ("z.py", "a.py")] {
        let out = run(
            MELA,
            root,
            &["check", "--strict", "--format", "json", selected],
        );
        assert_eq!(out.status.code(), Some(1), "{}", stdout(&out));
        let report: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
        let diagnostics = report["diagnostics"].as_array().unwrap();
        assert_eq!(diagnostics.len(), 1, "{report}");
        assert_eq!(diagnostics[0]["code"], "DUPLICATE_SCOPE_ID");
        assert_eq!(diagnostics[0]["file"], selected);
        assert!(diagnostics[0]["message"].as_str().unwrap().contains(other));
    }
}

#[test]
fn check_paths_resolve_from_cwd_and_reject_missing_or_outside_paths() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().join("proj");
    copy_dir(&auth_example(), &root);

    // Subset check of a file whose refs point into other files must not report false positives.
    let out = run(MELA, &root, &["check", "--strict", "src/api.py"]);
    assert!(
        out.status.success(),
        "subset check reported false positives: {}",
        stdout(&out)
    );
    assert!(
        stdout(&out).contains("1 file(s) scanned"),
        "{}",
        stdout(&out)
    );

    // Paths are resolved relative to the current directory, like git.
    let out = run_in(MELA, &root.join("src"), &["check", "--strict", "api.py"]);
    assert!(out.status.success(), "{}{}", stdout(&out), stderr(&out));
    assert!(
        stdout(&out).contains("1 file(s) scanned"),
        "{}",
        stdout(&out)
    );

    // Missing paths are usage errors rather than a green "0 file(s) scanned".
    let out = run(MELA, &root, &["check", "src/nope.py"]);
    assert_eq!(out.status.code(), Some(2), "{}", stdout(&out));
    assert!(stderr(&out).contains("does not exist"), "{}", stderr(&out));

    // Paths outside the project root are rejected.
    let outside = tmp.path().join("outside.py");
    fs::write(&outside, "x = 1\n").unwrap();
    let out = run(MELA, &root, &["check", outside.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(2), "{}", stdout(&out));
    assert!(stderr(&out).contains("outside"), "{}", stderr(&out));

    // Diagnostics in other files are excluded, diagnostics in the selected file are kept.
    let storage = root.join("src/storage.py");
    let src = fs::read_to_string(&storage).unwrap();
    fs::write(
        &storage,
        src.replace("raise ValueError(\"invalid user_id\")", "return \"anon\""),
    )
    .unwrap();
    let out = run(MELA, &root, &["check", "src/api.py"]);
    assert!(out.status.success(), "{}", stdout(&out));
    let out = run(
        MELA,
        &root,
        &["check", "--format", "json", "src/storage.py"],
    );
    assert_eq!(out.status.code(), Some(1), "{}", stdout(&out));
    let report: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let diags = report["diagnostics"].as_array().unwrap();
    assert!(!diags.is_empty());
    assert!(
        diags
            .iter()
            .all(|d| d["file"].as_str() == Some("src/storage.py")),
        "{diags:?}"
    );
    assert_eq!(report["scanned_files"], 1);
}

#[test]
fn mermaid_and_dot_ids_stay_unique_for_colliding_scope_ids() {
    let fixture = colliding_ids_fixture();
    let mut cfg = MelaConfig::default();
    cfg.language.mode = meta_lang::config::AdapterMode::Zero;
    let index = ProjectIndex::build(fixture.path(), &[], &cfg).unwrap();
    let graph = build_graph_data(&index, &cfg, None, 3, NavDirection::Down);
    assert_eq!(graph.nodes.len(), 4);

    let mmd = format_mermaid(&graph);
    let node_def = regex::Regex::new(r#"^\s*(n_\w+)(\[|\(\[|\{\{)""#).unwrap();
    let node_ids: Vec<&str> = mmd
        .lines()
        .filter_map(|l| node_def.captures(l).map(|c| c.get(1).unwrap().as_str()))
        .collect();
    let unique: std::collections::BTreeSet<&str> = node_ids.iter().copied().collect();
    assert_eq!(node_ids.len(), 4, "{mmd}");
    assert_eq!(unique.len(), 4, "Mermaid node IDs collide:\n{mmd}");

    let subgraphs: Vec<&str> = mmd
        .lines()
        .filter_map(|l| l.trim().strip_prefix("subgraph "))
        .map(|l| l.split('[').next().unwrap())
        .collect();
    let unique_sg: std::collections::BTreeSet<&str> = subgraphs.iter().copied().collect();
    assert_eq!(
        subgraphs.len(),
        unique_sg.len(),
        "subgraph IDs collide:\n{mmd}"
    );

    // A stale edge between two distinct scopes must not render as a self-loop.
    let edge = mmd.lines().find(|l| l.contains("==>")).unwrap();
    let parts: Vec<&str> = edge.split_whitespace().collect();
    assert_ne!(
        parts[0],
        parts[parts.len() - 1],
        "edge became a self-loop: {edge}"
    );

    let dot = format_dot(&graph);
    let clusters: Vec<&str> = dot
        .lines()
        .filter_map(|l| l.trim().strip_prefix("subgraph "))
        .collect();
    let unique_cl: std::collections::BTreeSet<&str> = clusters.iter().copied().collect();
    assert_eq!(
        clusters.len(),
        unique_cl.len(),
        "DOT clusters collide:\n{dot}"
    );

    // Two multi-node namespaces (`a-b.*` and `a_b.*`) must also produce distinct cluster IDs.
    let cluster_tmp = TempDir::new().unwrap();
    fs::write(
        cluster_tmp.path().join("ns.py"),
        "# @scope.begin a-b.one kind=fn\n# One.\ndef f1(): pass\n# @scope.end a-b.one\n\n\
         # @scope.begin a-b.two kind=fn\n# Two.\ndef f2(): pass\n# @scope.end a-b.two\n\n\
         # @scope.begin a_b.one kind=fn\n# Three.\ndef f3(): pass\n# @scope.end a_b.one\n\n\
         # @scope.begin a_b.two kind=fn\n# Four.\ndef f4(): pass\n# @scope.end a_b.two\n",
    )
    .unwrap();
    write_all_scope_hashes(cluster_tmp.path(), &cfg);
    let cl_index = ProjectIndex::build(cluster_tmp.path(), &[], &cfg).unwrap();
    let cl_graph = build_graph_data(&cl_index, &cfg, None, 3, NavDirection::Down);

    let cl_mmd = format_mermaid(&cl_graph);
    let mmd_sgs: std::collections::BTreeSet<&str> = cl_mmd
        .lines()
        .filter_map(|l| l.trim().strip_prefix("subgraph "))
        .map(|l| l.split('[').next().unwrap())
        .collect();
    assert_eq!(
        mmd_sgs.len(),
        2,
        "Mermaid namespace subgraphs collided:\n{cl_mmd}"
    );

    let cl_dot = format_dot(&cl_graph);
    let dot_sgs: std::collections::BTreeSet<&str> = cl_dot
        .lines()
        .filter_map(|l| l.trim().strip_prefix("subgraph "))
        .collect();
    assert_eq!(
        dot_sgs.len(),
        2,
        "DOT namespace clusters collided:\n{cl_dot}"
    );
}

#[test]
fn mermaid_labels_escape_entities_pipes_and_fences() {
    let fixture = colliding_ids_fixture();
    let mut cfg = MelaConfig::default();
    cfg.language.mode = meta_lang::config::AdapterMode::Zero;
    let index = ProjectIndex::build(fixture.path(), &[], &cfg).unwrap();
    let mut graph = build_graph_data(&index, &cfg, None, 3, NavDirection::Down);
    graph.expand = meta_lang::graph::GraphExpand::Full;
    let mmd = format_mermaid(&graph);

    // `#hash;` must not be decoded as a Mermaid entity, quotes must survive, and pipes stay intact.
    assert!(mmd.contains("#35;hash;"), "{mmd}");
    assert!(mmd.contains("#quot;quoted#quot;"), "{mmd}");
    assert!(mmd.contains("#124; pipe"), "{mmd}");
    assert!(!mmd.contains("'quoted'"), "{mmd}");
    // No line inside a label may start with a Mermaid `%%` comment marker.
    assert!(
        !mmd.lines().any(|l| l.trim_start().starts_with("%%")),
        "{mmd}"
    );
    // Only label delimiters may contain raw double quotes.
    let mut stripped = mmd.clone();
    for delim in ["{{\"", "\"}}", "([\"", "\"])", "[\"", "\"]", "|\"", "\"|"] {
        stripped = stripped.replace(delim, "");
    }
    assert!(!stripped.contains('"'), "unescaped quote in label:\n{mmd}");

    // Backtick fences inside Intent must not terminate the Markdown Atlas ```mermaid block.
    let atlas = format_markdown_atlas(&graph);
    let fence_lines = atlas.lines().filter(|l| l.contains("```")).count();
    assert_eq!(fence_lines, 2, "{atlas}");
}

#[test]
fn context_and_graph_reject_unknown_scopes_with_hints() {
    let root = auth_example();
    for args in [
        vec!["context", "no.such.scope"],
        vec!["graph", "--focus", "no.such.scope"],
        vec!["graph", "--focus", "no.such.scope", "--format", "json"],
    ] {
        let out = run(MELA, &root, &args);
        assert_eq!(out.status.code(), Some(2), "{args:?}: {}", stdout(&out));
        assert!(stderr(&out).contains("not found"), "{}", stderr(&out));
    }
}

#[test]
fn unknown_scope_errors_suggest_close_matches() {
    let root = auth_example();
    for args in [
        vec!["inspect", "api.get_my_profle"],
        vec!["context", "api.get_my_profle"],
        vec!["hash", "api.get_my_profle"],
    ] {
        let out = run(MELA, &root, &args);
        assert_eq!(out.status.code(), Some(2), "{args:?}");
        let err = stderr(&out);
        assert!(
            err.contains("did you mean") && err.contains("api.get_my_profile"),
            "{args:?}: {err}"
        );
    }

    for leaf_query in ["verify_token", "verify_tokn"] {
        let out = run(MELA, &root, &["inspect", leaf_query]);
        assert_eq!(out.status.code(), Some(2));
        let err = stderr(&out);
        assert!(
            err.contains("did you mean") && err.contains("auth.verify_token"),
            "{leaf_query}: {err}"
        );
    }
}

#[test]
fn search_rejects_empty_patterns_and_ignores_empty_alternatives() {
    let root = auth_example();
    for pat in ["", "   ", "|"] {
        let out = run(MELA, &root, &["search", pat]);
        assert_eq!(
            out.status.code(),
            Some(2),
            "pattern {pat:?}: {}",
            stdout(&out)
        );
    }

    let out = run(
        MELA,
        &root,
        &["search", "verify_token|", "--format", "json"],
    );
    assert!(out.status.success(), "{}", stderr(&out));
    let hits: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let ids: Vec<&str> = hits
        .as_array()
        .unwrap()
        .iter()
        .map(|h| h["id"].as_str().unwrap())
        .collect();
    assert!(ids.contains(&"auth.verify_token"), "{ids:?}");
    assert!(
        !ids.contains(&"storage.normalize_key"),
        "trailing `|` matched every Scope: {ids:?}"
    );
}

#[test]
fn graph_output_extension_is_case_insensitive_and_unknown_extensions_warn() {
    let root = auth_example();
    let tmp = TempDir::new().unwrap();

    let json_path = tmp.path().join("GRAPH.JSON");
    let out = run(MELA, &root, &["graph", "-o", json_path.to_str().unwrap()]);
    assert!(out.status.success(), "{}", stderr(&out));
    let raw = fs::read(&json_path).unwrap();
    serde_json::from_slice::<serde_json::Value>(&raw).expect("uppercase .JSON must emit JSON");

    let svg_path = tmp.path().join("graph.svg");
    let out = run(MELA, &root, &["graph", "-o", svg_path.to_str().unwrap()]);
    assert!(out.status.success());
    assert!(stderr(&out).contains("warning"), "{}", stderr(&out));

    let out = run(MELA, &root, &["graph", "-o", tmp.path().to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(2));
    assert!(
        stderr(&out).contains(tmp.path().to_str().unwrap()),
        "write error must name the path: {}",
        stderr(&out)
    );
}

fn untracked_fixture() -> TempDir {
    let tmp = TempDir::new().unwrap();
    fs::write(
        tmp.path().join("lib.py"),
        "def a():\n    pass\n\n\ndef a_much_longer_function_name_here():\n    pass\n\n\ndef mid_name():\n    pass\n",
    )
    .unwrap();
    fs::write(
        tmp.path().join("short.py"),
        "def a():\n    pass\n\n\ndef b():\n    pass\n",
    )
    .unwrap();
    tmp
}

fn at_columns(text: &str, marker: &str) -> Vec<usize> {
    text.lines()
        .filter(|l| l.contains(marker))
        .map(|l| l.find(" @ ").unwrap())
        .collect()
}

#[test]
fn status_untracked_columns_align_with_and_without_color() {
    let fixture = untracked_fixture();
    for color in ["never", "always"] {
        let out = run(
            MELA,
            fixture.path(),
            &["--color", color, "status", "--untracked"],
        );
        assert!(out.status.success(), "{}", stderr(&out));
        let text = strip_ansi(&stdout(&out));
        let lib_cols = at_columns(&text, "@ lib.py:");
        assert_eq!(lib_cols.len(), 3, "{text}");
        assert!(
            lib_cols.windows(2).all(|w| w[0] == w[1]),
            "lib.py columns misaligned:\n{text}"
        );
        let longest = text
            .lines()
            .find(|l| l.contains("a_much_longer_function_name_here"))
            .unwrap();
        assert!(
            !longest.contains("a_much_longer_function_name_here  "),
            "longest name must not carry a stray empty column: {longest}"
        );

        let short_cols = at_columns(&text, "@ short.py:");
        assert_eq!(short_cols.len(), 2, "{text}");
        assert_eq!(short_cols[0], short_cols[1], "short.py misaligned:\n{text}");
        let short_first = text.lines().find(|l| l.contains("@ short.py:1")).unwrap();
        assert!(
            !short_first.contains("a  "),
            "short-only file must not pad to a fixed 28-column gap: {short_first}"
        );
    }
}

#[test]
fn hash_columns_align_with_color() {
    let tmp = TempDir::new().unwrap();
    fs::write(
        tmp.path().join("m.py"),
        "# @scope m.a\n# Short.\ndef a():\n    pass\n\n\n# @scope m.abcdefghijklmnopqrstu\n# Long.\ndef b():\n    pass\n",
    )
    .unwrap();
    let out = run(MELA, tmp.path(), &["--color", "always", "hash", "--all"]);
    assert!(out.status.success(), "{}", stderr(&out));
    let text = strip_ansi(&stdout(&out));
    let cols: Vec<usize> = text
        .lines()
        .filter(|l| l.starts_with('['))
        .map(|l| l.find("computed=").unwrap())
        .collect();
    assert_eq!(cols.len(), 2, "{text}");
    assert_eq!(cols[0], cols[1], "misaligned:\n{text}");
}

#[test]
fn status_prints_root_and_all_symbols_implies_untracked() {
    let fixture = untracked_fixture();
    let out = run(MELA, fixture.path(), &["status", "--all-symbols"]);
    assert!(out.status.success());
    let text = stdout(&out);
    assert!(text.contains("Root:"), "{text}");
    assert!(text.contains("a_much_longer_function_name_here"), "{text}");

    let out = run(MELA, fixture.path(), &["status", "--format", "json"]);
    let report: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert!(report["root"].is_string(), "{report}");

    let out = run(MELAO, fixture.path(), &["status"]);
    let text = stdout(&out);
    if text.contains("Hint:") {
        assert!(text.contains("melao status --untracked"), "{text}");
    }
    let out = run(MELA, fixture.path(), &["status"]);
    assert!(stdout(&out).contains("mela status --untracked"));
}

#[test]
fn graph_and_context_accept_scope_positionally_or_via_focus() {
    let root = auth_example();
    let a = run(
        MELA,
        &root,
        &["graph", "api.get_my_profile", "--format", "json"],
    );
    let b = run(
        MELA,
        &root,
        &["graph", "--focus", "api.get_my_profile", "--format", "json"],
    );
    assert!(a.status.success(), "{}", stderr(&a));
    assert_eq!(a.stdout, b.stdout);

    let c = run(MELA, &root, &["context", "--focus", "api.get_my_profile"]);
    let d = run(MELA, &root, &["context", "api.get_my_profile"]);
    assert!(c.status.success(), "{}", stderr(&c));
    assert_eq!(c.stdout, d.stdout);

    let e = run(
        MELA,
        &root,
        &[
            "graph",
            "api.get_my_profile",
            "--focus",
            "auth.verify_token",
        ],
    );
    assert_eq!(e.status.code(), Some(2));
}

#[test]
fn init_warns_when_nested_inside_an_existing_project() {
    let tmp = TempDir::new().unwrap();
    let out = run_in(MELA, tmp.path(), &["init"]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(!stderr(&out).contains("warning"));

    let nested = tmp.path().join("pkg").join("sub");
    fs::create_dir_all(&nested).unwrap();
    let out = run_in(MELA, &nested, &["init"]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(
        stderr(&out).contains("warning") && stderr(&out).contains("nested"),
        "{}",
        stderr(&out)
    );
}

#[test]
fn no_ansi_escapes_when_piped_or_never() {
    let root = auth_example();
    for args in [
        vec!["status"],
        vec!["graph", "-i"],
        vec!["context"],
        vec!["search", "token"],
        vec!["--color", "never", "inspect", "api.get_my_profile"],
    ] {
        let out = run(MELA, &root, &args);
        assert!(out.status.success());
        assert!(!stdout(&out).contains('\x1b'), "{args:?} leaked ANSI");
    }
    let out = run(MELA, &root, &["--color", "always", "status"]);
    assert!(stdout(&out).contains('\x1b'));
}

#[test]
fn usage_errors_exit_2_for_both_binaries() {
    for bin in [MELA, MELAO] {
        let out = Command::new(bin).arg("--bogus").output().unwrap();
        assert_eq!(out.status.code(), Some(2));
        let out = Command::new(bin)
            .args(["graph", "--format", "png"])
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(2));
    }
}

#[test]
fn status_shows_scanned_extension_breakdown_in_text_and_json() {
    let root = auth_example();
    let out = run(MELA, &root, &["--color", "never", "status"]);
    assert!(out.status.success(), "{}", stderr(&out));
    let text = stdout(&out);
    let files_line = text.lines().find(|l| l.starts_with("Files:")).unwrap();
    assert!(
        files_line.contains("scanned (") && files_line.contains("py") && files_line.contains("md"),
        "expected extension breakdown in Files line: {files_line}"
    );

    let json_out = run(MELA, &root, &["status", "--format", "json"]);
    assert!(json_out.status.success(), "{}", stderr(&json_out));
    let report: serde_json::Value = serde_json::from_slice(&json_out.stdout).unwrap();
    let scanned_files = report["scanned_files"].as_u64().unwrap();
    let by_ext = report["scanned_by_ext"].as_object().unwrap();
    let ext_sum: u64 = by_ext.values().map(|v| v.as_u64().unwrap()).sum();
    assert_eq!(ext_sum, scanned_files, "{report}");
    assert!(by_ext.get("py").and_then(|v| v.as_u64()).unwrap_or(0) >= 3);
    assert!(by_ext.get("md").and_then(|v| v.as_u64()).unwrap_or(0) >= 1);

    let empty = TempDir::new().unwrap();
    let empty_out = run(MELA, empty.path(), &["--color", "never", "status"]);
    assert!(empty_out.status.success());
    let empty_files = stdout(&empty_out)
        .lines()
        .find(|l| l.starts_with("Files:"))
        .unwrap()
        .to_string();
    assert!(
        empty_files.contains("0 scanned,"),
        "empty project must not print empty parens: {empty_files}"
    );
}

#[test]
fn utf8_multibyte_intent_and_edge_truncation_never_panics() {
    let tmp = TempDir::new().unwrap();
    let long_cjk = "核心鉴权与会话令牌校验流程🦀🔐🚀".repeat(12);
    let long_reason = "调用底层存储规范化用户主键并校验签名🦀🔐".repeat(6);
    fs::write(
        tmp.path().join("utf8_mod.py"),
        format!(
            "# @scope utf8.callee\n# 职责说明:\n# {long_cjk}\ndef callee(x: str) -> str:\n    return \"{long_cjk}\"\n\n\
             # @scope utf8.caller\n# {long_cjk}\n# @ref utf8.callee sha256:0000000000000000 : {long_reason}\ndef caller(x: str) -> str:\n    return callee(x)\n"
        ),
    )
    .unwrap();
    let cfg = MelaConfig::default();
    write_all_scope_hashes(tmp.path(), &cfg);

    for args in [
        vec!["graph", "-i", "--format", "text"],
        vec!["graph", "-e", "full", "--format", "text"],
        vec!["graph", "-i", "--format", "mermaid"],
        vec!["graph", "-e", "full", "--format", "mermaid"],
        vec!["graph", "-i", "--format", "dot"],
        vec!["graph", "-e", "full", "--format", "dot"],
        vec!["graph", "-i", "--format", "markdown"],
        vec!["graph", "-e", "full", "--format", "markdown"],
        vec!["context"],
        vec!["inspect", "utf8.caller"],
        vec!["search", "核心鉴权|callee"],
    ] {
        let out = run(MELA, tmp.path(), &args);
        assert!(out.status.success(), "{args:?} failed: {}", stderr(&out));
        assert!(!stdout(&out).is_empty(), "{args:?}");
    }
}

#[test]
fn graph_text_renders_upward_and_focused_callers_without_false_cycles() {
    let root = auth_example();
    let up = run(
        MELA,
        &root,
        &[
            "--color",
            "never",
            "graph",
            "--focus",
            "auth.verify_token",
            "--direction",
            "up",
        ],
    );
    assert!(up.status.success(), "{}", stderr(&up));
    let up_text = stdout(&up);
    assert!(up_text.contains("implements -> spec.auth"), "{up_text}");
    assert!(
        up_text.contains("called-by -> api.get_my_profile"),
        "{up_text}"
    );
    assert!(!up_text.contains("[cycle]"), "{up_text}");

    let both = run(
        MELA,
        &root,
        &["--color", "never", "graph", "auth.verify_token"],
    );
    assert!(both.status.success(), "{}", stderr(&both));
    let both_text = stdout(&both);
    assert!(both_text.contains("calls -> ext:pyjwt"), "{both_text}");
    assert!(both_text.contains("implements -> spec.auth"), "{both_text}");
    assert!(!both_text.contains("[cycle]"), "{both_text}");
}

#[test]
fn search_indexes_inner_symbols_camelcase_and_explain_alias() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().join("auth");
    copy_dir(&auth_example(), &root);
    fs::write(
        root.join("src/module_file.py"),
        "# @scope.file mod.helpers\n\
         # @hash pending\n\
         # Shared helper utilities.\n\
         \n\
         def parse_call_target(raw_name: str) -> str:\n\
         \x20   return raw_name.strip()\n",
    )
    .unwrap();
    let hw = run(MELA, &root, &["hash", "--write"]);
    assert!(hw.status.success(), "{}", stderr(&hw));

    // camelCase query `parseCallTarget` finds `parse_call_target` inside `@scope.file` with exact span
    let out = run(
        MELA,
        &root,
        &["--color", "never", "search", "parseCallTarget"],
    );
    assert!(out.status.success(), "{}", stderr(&out));
    let s = stdout(&out);
    assert!(s.contains("mod.helpers"), "{s}");
    assert!(
        s.contains("symbol: [fn] parse_call_target @ src/module_file.py:5-6"),
        "{s}"
    );

    // Quoted multi-word query with soft-AND fallback still surfaces best partial match instead of 0 hits
    let partial = run(
        MELA,
        &root,
        &[
            "--color",
            "never",
            "search",
            "verifyToken nonexistentKeywordXyz",
        ],
    );
    assert!(partial.status.success(), "{}", stderr(&partial));
    let ps = stdout(&partial);
    assert!(ps.contains("auth.verify_token"), "{ps}");
    assert!(ps.contains("partial matches"), "{ps}");

    // `explain` alias works identically to `inspect`
    let exp = run(
        MELA,
        &root,
        &["--color", "never", "explain", "auth.verify_token"],
    );
    assert!(exp.status.success(), "{}", stderr(&exp));
    assert!(stdout(&exp).contains("auth.verify_token"));

    // Bug C1 + G1: `mela graph <focus> --direction down` keeps outgoing direction (unlike default `both`),
    // and `file:<path>` references serialize with `kind: "file", is_external: false`!
    fs::write(
        root.join("src/caller.py"),
        "# @scope api.entry\n\
         # @hash pending\n\
         # @ref default auth.verify_token sha256:0000000000000000\n\
         # @ref default file:src/module_file.py\n\
         # Entry endpoint.\n\
         def entry(tok: str) -> bool:\n\
         \x20   return True\n",
    )
    .unwrap();
    let _ = run(MELA, &root, &["hash", "--write"]);
    let g_down = run(
        MELA,
        &root,
        &[
            "--color",
            "never",
            "graph",
            "auth.verify_token",
            "--direction",
            "down",
            "--format",
            "json",
        ],
    );
    assert!(g_down.status.success(), "{}", stderr(&g_down));
    let g_down_json: serde_json::Value = serde_json::from_str(&stdout(&g_down)).unwrap();
    let down_ids: Vec<&str> = g_down_json["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|n| n["id"].as_str())
        .collect();
    assert!(
        !down_ids.contains(&"api.entry"),
        "explicit `--direction down` on focus must not include upstream caller `api.entry`: {down_ids:?}"
    );

    let g_caller = run(
        MELA,
        &root,
        &[
            "--color",
            "never",
            "graph",
            "api.entry",
            "--direction",
            "down",
            "--format",
            "json",
        ],
    );
    let g_caller_json: serde_json::Value = serde_json::from_str(&stdout(&g_caller)).unwrap();
    let file_node = g_caller_json["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|n| n["id"] == "file:src/module_file.py")
        .expect("file: node present");
    assert_eq!(file_node["kind"], "file");
    assert_eq!(file_node["is_external"], false);
}

#[test]
fn strip_removes_only_mela_directives_across_polyglot_comments_and_masks() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().join("proj");
    copy_dir(&auth_example(), &root);

    // 1. Add TypeScript file with JSDoc `/** ... */`, `@param`, pure-directive block `/* ... */`,
    //    inline trailing `// @ref`, and template literal containing fake `// @scope`.
    fs::write(
        root.join("src/client.ts"),
        "/** @scope ts.client\n\
         \x20* @hash sha256:1111222233334444\n\
         \x20* @implements spec.auth sha256:deadbeefdeadbeef\n\
         \x20* Preserve caller correlation headers across retries.\n\
         \x20* @param token Bearer credential\n\
         \x20*/\n\
         export function callApi(token: string): string {\n\
         \x20   const literal = `// @scope not.a.directive\n// @hash sha256:0000`;\n\
         \x20   /*\n\
         \x20    * @ref.begin auth.verify_token sha256:1111222233334444\n\
         \x20    */\n\
         \x20   const ok = token.length > 0; // @ref.ignore length : built-in check\n\
         \x20   /* @ref.end */\n\
         \x20   // Ordinary inline rationale stays intact.\n\
         \x20   return ok ? literal : \"\";\n\
         }\n",
    )
    .unwrap();

    // 2. Add Rust file with raw string literal containing `@scope` and `///` doc comments
    fs::write(
        root.join("src/snippet.rs"),
        "/// @scope rs.snippet\n\
         /// @hash sha256:aaaabbbbccccdddd\n\
         /// Public doc summary remains intact.\n\
         pub fn demo() -> &'static str {\n\
         \x20   r#\"\n\
         // @scope inside.raw.string\n\
         // @hash sha256:ffff\n\
         \"#\n\
         }\n",
    )
    .unwrap();

    // 3. Add Markdown code fence inside DESIGN.md to ensure fenced `@scope` examples stay untouched
    let orig_design = fs::read_to_string(root.join("DESIGN.md")).unwrap();
    fs::write(
        root.join("DESIGN.md"),
        format!("{orig_design}\n```python\n# @scope fenced.example\n# @hash sha256:1234\n```\n"),
    )
    .unwrap();

    // 4. Add `.melaignore` excluding `fixtures/` to verify ignored files are copied verbatim by default
    fs::write(root.join(".melaignore"), "fixtures/\nfixtures/**\n").unwrap();
    fs::create_dir_all(root.join("fixtures")).unwrap();
    let fixture_src = "# @scope fixture.kept\n# Fixture comment.\ndef f(): pass\n";
    fs::write(root.join("fixtures/sample.py"), fixture_src).unwrap();

    let out_dir = tmp.path().join("clean_out");
    let res = run(
        MELAO,
        &root,
        &["strip", "-o", out_dir.to_str().unwrap(), "--format", "json"],
    );
    assert!(res.status.success(), "{}", stderr(&res));
    let summary: serde_json::Value = serde_json::from_str(&stdout(&res)).unwrap();
    assert!(summary["stripped_files"].as_u64().unwrap() >= 5);
    assert!(summary["removed_directives"].as_u64().unwrap() >= 15);

    // `.mela/` and `.melaignore` must not exist in exported clean tree
    assert!(!out_dir.join(".mela").exists());
    assert!(!out_dir.join(".melaignore").exists());

    // Python auth.py: `@scope`, `@hash`, `@implements`, `@ref` gone; prose Intent kept!
    let clean_auth = fs::read_to_string(out_dir.join("src/auth.py")).unwrap();
    assert!(!clean_auth.contains("@scope"), "{clean_auth}");
    assert!(!clean_auth.contains("@hash"), "{clean_auth}");
    assert!(!clean_auth.contains("@implements"), "{clean_auth}");
    assert!(!clean_auth.contains("@ref"), "{clean_auth}");
    assert!(
        clean_auth.contains("Verify HMAC-SHA256") || clean_auth.contains("JWT"),
        "ordinary/intent comments must remain: {clean_auth}"
    );

    // TypeScript client.ts: balanced JSDoc `/** ... */` & `@param` & template literal preserved; pure-directive `/* ... */` shell & inline `@ref.ignore` gone!
    let clean_ts = fs::read_to_string(out_dir.join("src/client.ts")).unwrap();
    assert!(clean_ts.starts_with("/**\n"), "{clean_ts}");
    assert!(
        clean_ts.contains(" * Preserve caller correlation headers across retries.\n"),
        "{clean_ts}"
    );
    assert!(
        clean_ts.contains(" * @param token Bearer credential\n */"),
        "{clean_ts}"
    );
    assert!(
        clean_ts.contains("const literal = `// @scope not.a.directive\n// @hash sha256:0000`;"),
        "{clean_ts}"
    );
    assert!(
        clean_ts.contains("    const ok = token.length > 0;\n"),
        "{clean_ts}"
    );
    assert!(
        clean_ts.contains("// Ordinary inline rationale stays intact."),
        "{clean_ts}"
    );
    assert!(!clean_ts.contains("@ref"), "{clean_ts}");
    assert!(!clean_ts.contains("@implements"), "{clean_ts}");

    // Rust raw string literal preserved; `///` doc summary preserved
    let clean_rs = fs::read_to_string(out_dir.join("src/snippet.rs")).unwrap();
    assert!(
        clean_rs.contains("/// Public doc summary remains intact."),
        "{clean_rs}"
    );
    assert!(
        clean_rs.contains("// @scope inside.raw.string"),
        "{clean_rs}"
    );
    assert!(!clean_rs.contains("rs.snippet"), "{clean_rs}");

    // Markdown DESIGN.md: HTML `<!-- @scope ... -->` stripped, fenced `# @scope fenced.example` kept
    let clean_md = fs::read_to_string(out_dir.join("DESIGN.md")).unwrap();
    assert!(!clean_md.contains("<!-- @scope"), "{clean_md}");
    assert!(!clean_md.contains("<!-- @hash"), "{clean_md}");
    assert!(clean_md.contains("# @scope fenced.example"), "{clean_md}");

    // `.melaignore`-excluded `fixtures/sample.py` copied verbatim by default, stripped with `--all-files --force`
    assert_eq!(
        fs::read_to_string(out_dir.join("fixtures/sample.py")).unwrap(),
        fixture_src
    );

    // Running `mela check` on `out_dir` (excluding `fixtures/` or after `--all-files`) sees 0 scopes & 0 refs
    let res_all = run(
        MELA,
        &root,
        &[
            "--color",
            "never",
            "strip",
            out_dir.to_str().unwrap(),
            "--all-files",
            "--force",
        ],
    );
    assert!(res_all.status.success(), "{}", stderr(&res_all));
    let clean_fixture = fs::read_to_string(out_dir.join("fixtures/sample.py")).unwrap();
    assert_eq!(clean_fixture, "# Fixture comment.\ndef f(): pass\n");

    let chk = run(MELA, &out_dir, &["--color", "never", "check", "--strict"]);
    assert!(chk.status.success(), "{}", stderr(&chk));
    assert!(
        stdout(&chk).contains("0 scope(s), 0 reference(s)"),
        "{}",
        stdout(&chk)
    );
}

#[test]
fn strip_handles_safety_guards_bom_crlf_and_custom_prefix() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().join("custom");
    fs::create_dir_all(root.join(".mela")).unwrap();
    fs::write(
        root.join(".mela/config.toml"),
        "[annotation]\ntag_prefix = \"@mela:\"\n",
    )
    .unwrap();
    // UTF-8 BOM + CRLF + custom `@mela:` prefix alongside non-mela `@scope` comment
    fs::write(
        root.join("app.py"),
        "\u{feff}# @mela:scope app.main\r\n# @mela:hash sha256:1234567890abcdef\r\n# @scope other_tool_annotation\r\n# Keep Windows CRLF & BOM.\r\ndef main():\r\n    return 1\r\n",
    )
    .unwrap();

    // Reject missing output dir & stripping into root itself (exit code 2)
    let missing = run(MELA, &root, &["strip"]);
    assert_eq!(missing.status.code(), Some(2));
    let into_self = run(MELA, &root, &["strip", "-o", root.to_str().unwrap()]);
    assert_eq!(into_self.status.code(), Some(2));

    // Export inside a subdirectory of `root` (`root/dist-clean`) without infinite recursion!
    let nested_out = root.join("dist-clean");
    let ok = run(MELA, &root, &["strip", "-o", nested_out.to_str().unwrap()]);
    assert!(ok.status.success(), "{}", stderr(&ok));

    let exported = fs::read_to_string(nested_out.join("app.py")).unwrap();
    assert_eq!(
        exported,
        "\u{feff}# @scope other_tool_annotation\r\n# Keep Windows CRLF & BOM.\r\ndef main():\r\n    return 1\r\n"
    );

    // Reject overwriting non-empty `nested_out` without `--force`
    let conflict = run(MELA, &root, &["strip", "-o", nested_out.to_str().unwrap()]);
    assert_eq!(conflict.status.code(), Some(2));
}
