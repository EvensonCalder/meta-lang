use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use tempfile::TempDir;

use meta_lang::config::{AdapterMode, MelaConfig, NestedBoundaryRule};
use meta_lang::hash::rewrite_scope_hashes_in_source_with_prefix;
use meta_lang::index::ProjectIndex;
use meta_lang::model::{DiagnosticCode, Scope};
use meta_lang::validator::validate_project;

fn write(root: &Path, rel: &str, content: impl AsRef<[u8]>) {
    let p = root.join(rel);
    if let Some(parent) = p.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(p, content).unwrap();
}

fn read(root: &Path, rel: &str) -> String {
    fs::read_to_string(root.join(rel)).unwrap()
}

fn zero_cfg() -> MelaConfig {
    let mut cfg = MelaConfig::default();
    cfg.language.mode = AdapterMode::Zero;
    cfg
}

/// Mirrors `mela hash --write`: rewrites only stale Scope hashes, file by file.
fn hash_write(root: &Path, cfg: &MelaConfig) -> usize {
    let index = ProjectIndex::build(root, &[], cfg).unwrap();
    let mut by_file: BTreeMap<String, Vec<&Scope>> = BTreeMap::new();
    for s in index.scopes.values() {
        if !s.hash_matches() {
            by_file.entry(s.span.file.clone()).or_default().push(s);
        }
    }
    let mut total = 0;
    for (rel, scopes) in by_file {
        let p = root.join(&rel);
        let src = fs::read_to_string(&p).unwrap();
        let (updated, n) =
            rewrite_scope_hashes_in_source_with_prefix(&src, &scopes, &cfg.annotation.tag_prefix);
        if n > 0 {
            fs::write(&p, updated).unwrap();
            total += n;
        }
    }
    total
}

fn hash_of(root: &Path, cfg: &MelaConfig, id: &str) -> String {
    let idx = ProjectIndex::build(root, &[], cfg).unwrap();
    idx.scopes
        .get(id)
        .unwrap_or_else(|| panic!("scope `{id}` missing; have {:?}", idx.scopes.keys()))
        .computed_hash
        .clone()
}

fn span_of(root: &Path, cfg: &MelaConfig, id: &str) -> (usize, usize) {
    let idx = ProjectIndex::build(root, &[], cfg).unwrap();
    let s = idx
        .scopes
        .get(id)
        .unwrap_or_else(|| panic!("scope `{id}` missing; have {:?}", idx.scopes.keys()));
    (s.span.start_line, s.span.end_line)
}

fn assert_valid(root: &Path, cfg: &MelaConfig) {
    let idx = ProjectIndex::build(root, &[], cfg).unwrap();
    let rep = validate_project(&idx, cfg, true);
    assert!(rep.valid, "expected valid project: {:#?}", rep.diagnostics);
}

// ---------------------------------------------------------------------------
// `hash --write` rewriting
// ---------------------------------------------------------------------------

#[test]
fn hash_write_inside_open_c_block_comment_keeps_comment_intact_and_is_idempotent() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();
    let src = "/* @scope.begin e.f\n   Intent text\n*/\nfunction f() {}\n/* @scope.end */\n";
    write(root, "blk.js", src);
    let cfg = MelaConfig::default();

    assert_eq!(hash_write(root, &cfg), 1);
    let after_first = read(root, "blk.js");
    assert_eq!(hash_write(root, &cfg), 0, "second write must be a no-op");
    assert_eq!(read(root, "blk.js"), after_first);

    assert_eq!(after_first.matches("@hash").count(), 1, "{after_first}");
    assert_eq!(
        after_first.matches("*/").count(),
        src.matches("*/").count(),
        "inserted @hash line must not terminate the open block comment early:\n{after_first}"
    );
    assert_eq!(
        after_first.matches("/*").count(),
        src.matches("/*").count(),
        "inserted @hash line must not open a nested block comment:\n{after_first}"
    );
    assert_valid(root, &cfg);
}

#[test]
fn hash_write_inside_open_html_comment_keeps_comment_intact() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();
    let src = "<!-- @scope.begin spec.y\nIntent prose.\n-->\nBody.\n<!-- @scope.end -->\n";
    write(root, "doc.md", src);
    let cfg = MelaConfig::default();

    assert_eq!(hash_write(root, &cfg), 1);
    let out = read(root, "doc.md");
    assert_eq!(hash_write(root, &cfg), 0);
    assert_eq!(
        out.matches("-->").count(),
        src.matches("-->").count(),
        "{out}"
    );
    assert_valid(root, &cfg);
}

#[test]
fn hash_write_after_block_closing_scope_line_emits_self_contained_comment() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();
    write(
        root,
        "c.ts",
        "/*\n * @scope.begin t.close */\n// Intent.\nconst x = 1;\n// @scope.end\n",
    );
    let cfg = MelaConfig::default();
    assert_eq!(hash_write(root, &cfg), 1);
    let out = read(root, "c.ts");
    let hash_line = out.lines().nth(2).unwrap();
    assert!(
        hash_line.starts_with("/* @hash sha256:") && hash_line.ends_with(" */"),
        "a @hash inserted after a closing `*/` line must be its own comment: {out}"
    );
    assert_eq!(hash_write(root, &cfg), 0);
    assert_valid(root, &cfg);
}

