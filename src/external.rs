// @scope.file core.external
// @hash sha256:863d3ff5df01ea56
// @implements spec.architecture sha256:d279535e138ccd5f
// Parses Cargo, Python, Node, and Go manifests/lockfiles to verify `@ref pkg@ver`.

use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ExternalDepsIndex {
    /// Lowercased package name -> list of detected version strings and source manifest
    pub packages: HashMap<String, Vec<(String, String)>>,
    /// Workspace/local package names declared by manifests in this repo (`package.json`, `Cargo.toml`, `go.mod`).
    #[serde(default)]
    pub local_packages: BTreeSet<String>,
    pub has_any_manifest: bool,
}

impl ExternalDepsIndex {
    pub fn scan_root(root: &Path) -> Self {
        Self::scan_root_with_files(root, &[])
    }

    pub fn scan_root_with_files(root: &Path, files: &[PathBuf]) -> Self {
        let mut idx = ExternalDepsIndex::default();

        // 1. Cargo.lock & Cargo.toml
        let cargo_lock = root.join("Cargo.lock");
        if cargo_lock.is_file()
            && let Ok(text) = fs::read_to_string(&cargo_lock)
        {
            idx.has_any_manifest = true;
            parse_cargo_lock(&text, &mut idx);
        }
        let cargo_toml = root.join("Cargo.toml");
        if cargo_toml.is_file()
            && let Ok(text) = fs::read_to_string(&cargo_toml)
        {
            idx.has_any_manifest = true;
            parse_cargo_toml(&text, &mut idx);
        }

        // 2. package.json
        let pkg_json = root.join("package.json");
        if pkg_json.is_file()
            && let Ok(text) = fs::read_to_string(&pkg_json)
        {
            idx.has_any_manifest = true;
            parse_package_json(&text, &mut idx);
        }

        // 3. requirements.txt & pyproject.toml
        let req_txt = root.join("requirements.txt");
        if req_txt.is_file()
            && let Ok(text) = fs::read_to_string(&req_txt)
        {
            idx.has_any_manifest = true;
            parse_requirements_txt(&text, &mut idx);
        }
        let pyproject = root.join("pyproject.toml");
        if pyproject.is_file()
            && let Ok(text) = fs::read_to_string(&pyproject)
        {
            idx.has_any_manifest = true;
            parse_pyproject_toml(&text, &mut idx);
        }

        // 4. go.mod
        let go_mod = root.join("go.mod");
        if go_mod.is_file()
            && let Ok(text) = fs::read_to_string(&go_mod)
        {
            idx.has_any_manifest = true;
            parse_go_mod(&text, &mut idx);
        }

        // 5. Discover workspace/subpackage names from scanned manifests (for import-scope classification)
        for path in files {
            let Some(fname) = path.file_name().and_then(|s| s.to_str()) else {
                continue;
            };
            match fname {
                "package.json" => {
                    if let Ok(text) = fs::read_to_string(path)
                        && let Ok(val) = serde_json::from_str::<serde_json::Value>(&text)
                        && let Some(name) = val.get("name").and_then(|v| v.as_str())
                    {
                        idx.add_local_package(name);
                    }
                }
                "Cargo.toml" => {
                    if let Ok(text) = fs::read_to_string(path)
                        && let Ok(val) = toml::from_str::<toml::Value>(&text)
                        && let Some(name) = val
                            .get("package")
                            .and_then(|p| p.get("name"))
                            .and_then(|v| v.as_str())
                    {
                        idx.add_local_package(name);
                        idx.add_local_package(&name.replace('-', "_"));
                    }
                }
                "go.mod" => {
                    if let Ok(text) = fs::read_to_string(path) {
                        for raw_line in text.lines() {
                            let line = raw_line.split("//").next().unwrap_or("").trim();
                            if let Some(rest) = line.strip_prefix("module ") {
                                let mod_path = rest.trim().trim_matches('"');
                                if !mod_path.is_empty() {
                                    idx.add_local_package(mod_path);
                                }
                                break;
                            }
                        }
                    }
                }
                _ => {}
            }
        }

        idx
    }

