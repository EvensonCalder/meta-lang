// @scope.file core.external
// @hash sha256:2facbccc57d510b9
// @implements spec.architecture sha256:3a03da38dcefa943
// Parses Cargo, Python, Node, and Go manifests/lockfiles to verify `@ref pkg@ver`.

use std::collections::HashMap;
use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ExternalDepsIndex {
    /// Lowercased package name -> list of detected version strings and source manifest
    pub packages: HashMap<String, Vec<(String, String)>>,
    pub has_any_manifest: bool,
}

impl ExternalDepsIndex {
    pub fn scan_root(root: &Path) -> Self {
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

        idx
    }

    pub fn add(&mut self, name: &str, version: &str, source: &str) {
        let key = normalize_pkg_key(name);
        let clean_ver = clean_version_spec(version);
        if key.is_empty() || !clean_ver.starts_with(|c: char| c.is_ascii_digit()) {
            return;
        }
        let entry = self.packages.entry(key).or_default();
        if !entry.iter().any(|(v, _)| v == &clean_ver) {
            entry.push((clean_ver, source.to_string()));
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
        let Some(entries) = self.packages.get(&key) else {
            return Ok(None);
        };
        let decl = clean_version_spec(declared_ver);
        for (actual, _src) in entries {
            if versions_compatible(&decl, actual) {
                return Ok(Some(actual.clone()));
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

fn versions_compatible(declared: &str, actual: &str) -> bool {
    if declared == actual {
        return true;
    }
    // Allow prefix major or major.minor match: e.g. `1.0` matches `1.0.229`, `1` matches `1.4.2`
    if let Some(rest) = actual.strip_prefix(declared)
        && (rest.starts_with('.') || rest.starts_with('-') || rest.starts_with('+'))
    {
        return true;
    }
    if let Some(rest) = declared.strip_prefix(actual)
        && rest.starts_with('.')
    {
        return true;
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

fn parse_requirements_txt(text: &str, idx: &mut ExternalDepsIndex) {
    for raw_line in text.lines() {
        let line = raw_line.split('#').next().unwrap_or("").trim();
        if line.is_empty() || line.starts_with('-') {
            continue;
        }
        for sep in ["==", ">=", "~=", "<=", "!=", "="] {
            if let Some((pkg, ver)) = line.split_once(sep) {
                let pkg_clean = pkg.split('[').next().unwrap_or(pkg).trim();
                let ver_clean = ver
                    .split([',', ';'])
                    .next()
                    .unwrap_or(ver)
                    .split(" --")
                    .next()
                    .unwrap_or(ver)
                    .trim();
                idx.add(pkg_clean, ver_clean, "requirements.txt");
                break;
            }
        }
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
                for sep in ["==", ">=", "~=", "<=", "!="] {
                    if let Some((pkg, ver)) = s.split_once(sep) {
                        let pkg_clean = pkg.split('[').next().unwrap_or(pkg).trim();
                        let ver_clean = ver.split([',', ';']).next().unwrap_or(ver).trim();
                        idx.add(pkg_clean, ver_clean, "pyproject.toml");
                        break;
                    }
                }
            }
        }
    }
}

fn parse_go_mod(text: &str, idx: &mut ExternalDepsIndex) {
    let mut in_require = false;
    for raw_line in text.lines() {
        let line = raw_line.split("//").next().unwrap_or("").trim();
        if line.is_empty() {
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
        }
    }
}