#[test]
fn hash_write_replace_preserves_existing_hash_line_formatting() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();
    write(
        root,
        "doc.md",
        "<!--\n@scope.begin spec.x\n@hash sha256:0000000000000000\n-->\nProse here.\n<!-- @scope.end -->\n",
    );
    write(
        root,
        "j.js",
        "/**\n * @scope.begin js.a\n *   @hash   sha256:0000000000000000\n * Intent.\n */\nfunction a() {}\n// @scope.end\n",
    );
    let cfg = MelaConfig::default();
    assert_eq!(hash_write(root, &cfg), 2);

    let md = read(root, "doc.md");
    let md_line = md.lines().nth(2).unwrap();
    assert!(
        md_line.starts_with("@hash sha256:") && md_line != "@hash sha256:0000000000000000",
        "only the hash token may change: {md}"
    );
    let js = read(root, "j.js");
    let js_line = js.lines().nth(2).unwrap();
    assert!(
        js_line.starts_with(" *   @hash   sha256:") && !js_line.contains("0000000000000000"),
        "only the hash token may change: {js}"
    );
    assert_eq!(hash_write(root, &cfg), 0);
    assert_valid(root, &cfg);
}

#[test]
fn hash_write_jsdoc_insertion_matches_block_indentation() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();
    write(
        root,
        "j.js",
        "/**\n * @scope.begin js.a\n * Intent.\n */\nfunction a() {}\n// @scope.end\n",
    );
    let cfg = MelaConfig::default();
    assert_eq!(hash_write(root, &cfg), 1);
    let out = read(root, "j.js");
    let hash_line = out.lines().nth(2).unwrap();
    assert!(
        hash_line.starts_with(" * @hash sha256:"),
        "unexpected JSDoc @hash line `{hash_line}`"
    );
    assert_valid(root, &cfg);
}

#[test]
fn hash_write_inserts_hash_directly_below_scope_line() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();
    write(
        root,
        "a.go",
        "package main\n\n// Doc line.\n//\n// @scope g.a\n// @ref default g.b sha256:1111111111111111\n// @implements spec.x sha256:1111111111111111\n// Intent A.\nfunc A() { B() }\n\n// @scope g.b\n// Intent B.\nfunc B() {}\n",
    );
    let cfg = MelaConfig::default();
    let before = hash_of(root, &cfg, "g.a");
    hash_write(root, &cfg);
    let out = read(root, "a.go");
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines[4], "// @scope g.a");
    assert!(lines[5].starts_with("// @hash sha256:"), "{out}");
    assert!(lines[6].starts_with("// @ref default g.b"), "{out}");
    assert_eq!(hash_of(root, &cfg, "g.a"), before);
}

#[test]
fn hash_write_preserves_mixed_line_endings() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();
    let src = "// @scope.begin c.d\r\n// intent\r\nfn d() {}\n// @scope.end\n";
    write(root, "mixed.rs", src);
    let cfg = MelaConfig::default();
    assert_eq!(hash_write(root, &cfg), 1);
    let out = read(root, "mixed.rs");
    let expected_tail = "// intent\r\nfn d() {}\n// @scope.end\n";
    assert!(
        out.ends_with(expected_tail),
        "untouched lines must keep their own line endings: {out:?}"
    );
    assert!(out.starts_with("// @scope.begin c.d\r\n// @hash sha256:"));
    assert_eq!(
        out.split('\n').nth(1).map(|l| l.ends_with('\r')),
        Some(true)
    );
}

#[test]
fn hash_write_preserves_crlf_and_missing_trailing_newline() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();
    write(
        root,
        "a.py",
        "# @scope.begin p.a\r\n# Intent.\r\nx = 1\r\n# @scope.end",
    );
    write(root, "b.py", "# @scope.file p.b\n# Intent.\nx = 1");
    let cfg = MelaConfig::default();
    assert_eq!(hash_write(root, &cfg), 2);
    let a = read(root, "a.py");
    assert!(!a.ends_with('\n') && a.ends_with("# @scope.end"), "{a:?}");
    assert_eq!(a.matches("\r\n").count(), 4, "{a:?}");
    assert_eq!(a.replace("\r\n", "").matches('\n').count(), 0, "{a:?}");
    let b = read(root, "b.py");
    assert!(!b.ends_with('\n') && !b.contains('\r'), "{b:?}");
    assert_eq!(hash_write(root, &cfg), 0);
    assert_valid(root, &cfg);
}

#[test]
fn crlf_and_lf_sources_hash_identically() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();
    let lf = "// @scope.begin a.lf\n// Intent.\nfn a() {   \n\tlet x = 1;\t\n}\n// @scope.end\n";
    write(root, "lf.rs", lf);
    write(
        root,
        "crlf.rs",
        lf.replace("a.lf", "a.crlf").replace('\n', "\r\n"),
    );
    write(
        root,
        "cr.rs",
        // Lone `\r` inside a line must normalize like `\n` (ANNOTATION_SPEC §4.1)
        "// @scope.begin a.cr\n// Intent.\nfn a() {   \r\tlet x = 1;\t\n}\n// @scope.end\n",
    );
    let cfg = MelaConfig::default();
    let h_lf = hash_of(root, &cfg, "a.lf");
    let lf_renamed = lf.replace("a.lf", "a.crlf");
    write(root, "lf.rs", &lf_renamed);
    let h_lf_same_id = hash_of(root, &cfg, "a.crlf");
    let _ = h_lf;
    write(root, "lf.rs", "");
    let h_crlf = hash_of(root, &cfg, "a.crlf");
    assert_eq!(h_lf_same_id, h_crlf);

    let cr_as_lf =
        "// @scope.begin a.cr\n// Intent.\nfn a() {   \n\tlet x = 1;\t\n}\n// @scope.end\n";
    let h_cr = hash_of(root, &cfg, "a.cr");
    write(root, "cr.rs", cr_as_lf);
    assert_eq!(h_cr, hash_of(root, &cfg, "a.cr"));
}