    pub fn add_local_package(&mut self, name: &str) {
        let trimmed = name.trim();
        if !trimmed.is_empty() {
            self.local_packages.insert(trimmed.to_string());
        }
    }

    pub fn add(&mut self, name: &str, version: &str, source: &str) {
        let key = normalize_pkg_key(name);
        let spec = normalize_manifest_spec(version);
        if key.is_empty() || spec.is_empty() {
            return;
        }
        let entry = self.packages.entry(key).or_default();
        if !entry.iter().any(|(v, _)| v == &spec) {
            entry.push((spec, source.to_string()));
        }
    }

    /// Returns `Ok(Some(matched_ver))` if verified, `Ok(None)` if package not in manifests,
    /// or `Err((found_versions, manifest_source))` on version mismatch.
    pub fn verify(
        &self,
        pkg: &str,
        declared_ver: &str,
    ) -> Result<Option<String>, (String, String)> {
        let key = normalize_pkg_key(pkg);
        let entries = self.packages.get(&key).or_else(|| {
            let mut prefix = key.as_str();
            while let Some((parent, _)) = prefix.rsplit_once('/') {
                if let Some(found) = self.packages.get(parent) {
                    return Some(found);
                }
                prefix = parent;
            }
            None
        });
        let Some(entries) = entries else {
            return Ok(None);
        };
        let decl = clean_version_spec(declared_ver);
        for (actual, _src) in entries {
            if versions_compatible(&decl, actual) {
                return Ok(Some(clean_display_spec(actual)));
            }
        }
        let found_list = entries
            .iter()
            .map(|(v, _)| v.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        let src = entries
            .first()
            .map(|(_, s)| s.clone())
            .unwrap_or_else(|| "manifest".to_string());
        Err((found_list, src))
    }
}

fn normalize_pkg_key(name: &str) -> String {
    name.trim().to_ascii_lowercase().replace(['_', '.'], "-")
}

fn clean_version_spec(v: &str) -> String {
    v.trim()
        .trim_start_matches(['^', '~', '=', '>', '<', '!', 'v', 'V'])
        .trim()
        .to_string()
}

fn normalize_manifest_spec(v: &str) -> String {
    let trimmed = v.trim();
    if !trimmed.chars().any(|c| c.is_ascii_digit()) {
        return String::new();
    }
    if let Some(rest) = trimmed
        .strip_prefix("===")
        .or_else(|| trimmed.strip_prefix("=="))
        .or_else(|| {
            trimmed
                .strip_prefix('=')
                .filter(|r| !r.starts_with(['=', '>', '<']))
        })
    {
        let bare = clean_version_spec(rest);
        if bare.starts_with(|c: char| c.is_ascii_digit()) {
            return bare;
        }
        return String::new();
    }
    if let Some(rest) = trimmed.strip_prefix(['v', 'V'])
        && rest.starts_with(|c: char| c.is_ascii_digit())
    {
        return rest.to_string();
    }
    if trimmed.starts_with(['^', '~', '>', '<', '!'])
        || trimmed.starts_with(|c: char| c.is_ascii_digit())
    {
        return trimmed.to_string();
    }
    String::new()
}

fn clean_display_spec(spec: &str) -> String {
    let first = spec.split("||").next().unwrap_or(spec);
    let first = first.split(',').next().unwrap_or(first).trim();
    let cleaned = clean_version_spec(first);
    if cleaned.is_empty() {
        spec.to_string()
    } else {
        cleaned
    }
}

fn exact_or_prefix_match(declared: &str, bound: &str) -> bool {
    if declared == bound {
        return true;
    }
    if let Some(stem) = bound.strip_suffix(".*") {
        return declared == stem
            || declared
                .strip_prefix(stem)
                .is_some_and(|r| r.starts_with('.'));
    }
    // Allow prefix major or major.minor match: e.g. `1.0` matches `1.0.229`, `1` matches `1.4.2`
    if let Some(rest) = bound.strip_prefix(declared)
        && (rest.starts_with('.') || rest.starts_with('-') || rest.starts_with('+'))
    {
        return true;
    }
    if let Some(rest) = declared.strip_prefix(bound)
        && rest.starts_with('.')
    {
        return true;
    }
    false
}

fn parse_semver_parts(v: &str) -> Option<(u64, Option<u64>, Option<u64>)> {
    let core = v
        .trim()
        .trim_start_matches(['v', 'V'])
        .split(['-', '+'])
        .next()
        .unwrap_or("");
    let mut it = core.split('.');
    let maj = it.next()?.parse::<u64>().ok()?;
    let min = match it.next() {
        None | Some("*") | Some("x") | Some("X") => None,
        Some(s) => Some(s.parse::<u64>().ok()?),
    };
    let pat = match it.next() {
        None | Some("*") | Some("x") | Some("X") => None,
        Some(s) => Some(s.parse::<u64>().ok()?),
    };
    Some((maj, min, pat))
}

fn semver_tuple(v: &str) -> Option<(u64, u64, u64)> {
    let (maj, min, pat) = parse_semver_parts(v)?;
    Some((maj, min.unwrap_or(0), pat.unwrap_or(0)))
}

fn split_and_clauses(branch: &str) -> Vec<&str> {
    let mut out = Vec::new();
    for part in branch.split(',') {
        let p = part.trim();
        if p.is_empty() {
            continue;
        }
        // Split space-separated npm range intersections like `>=18.0.0 <19.0.0`
        let mut sub_start = 0usize;
        let bytes = p.as_bytes();
        let mut i = 0usize;
        while i < bytes.len() {
            if bytes[i].is_ascii_whitespace() {
                let mut j = i;
                while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                    j += 1;
                }
                if j < bytes.len() && matches!(bytes[j], b'>' | b'<' | b'=' | b'~' | b'^' | b'!') {
                    let seg = p[sub_start..i].trim();
                    if !seg.is_empty() {
                        out.push(seg);
                    }
                    sub_start = j;
                    i = j;
                    continue;
                }
            }
            i += 1;
        }
        let tail = p[sub_start..].trim();
        if !tail.is_empty() {
            out.push(tail);
        }
    }
    out
}