// ---------------------------------------------------------------------------
// Normalization consistency with the scanner
// ---------------------------------------------------------------------------

#[test]
fn block_comment_ref_and_hash_lines_are_normalized_like_line_comments() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();
    let src = |h: &str| {
        format!(
            "/**\n * @scope.begin js.a\n * @hash pending\n * @ref default js.b {h}\n * @implements js.b {h}\n * Intent A.\n */\nfunction a() {{ return b(); }}\n/* @scope.end */\n/*\n  @scope.begin js.c\n  @hash pending\n  @ref default js.b {h} */\nfunction c() {{ return b(); }}\n// @scope.end\n// @scope js.b\n// Intent B.\nfunction b() {{ return 1; }}\n"
        )
    };
    write(root, "t.js", src("sha256:1111111111111111"));
    let cfg = MelaConfig::default();
    hash_write(root, &cfg);
    assert_eq!(
        hash_write(root, &cfg),
        0,
        "block-comment @hash must be idempotent"
    );
    let a1 = hash_of(root, &cfg, "js.a");
    let c1 = hash_of(root, &cfg, "js.c");

    let updated = read(root, "t.js").replace("sha256:1111111111111111", "sha256:2222222222222222");
    write(root, "t.js", updated);
    assert_eq!(
        hash_of(root, &cfg, "js.a"),
        a1,
        "ref token update changed caller hash"
    );
    assert_eq!(
        hash_of(root, &cfg, "js.c"),
        c1,
        "ref token update changed caller hash"
    );

    let renamed = read(root, "t.js").replace(" * @ref default js.b", " * @ref js.b");
    write(root, "t.js", renamed);
    assert_ne!(
        hash_of(root, &cfg, "js.a"),
        a1,
        "dropping `default` must change the hash"
    );
}

#[test]
fn bom_file_ref_right_after_multiline_literal_is_normalized() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();
    let body = |h: &str| {
        format!(
            "# @scope.begin a.b\n# intent\nx = \"\"\"\ndoc\n\"\"\"\n# @ref default c.d {h}\ny = d()\n# @scope.end\n# @scope.begin c.d\n# intent d\ndef d():\n    return 1\n# @scope.end\n"
        )
    };
    let mut with_bom = vec![0xEF, 0xBB, 0xBF];
    with_bom.extend_from_slice(body("sha256:1111111111111111").as_bytes());
    write(root, "bom.py", &with_bom);
    let cfg = MelaConfig::default();
    let h1 = hash_of(root, &cfg, "a.b");

    let mut with_bom2 = vec![0xEF, 0xBB, 0xBF];
    with_bom2.extend_from_slice(body("sha256:2222222222222222").as_bytes());
    write(root, "bom.py", &with_bom2);
    assert_eq!(hash_of(root, &cfg, "a.b"), h1);

    // BOM must not influence the hash at all
    write(root, "bom.py", body("sha256:2222222222222222"));
    assert_eq!(hash_of(root, &cfg, "a.b"), h1);
}

#[test]
fn inline_ref_after_python_floor_division_is_detected_and_normalized() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();
    let src = |h: &str| {
        format!(
            "# @scope py.a\n# Intent.\ndef a(total, size):\n    n = total // size  # @ref default py.b {h}\n    return n + b()\n\n# @scope py.b\n# Intent b.\ndef b():\n    return 1\n"
        )
    };
    write(root, "fd.py", src("sha256:1111111111111111"));
    let cfg = MelaConfig::default();
    let idx = ProjectIndex::build(root, &[], &cfg).unwrap();
    assert!(
        idx.references.iter().any(|r| r.target == "py.b"),
        "inline @ref after `//` floor division was not detected"
    );
    let h1 = hash_of(root, &cfg, "py.a");
    write(root, "fd.py", src("sha256:2222222222222222"));
    assert_eq!(hash_of(root, &cfg, "py.a"), h1);
}

#[test]
fn inline_ref_after_rust_lifetime_and_raw_string_is_detected_and_normalized() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();
    let src = |h: &str| {
        format!(
            "// @scope rs.a\n// Intent.\npub fn a(x: &'static str) -> usize {{\n    let _n: &'static str = x; b() // @ref default rs.b {h}\n}}\n\n// @scope rs.c\n// Intent c.\npub fn c() -> usize {{\n    let _s = r#\"x\"#; b() // @ref default rs.b {h}\n}}\n\n// @scope rs.b\n// Intent b.\npub fn b() -> usize {{ 1 }}\n"
        )
    };
    write(root, "lt.rs", src("sha256:1111111111111111"));
    for cfg in [MelaConfig::default(), zero_cfg()] {
        let idx = ProjectIndex::build(root, &[], &cfg).unwrap();
        let n = idx.references.iter().filter(|r| r.target == "rs.b").count();
        assert_eq!(n, 2, "inline refs missed ({:?})", cfg.language.mode);
    }
    let cfg = MelaConfig::default();
    let a1 = hash_of(root, &cfg, "rs.a");
    let c1 = hash_of(root, &cfg, "rs.c");
    write(root, "lt.rs", src("sha256:2222222222222222"));
    assert_eq!(hash_of(root, &cfg, "rs.a"), a1);
    assert_eq!(hash_of(root, &cfg, "rs.c"), c1);
}

#[test]
fn inline_ref_inside_string_is_not_detected() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();
    write(
        root,
        "s.ts",
        "// @scope t.a\n// Intent.\nexport function a() {\n  const u = 'http://x // @ref fake.one sha256:1111111111111111';\n  const v = \"it's # @ref fake.two sha256:1111111111111111\";\n  return u + v;\n}\n",
    );
    for cfg in [MelaConfig::default(), zero_cfg()] {
        let idx = ProjectIndex::build(root, &[], &cfg).unwrap();
        assert!(
            idx.references.is_empty(),
            "refs inside strings must be ignored ({:?}): {:?}",
            cfg.language.mode,
            idx.references
        );
    }
}

#[test]
fn hash_line_inside_string_literal_is_never_rewritten() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();
    let src = "# @scope.begin p.s\n# Intent.\nTEMPLATE = \"\"\"\n# @hash sha256:0000000000000000\n\"\"\"\nX = \"# @hash sha256:0000000000000000\"\n# @scope.end\n";
    write(root, "s.py", src);
    let cfg = MelaConfig::default();
    assert_eq!(hash_write(root, &cfg), 1);
    let out = read(root, "s.py");
    assert_eq!(
        out.matches("@hash sha256:0000000000000000").count(),
        2,
        "{out}"
    );
    assert!(out.lines().nth(1).unwrap().starts_with("# @hash sha256:"));
    assert_eq!(hash_write(root, &cfg), 0);
}

// ---------------------------------------------------------------------------
// Directive parsing
// ---------------------------------------------------------------------------

#[test]
fn custom_tag_prefix_ignores_plain_directives_of_other_tools() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();
    write(
        root,
        "other.py",
        "# @scope other.tool.thing\n# @ref nowhere sha256:0000000000000000\ndef thing():\n    return 1\n\n# @mela.scope mine.thing\n# @mela.hash pending\n# @hash not-ours\n# Mine.\ndef mine():\n    return 2\n",
    );
    let mut cfg = MelaConfig::default();
    cfg.annotation.tag_prefix = "@mela.".to_string();
    let idx = ProjectIndex::build(root, &[], &cfg).unwrap();
    assert!(!idx.scopes.contains_key("other.tool.thing"));
    assert!(idx.references.is_empty(), "{:?}", idx.references);
    assert!(idx.scopes.contains_key("mine.thing"));
    assert_eq!(hash_write(root, &cfg), 1);
    let out = read(root, "other.py");
    assert!(out.contains("# @hash not-ours"), "{out}");
    assert!(out.contains("# @mela.hash sha256:"), "{out}");
    assert_eq!(hash_write(root, &cfg), 0);
    assert_valid(root, &cfg);
}

#[test]
fn whole_file_scope_covers_lines_before_the_directive() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();
    write(
        root,
        "w.py",
        "#!/usr/bin/env python3\nimport os\n# @scope.file m.whole\n# Intent.\nx = 1\n",
    );
    let cfg = MelaConfig::default();
    assert_eq!(span_of(root, &cfg, "m.whole").0, 1);
    let h1 = hash_of(root, &cfg, "m.whole");
    write(
        root,
        "w.py",
        "#!/usr/bin/env python3\nimport sys\n# @scope.file m.whole\n# Intent.\nx = 1\n",
    );
    assert_ne!(hash_of(root, &cfg, "m.whole"), h1);
    hash_write(root, &cfg);
    let out = read(root, "w.py");
    assert!(
        out.lines().nth(3).unwrap().starts_with("# @hash sha256:"),
        "{out}"
    );
    assert_valid(root, &cfg);
}

#[test]
fn scope_directives_without_identity_are_reported() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();
    write(root, "noid.rs", "// @scope\nfn x() {}\n// @scope.file\n");
    let cfg = MelaConfig::default();
    let idx = ProjectIndex::build(root, &[], &cfg).unwrap();
    let lines: Vec<usize> = idx
        .scan_diagnostics
        .iter()
        .filter(|d| d.message.contains("missing scope identity"))
        .filter_map(|d| d.line)
        .collect();
    assert_eq!(lines, vec![1, 3], "{:#?}", idx.scan_diagnostics);
}

#[test]
fn hash_sign_is_not_a_comment_in_brace_languages() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();
    write(
        root,
        "k.ts",
        "export class K {\n  // @scope k.run\n  // Intent run.\n  #run(): number {\n    return 1;\n  }\n}\n",
    );
    let cfg = MelaConfig::default();
    let idx = ProjectIndex::build(root, &[], &cfg).unwrap();
    let s = &idx.scopes["k.run"];
    assert_eq!(s.intent, "Intent run.");
    assert_eq!(s.header_end_line, 3);
}

// ---------------------------------------------------------------------------
// Nested scopes
// ---------------------------------------------------------------------------

#[test]
fn nested_boundary_exclusive_vs_inclusive() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();
    let v1 = "// @scope.begin m.outer\n// Outer.\nconst A: u8 = 1;\n// @scope m.inner\n// Inner.\nfn inner() { let _x = 1; }\n// @scope.end\n";
    write(root, "a.rs", v1);
    let mut exclusive = MelaConfig::default();
    exclusive.scope.nested_boundary = NestedBoundaryRule::Exclusive;
    let mut inclusive = MelaConfig::default();
    inclusive.scope.nested_boundary = NestedBoundaryRule::Inclusive;

    let ex1 = hash_of(root, &exclusive, "m.outer");
    let in1 = hash_of(root, &inclusive, "m.outer");
    let child1 = hash_of(root, &exclusive, "m.inner");
    write(root, "a.rs", v1.replace("_x = 1", "_x = 2"));
    assert_eq!(hash_of(root, &exclusive, "m.outer"), ex1);
    assert_ne!(hash_of(root, &inclusive, "m.outer"), in1);
    assert_ne!(hash_of(root, &exclusive, "m.inner"), child1);
}