fn clause_matches(declared: &str, clause: &str) -> bool {
    let c = clause.trim();
    if c.is_empty() || c == "*" {
        return true;
    }
    if let Some(rest) = c.strip_prefix("!=") {
        let b = clean_version_spec(rest);
        return declared != b
            && !declared
                .strip_prefix(&b)
                .is_some_and(|r| r.starts_with('.'));
    }
    if let Some(rest) = c.strip_prefix("~=") {
        let b = clean_version_spec(rest);
        if exact_or_prefix_match(declared, &b) {
            return true;
        }
        if let (Some((dmaj, dmin, dpat)), Some((bmaj, bmin, bpat))) =
            (semver_tuple(declared), parse_semver_parts(&b))
        {
            let lower = (bmaj, bmin.unwrap_or(0), bpat.unwrap_or(0));
            if (dmaj, dmin, dpat) < lower {
                return false;
            }
            return if bpat.is_some() {
                dmaj == bmaj && Some(dmin) == bmin
            } else {
                dmaj == bmaj
            };
        }
        return false;
    }
    if let Some(rest) = c.strip_prefix(">=") {
        let b = clean_version_spec(rest);
        if exact_or_prefix_match(declared, &b) {
            return true;
        }
        if let (Some(dt), Some(bt)) = (semver_tuple(declared), semver_tuple(&b)) {
            return dt >= bt;
        }
        return false;
    }
    if let Some(rest) = c.strip_prefix("<=") {
        let b = clean_version_spec(rest);
        if exact_or_prefix_match(declared, &b) {
            return true;
        }
        if let (Some(dt), Some(bt)) = (semver_tuple(declared), semver_tuple(&b)) {
            return dt <= bt;
        }
        return false;
    }
    if let Some(rest) = c.strip_prefix('>') {
        let b = clean_version_spec(rest);
        if let (Some(dt), Some(bt)) = (semver_tuple(declared), semver_tuple(&b)) {
            return dt > bt;
        }
        return false;
    }
    if let Some(rest) = c.strip_prefix('<') {
        let b = clean_version_spec(rest);
        if let (Some(dt), Some(bt)) = (semver_tuple(declared), semver_tuple(&b)) {
            return dt < bt;
        }
        return false;
    }
    if let Some(rest) = c.strip_prefix('^') {
        let b = clean_version_spec(rest);
        if exact_or_prefix_match(declared, &b) {
            return true;
        }
        if let (Some((dmaj, dmin, dpat)), Some((bmaj, bmin, bpat))) =
            (semver_tuple(declared), parse_semver_parts(&b))
        {
            let lower = (bmaj, bmin.unwrap_or(0), bpat.unwrap_or(0));
            if (dmaj, dmin, dpat) < lower {
                return false;
            }
            if bmaj > 0 {
                return dmaj == bmaj;
            }
            if let Some(min) = bmin {
                if min > 0 {
                    return dmaj == 0 && dmin == min;
                }
                if let Some(pat) = bpat {
                    return dmaj == 0 && dmin == 0 && dpat == pat;
                }
            }
            return dmaj == 0;
        }
        return false;
    }
    if let Some(rest) = c.strip_prefix('~') {
        let b = clean_version_spec(rest);
        if exact_or_prefix_match(declared, &b) {
            return true;
        }
        if let (Some((dmaj, dmin, dpat)), Some((bmaj, bmin, bpat))) =
            (semver_tuple(declared), parse_semver_parts(&b))
        {
            let lower = (bmaj, bmin.unwrap_or(0), bpat.unwrap_or(0));
            if (dmaj, dmin, dpat) < lower {
                return false;
            }
            return if let Some(min) = bmin {
                dmaj == bmaj && dmin == min
            } else {
                dmaj == bmaj
            };
        }
        return false;
    }
    let b = clean_version_spec(c);
    exact_or_prefix_match(declared, &b)
}