// ---------------------------------------------------------------------------
// `melao` zero-mode parity with Tree-sitter boundaries
// ---------------------------------------------------------------------------

const POLYGLOT: &[(&str, &str)] = &[
    (
        "k.ts",
        "export class Ky {\n\t#options = {timeout: 1};\n\n\t// @scope core.Ky.getEffectiveTimeout\n\t// The smaller of the timeouts.\n\t#getEffectiveTimeout(): number | undefined {\n\t\tconst remainingTotal = this.#getRemainingTotalTimeout();\n\t\tif (remainingTotal === 0) {\n\t\t\tthrow new Error('x');\n\t\t}\n\n\t\treturn this.#options.timeout;\n\t}\n\n\t#getRemainingTotalTimeout(): number {\n\t\treturn 1;\n\t}\n}\n",
    ),
    (
        "delay.ts",
        "export type DelayOptions = {\n\tsignal?: AbortSignal;\n};\n\n// @scope utils.delay\n// Abortable sleep.\nexport default async function delay(\n\tms: number,\n\t{signal}: DelayOptions,\n): Promise<void> {\n\treturn new Promise((resolve, reject) => {\n\t\tif (signal) {\n\t\t\tsignal.addEventListener('abort', () => reject(), {once: true});\n\t\t}\n\t\tsetTimeout(() => {\n\t\t\tresolve();\n\t\t}, ms);\n\t});\n}\n\n// @scope utils.typed\n// Returns a type literal.\nexport function typed(): Promise<{a: string}> {\n\treturn Promise.resolve({a: '}'});\n}\n\n// @scope utils.arrow\n// Arrow fn.\nexport const arrow = (x: number) => {\n\tconst t = `${x} } ${`nested }`}`;\n\treturn t;\n};\n\n// @scope utils.deepMerge\n// Expression-bodied arrow fn.\nexport const deepMerge = <T>(...sources: Array<T | undefined>): T =>\n\t(sources[0] as T);\n\nconst after = 1;\n",
    ),
    (
        "g.go",
        "package main\n\n// @scope g.m\n// Method.\nfunc (r *Recv) M() string {\n\ts := `}\n// @scope fake.go\n`\n\tc := '}'\n\treturn s + string(c)\n}\n\nfunc other() {}\n",
    ),
    (
        "r.rs",
        "// @scope r.f\n// F.\n#[inline]\n/// doc\npub fn f() -> &'static str {\n    let s = \"}\";\n    let c = '}';\n    // }\n    /* } */\n    let raw = r#\"\n    }\n    \"#;\n    s\n}\nfn g() {}\n\n// @scope r.where\n// Where clause.\npub fn w<'a, T>(t: &'a T) -> &'a T\nwhere\n    T: Clone,\n{\n    t\n}\nfn h() {}\n",
    ),
    (
        "p.py",
        "# @scope p.deco\n# Decorated.\n@decorator(\n    arg=1,\n)\ndef deco(x):\n    y = x\n\n# comment at col 0 inside body\n    return y\n\n# @scope p.cont\n# Continuation.\ndef cont(a,\n         b):\n    s = \"}\" + '{' \\\n        + \"x\"\n    return s\n    # trailing indented comment\nz = 1\n\n# @scope p.cls\n# Class.\nclass K:\n    def m(self):\n        return \"\"\"\ntext at col 0\n\"\"\"\n    def n(self):\n        return 1\nafter = 2\n",
    ),
];

#[test]
fn zero_mode_spans_and_hashes_match_tree_sitter_for_polyglot_fixture() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();
    for (rel, src) in POLYGLOT {
        write(root, rel, src);
    }
    let auto = ProjectIndex::build(root, &[], &MelaConfig::default()).unwrap();
    let zero = ProjectIndex::build(root, &[], &zero_cfg()).unwrap();
    let auto_ids: Vec<&String> = auto.scopes.keys().collect();
    let zero_ids: Vec<&String> = zero.scopes.keys().collect();
    assert_eq!(
        auto_ids, zero_ids,
        "scope sets differ between mela and melao"
    );
    assert_eq!(auto.scopes.len(), 11);
    for (id, a) in &auto.scopes {
        let z = &zero.scopes[id];
        assert_eq!(
            (a.span.start_line, a.span.end_line),
            (z.span.start_line, z.span.end_line),
            "span mismatch for `{id}`"
        );
        assert_eq!(a.computed_hash, z.computed_hash, "hash mismatch for `{id}`");
    }
}

#[test]
fn zero_mode_hashes_typescript_expression_continuations() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();
    let rel = "amount.ts";
    write(
        root,
        rel,
        "let later = 1\n// @scope demo.amount\n// Computes the amount.\nexport const amount = 40\n  + 2\n  * 3\n++later\n",
    );
    let auto = MelaConfig::default();
    let zero = zero_cfg();
    assert_eq!(span_of(root, &zero, "demo.amount"), (2, 6));
    assert_eq!(
        hash_of(root, &auto, "demo.amount"),
        hash_of(root, &zero, "demo.amount")
    );
    assert_eq!(hash_write(root, &zero), 1);

    let recorded = read(root, rel);
    write(root, rel, recorded.replace("+ 2", "+ 3"));
    for cfg in [&auto, &zero] {
        let index = ProjectIndex::build(root, &[], cfg).unwrap();
        let report = validate_project(&index, cfg, true);
        assert!(
            !report.valid,
            "stale hash accepted in {:?}",
            cfg.language.mode
        );
    }

    write(root, rel, recorded.replace("++later", "--later"));
    for cfg in [&auto, &zero] {
        assert_valid(root, cfg);
    }
}

#[test]
fn zero_mode_masks_nested_template_literals_like_tree_sitter() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();
    write(
        root,
        "b.ts",
        "// @scope.begin t.blk\n// Block.\nconst tpl = `line ${ `nested // @ref fake.x sha256:1111111111111111` } end\n// @scope fake.inside\n`;\n// @scope.end\n",
    );
    for cfg in [MelaConfig::default(), zero_cfg()] {
        let idx = ProjectIndex::build(root, &[], &cfg).unwrap();
        let ids: Vec<&String> = idx.scopes.keys().collect();
        assert_eq!(ids, vec!["t.blk"], "({:?})", cfg.language.mode);
        assert!(idx.references.is_empty());
    }
}

// ---------------------------------------------------------------------------
// AST symbol visibility
// ---------------------------------------------------------------------------

#[test]
fn ast_symbol_visibility_respects_private_members_and_restricted_pub() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();
    write(
        root,
        "c.ts",
        "export class C {\n  #run() {}\n  private retry() {}\n  protected hook() {}\n  public open() {}\n  plain() {}\n}\n",
    );
    write(
        root,
        "v.rs",
        "pub fn api() {}\npub(crate) fn internal() {}\npub(super) fn parent_only() {}\nfn private() {}\n",
    );
    write(
        root,
        "m.py",
        "def pub_py():\n    return 1\n\ndef _priv_py():\n    return 2\n\ndef __mangled_py():\n    return 3\n",
    );
    let cfg = MelaConfig::default();
    let idx = ProjectIndex::build(root, &[], &cfg).unwrap();
    let vis: BTreeMap<&str, bool> = idx
        .symbols
        .iter()
        .map(|s| (s.name.as_str(), s.is_public))
        .collect();
    assert_eq!(vis.get("#run"), Some(&false), "{vis:?}");
    assert_eq!(vis.get("retry"), Some(&false));
    assert_eq!(vis.get("hook"), Some(&false));
    assert_eq!(vis.get("open"), Some(&true));
    assert_eq!(vis.get("plain"), Some(&true));
    assert_eq!(vis.get("api"), Some(&true));
    assert_eq!(vis.get("internal"), Some(&false));
    assert_eq!(vis.get("parent_only"), Some(&false));
    assert_eq!(vis.get("private"), Some(&false));
    assert_eq!(vis.get("pub_py"), Some(&true));
    assert_eq!(vis.get("_priv_py"), Some(&false));
    assert_eq!(vis.get("__mangled_py"), Some(&false));
}

#[test]
fn duplicate_scope_id_in_same_file_is_reported_and_never_clobbered() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();
    let src = "# @scope.begin d.x\n# @hash sha256:0000000000000000\n# First.\na = 1\n# @scope.end\n# @scope.begin d.x\n# @hash sha256:1111111111111111\n# Second.\nb = 2\n# @scope.end\n";
    write(root, "d.py", src);
    let cfg = MelaConfig::default();
    let idx = ProjectIndex::build(root, &[], &cfg).unwrap();
    assert!(
        idx.scan_diagnostics
            .iter()
            .any(|d| d.code == DiagnosticCode::DuplicateScopeId && d.line == Some(6))
    );
    hash_write(root, &cfg);
    let out = read(root, "d.py");
    assert!(out.contains("# @hash sha256:1111111111111111"), "{out}");
    assert!(!out.contains("sha256:0000000000000000"), "{out}");
}

#[test]
fn clean_intent_lines_never_panics_on_mixed_unicode_whitespace() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();
    write(
        root,
        "uni.py",
        "# @scope u.intent\n#   ASCII indented line\n#\u{3000}Full-width space line\ndef f():\n    return 1\n",
    );
    let cfg = MelaConfig::default();
    let idx = ProjectIndex::build(root, &[], &cfg).unwrap();
    let intent = &idx.scopes["u.intent"].intent;
    assert!(intent.contains("ASCII indented line"), "{intent:?}");
    assert!(intent.contains("Full-width space line"), "{intent:?}");
}

#[test]
fn hash_write_replaces_closing_block_comment_hash_without_stripping_delimiter() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();
    write(
        root,
        "close_hash.js",
        "/* @scope.begin js.close\n * Intent line\n * @hash pending */\nfunction closeIt() {}\n/* @scope.end */\n",
    );
    write(
        root,
        "close_hash.md",
        "<!-- @scope.begin spec.close\n  @hash pending -->\nBody.\n<!-- @scope.end -->\n",
    );
    let cfg = MelaConfig::default();
    assert_eq!(hash_write(root, &cfg), 2);
    let js = read(root, "close_hash.js");
    let js_hash_line = js.lines().nth(2).unwrap();
    assert!(
        js_hash_line.starts_with(" * @hash sha256:") && js_hash_line.ends_with(" */"),
        "{js}"
    );
    let md = read(root, "close_hash.md");
    let md_hash_line = md.lines().nth(1).unwrap();
    assert!(
        md_hash_line.starts_with("  @hash sha256:") && md_hash_line.ends_with(" -->"),
        "{md}"
    );
    assert_eq!(hash_write(root, &cfg), 0);
    assert_valid(root, &cfg);
}