fn versions_compatible(declared: &str, actual: &str) -> bool {
    if declared == actual {
        return true;
    }
    for branch in actual.split("||") {
        let clauses = split_and_clauses(branch);
        if !clauses.is_empty() && clauses.iter().all(|c| clause_matches(declared, c)) {
            return true;
        }
    }
    false
}

fn parse_cargo_lock(text: &str, idx: &mut ExternalDepsIndex) {
    if let Ok(val) = toml::from_str::<toml::Value>(text)
        && let Some(pkgs) = val.get("package").and_then(|p| p.as_array())
    {
        for pkg in pkgs {
            if let (Some(name), Some(ver)) = (
                pkg.get("name").and_then(|v| v.as_str()),
                pkg.get("version").and_then(|v| v.as_str()),
            ) {
                idx.add(name, ver, "Cargo.lock");
            }
        }
    }
}

fn parse_cargo_toml(text: &str, idx: &mut ExternalDepsIndex) {
    let Ok(val) = toml::from_str::<toml::Value>(text) else {
        return;
    };
    if let Some(name) = val
        .get("package")
        .and_then(|p| p.get("name"))
        .and_then(|v| v.as_str())
    {
        idx.add_local_package(name);
        idx.add_local_package(&name.replace('-', "_"));
    }
    for sec in ["dependencies", "dev-dependencies", "build-dependencies"] {
        if let Some(tbl) = val.get(sec).and_then(|v| v.as_table()) {
            extract_cargo_dep_table(tbl, idx);
        }
    }
    if let Some(ws_deps) = val
        .get("workspace")
        .and_then(|w| w.get("dependencies"))
        .and_then(|d| d.as_table())
    {
        extract_cargo_dep_table(ws_deps, idx);
    }
}

fn extract_cargo_dep_table(tbl: &toml::map::Map<String, toml::Value>, idx: &mut ExternalDepsIndex) {
    for (name, spec) in tbl {
        if let Some(ver) = spec.as_str() {
            idx.add(name, ver, "Cargo.toml");
        } else if let Some(ver) = spec.get("version").and_then(|v| v.as_str()) {
            idx.add(name, ver, "Cargo.toml");
        }
    }
}