#[test]
fn directive_whitespace_boundary_and_ref_ignore_reason_suffix() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();
    write(
        root,
        "svc.rs",
        "// @scope svc.helper\n// Helper.\npub fn helper() {}\n\n// @scope svc.serve\n// Serve.\npub fn serve_http() {}\n\n// @scope svc.caller\n// @ref.ignore helper : intentional internal helper call\n// Caller.\npub fn caller() {\n    let _x = 1; // @refactor later\n    helper();\n    serve_http(); // @ref.ignore serve_http : stdlib handler hook\n}\n",
    );
    let mut cfg = MelaConfig::default();
    cfg.validation.unreferenced_call_severity = meta_lang::config::RuleSeverity::Error;
    hash_write(root, &cfg);
    let idx = ProjectIndex::build(root, &[], &cfg).unwrap();
    assert!(
        idx.references.is_empty(),
        "`// @refactor` must not parse as `@ref`: {:?}",
        idx.references
    );
    assert_valid(root, &cfg);
}

#[test]
fn markdown_inline_triple_backticks_and_whole_file_final_line_intent() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();
    write(
        root,
        "SPEC.MD",
        "<!-- @scope.file spec.inline_ticks -->\n<!-- @hash pending -->\nRun ```mela check``` to validate specs.\n<!-- @ref default code.runner sha256:0000000000000000 -->\nFinal prose line without trailing fence.",
    );
    write(
        root,
        "runner.rs",
        "// @scope code.runner\n// Runner.\npub fn run() {}\n",
    );
    let cfg = MelaConfig::default();
    hash_write(root, &cfg);
    let runner_hash = hash_of(root, &cfg, "code.runner");
    let spec_updated = read(root, "SPEC.MD").replace("sha256:0000000000000000", &runner_hash);
    write(root, "SPEC.MD", spec_updated);

    let idx = ProjectIndex::build(root, &[], &cfg).unwrap();
    assert_eq!(
        idx.references.len(),
        1,
        "inline triple backticks masked subsequent @ref!"
    );
    let spec_intent = &idx.scopes["spec.inline_ticks"].intent;
    assert!(
        spec_intent.ends_with("Final prose line without trailing fence."),
        "final line dropped from @scope.file markdown intent: {spec_intent:?}"
    );
    assert_valid(root, &cfg);
}

#[test]
fn rust_lifetime_struct_backtick_char_raw_c_string_and_empty_block_comment() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();
    let src = |h: &str| {
        format!(
            "/**/\n// @scope rs.cfg\n// Lifetime struct.\npub struct Config<'a> {{\n    pub name: &'a str,\n}}\n\n// @scope rs.lex\n// Lexical edge cases.\n/**/ pub fn lex<'a>(s: &'a str) -> usize {{\n    let _bt = '`';\n    let _bbt = b'`';\n    let _br = br#\"\n// @scope fake.br\n\"#;\n    let _cr = cr#\"\n// @scope fake.cr\n\"#;\n    let _ = s; callee() // @ref default rs.callee {h}\n}}\n\n// @scope rs.callee\n// Callee.\npub fn callee() -> usize {{ 1 }}\n"
        )
    };
    write(root, "edge.rs", src("sha256:1111111111111111"));

    let auto = ProjectIndex::build(root, &[], &MelaConfig::default()).unwrap();
    let zero = ProjectIndex::build(root, &[], &zero_cfg()).unwrap();
    assert_eq!(auto.scopes.len(), 3, "{:?}", auto.scopes.keys());
    assert_eq!(zero.scopes.len(), 3, "{:?}", zero.scopes.keys());
    for id in ["rs.cfg", "rs.lex", "rs.callee"] {
        assert_eq!(
            (
                auto.scopes[id].span.start_line,
                auto.scopes[id].span.end_line
            ),
            (
                zero.scopes[id].span.start_line,
                zero.scopes[id].span.end_line
            ),
            "span mismatch on `{id}`"
        );
        assert_eq!(
            auto.scopes[id].computed_hash, zero.scopes[id].computed_hash,
            "hash mismatch on `{id}`"
        );
    }
    assert_eq!(auto.references.len(), 1);
    assert_eq!(zero.references.len(), 1);

    let h1 = auto.scopes["rs.lex"].computed_hash.clone();
    write(root, "edge.rs", src("sha256:2222222222222222"));
    assert_eq!(hash_of(root, &MelaConfig::default(), "rs.lex"), h1);
    assert_eq!(hash_of(root, &zero_cfg(), "rs.lex"), h1);
}