fn parse_package_json(text: &str, idx: &mut ExternalDepsIndex) {
    let Ok(val) = serde_json::from_str::<serde_json::Value>(text) else {
        return;
    };
    if let Some(name) = val.get("name").and_then(|v| v.as_str()) {
        idx.add_local_package(name);
    }
    for sec in ["dependencies", "devDependencies", "peerDependencies"] {
        if let Some(obj) = val.get(sec).and_then(|v| v.as_object()) {
            for (name, ver) in obj {
                if let Some(v_str) = ver.as_str() {
                    idx.add(name, v_str, "package.json");
                }
            }
        }
    }
}

fn parse_pep508_dep(raw: &str, source: &str, idx: &mut ExternalDepsIndex) {
    let without_marker = raw.split(';').next().unwrap_or("").trim();
    let without_opts = without_marker
        .split(" --")
        .next()
        .unwrap_or(without_marker)
        .trim();
    if without_opts.is_empty()
        || without_opts.starts_with('-')
        || without_opts.contains("://")
        || without_opts.starts_with("git+")
    {
        return;
    }
    let without_url = without_opts
        .split(" @ ")
        .next()
        .unwrap_or(without_opts)
        .trim();
    let Some(op_pos) = without_url.find(['=', '~', '>', '<', '!']) else {
        return;
    };
    let pkg_raw = &without_url[..op_pos];
    let spec_raw = without_url[op_pos..].trim();
    let pkg_clean = pkg_raw.split('[').next().unwrap_or(pkg_raw).trim();
    if !pkg_clean.is_empty() && !spec_raw.is_empty() {
        idx.add(pkg_clean, spec_raw, source);
    }
}

fn parse_requirements_txt(text: &str, idx: &mut ExternalDepsIndex) {
    for raw_line in text.lines() {
        let line = raw_line.split('#').next().unwrap_or("").trim();
        if line.is_empty() || line.starts_with('-') {
            continue;
        }
        parse_pep508_dep(line, "requirements.txt", idx);
    }
}

fn parse_pyproject_toml(text: &str, idx: &mut ExternalDepsIndex) {
    let Ok(val) = toml::from_str::<toml::Value>(text) else {
        return;
    };
    if let Some(deps) = val
        .get("project")
        .and_then(|p| p.get("dependencies"))
        .and_then(|d| d.as_array())
    {
        for dep in deps {
            if let Some(s) = dep.as_str() {
                parse_pep508_dep(s, "pyproject.toml", idx);
            }
        }
    }
}

fn is_go_major_suffix(seg: &str) -> bool {
    seg.strip_prefix('v')
        .is_some_and(|digits| !digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit()))
}

fn parse_go_mod(text: &str, idx: &mut ExternalDepsIndex) {
    let mut in_require = false;
    for raw_line in text.lines() {
        let line = raw_line.split("//").next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        if !in_require && let Some(rest) = line.strip_prefix("module ") {
            let mod_path = rest.trim().trim_matches('"');
            if !mod_path.is_empty() {
                idx.add_local_package(mod_path);
            }
            continue;
        }
        if !in_require && let Some(rest) = line.strip_prefix("go ") {
            let ver = rest.split_whitespace().next().unwrap_or("");
            if !ver.is_empty() {
                idx.add("go", ver, "go.mod");
            }
            continue;
        }
        if line.starts_with("require (") || line == "require(" {
            in_require = true;
            continue;
        }
        if in_require && line == ")" {
            in_require = false;
            continue;
        }
        let body = if let Some(rest) = line.strip_prefix("require ") {
            rest.trim()
        } else if in_require {
            line
        } else {
            continue;
        };
        let mut parts = body.split_whitespace();
        if let (Some(pkg), Some(ver)) = (parts.next(), parts.next()) {
            idx.add(pkg, ver, "go.mod");
            let base_mod = match pkg.rsplit_once('/') {
                Some((parent, tail)) if is_go_major_suffix(tail) => {
                    idx.add(parent, ver, "go.mod");
                    parent
                }
                _ => pkg,
            };
            if let Some((_, short_name)) = base_mod.rsplit_once('/')
                && !short_name.is_empty()
            {
                idx.add(short_name, ver, "go.mod");
            }
        }
    }
}