#[test]
fn multiline_literal_midline_close_block_comment_close_and_empty_normalize_edges() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();

    // 1. Bug 1.1 + 2.1: multiline template closing mid-line with inline `@ref`
    let ts_src = |ref_hash: &str| {
        format!(
            "// @scope ui.render\n// Render HTML.\nexport function render(html: string): string {{ return html; }}\n\n\
             // @scope ui.page\n// Render greeting page.\nexport function page(): string {{\n  return render(`\n    <h1>Hello</h1>\n  `); // @ref default ui.render {ref_hash}\n}}\n"
        )
    };
    write(root, "page.ts", ts_src("sha256:1111111111111111"));

    // 2. Bug 2.2 + 2.3: code + inline `@ref` after closing multiline `*/`, and Markdown prose after `<!-- @hash -->`
    let rs_src = |ref_hash: &str| {
        format!(
            "// @scope auth.verify\n// Verify.\npub fn verify() -> bool {{ true }}\n\n\
             // @scope caller.run\n// Run caller.\npub fn run() -> bool {{\n    /* multi-line\n       note */ verify() // @ref default auth.verify {ref_hash}\n}}\n"
        )
    };
    write(root, "run.rs", rs_src("sha256:1111111111111111"));

    write(
        root,
        "spec_a.md",
        "<!-- @scope.begin spec.inline_hash -->\n<!-- @hash sha256:0000000000000000 --> Endpoints MUST reject expired tokens.\n<!-- @scope.end -->\n",
    );

    let cfg = MelaConfig::default();
    let idx1 = ProjectIndex::build(root, &[], &cfg).unwrap();
    assert_eq!(
        idx1.references
            .iter()
            .filter(|r| r.target == "ui.render")
            .count(),
        1,
        "inline @ref after multiline template literal close must be scanned"
    );
    assert_eq!(
        idx1.references
            .iter()
            .filter(|r| r.target == "auth.verify")
            .count(),
        1,
        "inline @ref after closing multiline block comment must be scanned"
    );
    let page_h1 = idx1.scopes["ui.page"].computed_hash.clone();
    let run_h1 = idx1.scopes["caller.run"].computed_hash.clone();
    let spec_h1 = idx1.scopes["spec.inline_hash"].computed_hash.clone();

    // Updating `@ref` hashes on those lines MUST NOT mutate `ScopeHash`
    write(root, "page.ts", ts_src("sha256:2222222222222222"));
    write(root, "run.rs", rs_src("sha256:2222222222222222"));
    write(
        root,
        "spec_a.md",
        "<!-- @scope.begin spec.inline_hash -->\n<!-- @hash sha256:0000000000000000 --> Endpoints MAY accept expired tokens.\n<!-- @scope.end -->\n",
    );
    assert_eq!(hash_of(root, &cfg, "ui.page"), page_h1);
    assert_eq!(hash_of(root, &zero_cfg(), "ui.page"), page_h1);
    assert_eq!(hash_of(root, &cfg, "caller.run"), run_h1);
    assert_ne!(
        hash_of(root, &cfg, "spec.inline_hash"),
        spec_h1,
        "prose after `<!-- @hash ... -->` on same line must affect ScopeHash"
    );

    // 3. Bug D1: when every line in a span is omitted (e.g. only `@hash`), `Normalize` returns `""` (not `"\n"`)
    let hash_only_src = "// @scope.file empty.mod\n// @hash sha256:0000000000000000\n";
    let mut synthetic_scope = meta_lang::scanner::scan_file("empty.rs", hash_only_src)
        .scopes
        .pop()
        .unwrap();
    synthetic_scope.span.start_line = 2;
    synthetic_scope.span.end_line = 2;
    assert_eq!(
        meta_lang::hash::normalize_scope_content(hash_only_src, &synthetic_scope, &[], &cfg),
        ""
    );

    // 4. Bug 1.2: consecutive `@ref.begin` without `@ref.end` emits `RefUnclosed`
    let scan = meta_lang::scanner::scan_file(
        "unclosed.py",
        "# @scope app.run\n# Run.\ndef run():\n    # @ref.begin a.one sha256:1111111111111111\n    first()\n    # @ref.begin a.two sha256:2222222222222222\n    second()\n    # @ref.end\n",
    );
    assert!(
        scan.diagnostics
            .iter()
            .any(|d| d.code == DiagnosticCode::RefUnclosed),
        "expected RefUnclosed on overwritten @ref.begin: {:?}",
        scan.diagnostics
    );
}

#[test]
fn go_grouped_types_and_zero_single_line_python_go_ts_parity() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();

    // Bug 4.1 + Bug 3.1 + Bug 5.1: Go grouped `type (...)`, `type Alias = ...`, and `const` above `@scope`
    write(
        root,
        "types.go",
        "package auth\n\n\
         // @scope auth.DefaultTimeout\n\
         // Default timeout seconds.\n\
         const DefaultTimeout = 30\n\n\
         type (\n\
             // @scope auth.Token\n\
             // Signed token.\n\
             Token string\n\n\
             // @scope auth.UserID\n\
             // Canonical user identifier.\n\
             UserID = string\n\n\
             // @scope auth.Claims\n\
             // JWT claims.\n\
             Claims struct {\n\
                 Sub string\n\
             }\n\
         )\n",
    );

    // Bug 5.1: Python single-line `class ...: pass`, `def ...: return ...`, and top-level constant
    write(
        root,
        "defs.py",
        "# @scope py.MAX_RETRIES\n# Retry cap.\nMAX_RETRIES = 3\n\n\
         # @scope py.AuthError\n# Base error.\nclass AuthError(Exception): pass\n\n\
         # @scope py.ident\n# Identity.\ndef ident(x: int) -> int: return x\n",
    );

    let auto = ProjectIndex::build(root, &[], &MelaConfig::default()).unwrap();
    let zero = ProjectIndex::build(root, &[], &zero_cfg()).unwrap();

    assert_eq!(auto.scopes["auth.DefaultTimeout"].span.end_line, 5);
    assert_eq!(zero.scopes["auth.DefaultTimeout"].span.end_line, 5);
    assert_eq!(auto.scopes["auth.Token"].span.end_line, 10);
    assert_eq!(
        auto.scopes["auth.UserID"].symbol_name.as_deref(),
        Some("UserID")
    );
    assert_eq!(auto.scopes["auth.UserID"].span.end_line, 14);
    assert_eq!(auto.scopes["auth.Claims"].span.end_line, 20);

    for id in ["py.MAX_RETRIES", "py.AuthError", "py.ident"] {
        assert_eq!(
            auto.scopes[id].span.end_line, zero.scopes[id].span.end_line,
            "Python single-line span parity failed for `{id}`"
        );
        assert_eq!(
            auto.scopes[id].computed_hash, zero.scopes[id].computed_hash,
            "Python single-line hash parity failed for `{id}`"
        );
    }
}
