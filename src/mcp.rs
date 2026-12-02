// @scope.file core.mcp
// @hash sha256:2a51f04efb5fc3ee
// @implements spec.architecture sha256:d279535e138ccd5f
// @implements spec.brownfield sha256:4e5b07c8e9446a1f
// Built-in stdio Model Context Protocol (MCP) JSON-RPC 2.0 server (`mela mcp` / `melao mcp`) exposing Meta-lang tools, resources, and client registration config.

use std::env;
use std::io::{self, BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result};
use serde_json::{Value, json};

use crate::CLI_VERSION;

const SUPPORTED_PROTOCOL_VERSIONS: &[&str] = &["2025-06-18", "2025-03-26", "2024-11-05"];
const DEFAULT_PROTOCOL_VERSION: &str = "2024-11-05";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Framing {
    Newline,
    ContentLength,
}

/// Render a ready-to-paste `mcpServers` JSON registration snippet for MCP clients
/// (Antigravity, Claude Code, Codex, Cursor, Windsurf).
pub fn format_mcp_config(bin_name: &str, explicit_root: Option<&Path>) -> String {
    let mut args = Vec::new();
    if let Some(root) = explicit_root {
        args.push("--root".to_string());
        args.push(root.display().to_string());
    }
    args.push("mcp".to_string());

    let cfg = json!({
        "mcpServers": {
            bin_name: {
                "command": bin_name,
                "args": args
            }
        }
    });
    serde_json::to_string_pretty(&cfg).unwrap_or_else(|_| "{}".to_string())
}

/// Run the stdio MCP JSON-RPC 2.0 server until stdin reaches EOF.
pub fn run_mcp_stdio(default_root: PathBuf, force_zero: bool, bin_name: &str) -> Result<()> {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut reader = BufReader::new(stdin.lock());
    let mut writer = stdout.lock();

    while let Some((framing, payload)) = read_jsonrpc_message(&mut reader)? {
        if payload.trim().is_empty() {
            continue;
        }
        let parsed: Value = match serde_json::from_str(&payload) {
            Ok(v) => v,
            Err(err) => {
                let resp = jsonrpc_error(Value::Null, -32700, &format!("Parse error: {err}"));
                write_jsonrpc_message(&mut writer, framing, &resp)?;
                continue;
            }
        };

        if let Some(resp) = handle_request(&parsed, &default_root, force_zero, bin_name) {
            write_jsonrpc_message(&mut writer, framing, &resp)?;
        }
    }
    Ok(())
}

fn read_jsonrpc_message<R: BufRead>(reader: &mut R) -> Result<Option<(Framing, String)>> {
    let mut first_line = String::new();
    loop {
        first_line.clear();
        let n = reader.read_line(&mut first_line)?;
        if n == 0 {
            return Ok(None);
        }
        if first_line.trim().is_empty() {
            continue;
        }
        break;
    }

    // Support both standard MCP newline-delimited JSON and LSP-style Content-Length framing.
    if let Some(len_str) = first_line
        .strip_prefix("Content-Length:")
        .or_else(|| first_line.strip_prefix("content-length:"))
    {
        let content_len: usize = len_str
            .trim()
            .parse()
            .with_context(|| format!("invalid Content-Length header: {first_line:?}"))?;
        let mut header_line = String::new();
        loop {
            header_line.clear();
            let n = reader.read_line(&mut header_line)?;
            if n == 0 || header_line == "\r\n" || header_line == "\n" {
                break;
            }
        }
        let mut buf = vec![0u8; content_len];
        reader.read_exact(&mut buf)?;
        let body = String::from_utf8(buf).context("MCP message body is not valid UTF-8")?;
        return Ok(Some((Framing::ContentLength, body)));
    }

    Ok(Some((Framing::Newline, first_line)))
}

fn write_jsonrpc_message<W: Write>(
    writer: &mut W,
    framing: Framing,
    message: &Value,
) -> Result<()> {
    let encoded = serde_json::to_string(message)?;
    match framing {
        Framing::Newline => {
            writer.write_all(encoded.as_bytes())?;
            writer.write_all(b"\n")?;
        }
        Framing::ContentLength => {
            write!(writer, "Content-Length: {}\r\n\r\n", encoded.len())?;
            writer.write_all(encoded.as_bytes())?;
        }
    }
    writer.flush()?;
    Ok(())
}

fn jsonrpc_ok(id: Value, result: Value) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "result": result
    })
}

fn jsonrpc_error(id: Value, code: i64, message: &str) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": {
            "code": code,
            "message": message
        }
    })
}

fn handle_request(
    req: &Value,
    default_root: &Path,
    force_zero: bool,
    bin_name: &str,
) -> Option<Value> {
    let id = req.get("id").cloned();
    let method = req.get("method").and_then(Value::as_str).unwrap_or("");
    let params = req.get("params").cloned().unwrap_or(Value::Null);

    // Notifications (no `id`) never receive a JSON-RPC response.
    if id.is_none() || method.starts_with("notifications/") {
        return None;
    }
    let id = id.unwrap_or(Value::Null);

    match method {
        "initialize" => {
            let client_ver = params
                .get("protocolVersion")
                .and_then(Value::as_str)
                .unwrap_or(DEFAULT_PROTOCOL_VERSION);
            let negotiated = if SUPPORTED_PROTOCOL_VERSIONS.contains(&client_ver) {
                client_ver
            } else {
                DEFAULT_PROTOCOL_VERSION
            };
            Some(jsonrpc_ok(
                id,
                json!({
                    "protocolVersion": negotiated,
                    "capabilities": {
                        "tools": { "listChanged": false },
                        "resources": { "subscribe": false, "listChanged": false }
                    },
                    "serverInfo": {
                        "name": bin_name,
                        "version": CLI_VERSION
                    },
                    "instructions": format!(
                        "Use `{bin_name}` MCP tools as the primary interface for architecture navigation (`mela_context`, `mela_graph`), targeted source+contract reading (`mela_inspect` with `code: true`), full-text search with Scope/caller enrichment (`mela_search` with `text: true`), git diff blast-radius analysis (`mela_impact`), coverage tracking (`mela_status` with `summary: true`), and deterministic contract verification (`mela_hash` + `mela_check`)."
                    )
                }),
            ))
        }
        "ping" => Some(jsonrpc_ok(id, json!({}))),
        "tools/list" => Some(jsonrpc_ok(id, json!({ "tools": tool_definitions() }))),
        "tools/call" => {
            let Some(name) = params.get("name").and_then(Value::as_str) else {
                return Some(jsonrpc_error(id, -32602, "missing required `params.name`"));
            };
            let arguments = params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));
            Some(jsonrpc_ok(
                id,
                execute_tool_call(name, &arguments, default_root, force_zero),
            ))
        }
        "resources/list" => Some(jsonrpc_ok(
            id,
            json!({
                "resources": [
                    {
                        "uri": "mela://prompt",
                        "name": "Meta-lang AI Workflow Prompt",
                        "description": "Active repository AI collaboration workflow prompt (.mela/prompt.md).",
                        "mimeType": "text/markdown"
                    },
                    {
                        "uri": "mela://bootstrap",
                        "name": "Meta-lang Progressive Onboarding Prompt",
                        "description": "Progressive 100%-coverage onboarding guide (.mela/bootstrap.md).",
                        "mimeType": "text/markdown"
                    },
                    {
                        "uri": "mela://context",
                        "name": "Project Architecture Context",
                        "description": "Token-budgeted top-level Scope architecture overview (`mela context`).",
                        "mimeType": "text/plain"
                    },
                    {
                        "uri": "mela://status",
                        "name": "Project Governance & Directory Coverage Summary",
                        "description": "Sync health and directory-level coverage progress (`mela status --summary`).",
                        "mimeType": "text/plain"
                    }
                ]
            }),
        )),
        "resources/read" => {
            let Some(uri) = params.get("uri").and_then(Value::as_str) else {
                return Some(jsonrpc_error(id, -32602, "missing required `params.uri`"));
            };
            match read_resource(uri, default_root, force_zero) {
                Ok((mime, text)) => Some(jsonrpc_ok(
                    id,
                    json!({
                        "contents": [
                            {
                                "uri": uri,
                                "mimeType": mime,
                                "text": text
                            }
                        ]
                    }),
                )),
                Err(msg) => Some(jsonrpc_error(id, -32602, &msg)),
            }
        }
        _ => Some(jsonrpc_error(
            id,
            -32601,
            &format!("Method not found: {method}"),
        )),
    }
}

fn tool_definitions() -> Value {
    json!([
        {
            "name": "mela_status",
            "description": "Show Meta-lang sync health, directory-level coverage summary (`summary: true`), or untracked public symbol candidates (`untracked: true`), optionally narrowed to specific directory/file paths.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "root": { "type": "string", "description": "Optional project root directory override." },
                    "paths": { "type": "array", "items": { "type": "string" }, "description": "Optional directory or file path prefixes to filter summary/untracked output." },
                    "summary": { "type": "boolean", "description": "Aggregate coverage and untracked counts by directory." },
                    "untracked": { "type": "boolean", "description": "List untracked public symbols grouped by file." },
                    "depth": { "type": "integer", "minimum": 1, "description": "Directory grouping depth for `summary`." },
                    "all_symbols": { "type": "boolean", "description": "Include private/internal symbols when `untracked` is true." },
                    "format": { "type": "string", "enum": ["text", "json"], "description": "Output format (default: text)." }
                }
            }
        },
        {
            "name": "mela_context",
            "description": "Build a token-budgeted architecture context view for the whole repo or a specific Scope (with optional `--reverse` caller & spec tracing).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "root": { "type": "string", "description": "Optional project root directory override." },
                    "scope": { "type": "string", "description": "Optional Scope ID to center on." },
                    "depth": { "type": "integer", "minimum": 0, "description": "Traversal depth." },
                    "reverse": { "type": "boolean", "description": "Trace upstream callers and realized specs instead of downstream dependencies." },
                    "tokens": { "type": "integer", "minimum": 0, "description": "Approximate token budget (0 = unlimited)." },
                    "format": { "type": "string", "enum": ["text", "markdown", "json"], "description": "Output format (default: text)." }
                }
            }
        },
        {
            "name": "mela_inspect",
            "description": "Inspect one or more Scopes in detail: Intent, @implements, direct dependencies, callers, and optionally line-numbered source code (`code: true`), dependency details (`with_deps: true`), and caller reference-site snippets (`with_callers: true`).",
            "inputSchema": {
                "type": "object",
                "required": ["scopes"],
                "properties": {
                    "root": { "type": "string", "description": "Optional project root directory override." },
                    "scopes": { "type": "array", "items": { "type": "string" }, "minItems": 1, "description": "One or more Scope IDs to inspect." },
                    "code": { "type": "boolean", "description": "Include line-numbered source code for each inspected Scope." },
                    "with_deps": { "type": "boolean", "description": "Include direct dependency and @implements intents (plus code snippets when `code: true`)." },
                    "with_callers": { "type": "boolean", "description": "Include caller intents (plus reference-site snippets when `code: true`)." },
                    "max_lines": { "type": "integer", "minimum": 0, "description": "Maximum source lines per Scope when `code: true` (default: 120; 0 = unlimited)." },
                    "format": { "type": "string", "enum": ["text", "json"], "description": "Output format (default: text)." }
                }
            }
        },
        {
            "name": "mela_search",
            "description": "Search Scopes and AST symbols by keyword/regex (`a|b`), or full-text search all scanned files (`text: true`) with automatic enclosing Scope, Intent, @implements, callers, callees, and untracked symbol enrichment.",
            "inputSchema": {
                "type": "object",
                "required": ["query"],
                "properties": {
                    "root": { "type": "string", "description": "Optional project root directory override." },
                    "query": { "type": "string", "description": "Keyword, regex, or `a|b` alternation pattern." },
                    "text": { "type": "boolean", "description": "Enable full-text body search across all scanned files (including untracked files)." },
                    "any": { "type": "boolean", "description": "Match any whitespace-separated term (OR) instead of all terms (AND)." },
                    "context_lines": { "type": "integer", "minimum": 0, "description": "Surrounding context lines per hit when `text: true`." },
                    "limit": { "type": "integer", "minimum": 0, "description": "Max hits shown when `text: true` (default: 50; 0 = unlimited)." },
                    "format": { "type": "string", "enum": ["text", "json"], "description": "Output format (default: text)." }
                }
            }
        },
        {
            "name": "mela_impact",
            "description": "Map git diff hunks (working tree, `--staged`, or `--base <ref>`) and new untracked files onto touched Scopes, transitive downstream callers, and untracked implementation changes.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "root": { "type": "string", "description": "Optional project root directory override." },
                    "base": { "type": "string", "description": "Optional git base ref to diff against (e.g. `origin/main` or `HEAD~1`)." },
                    "staged": { "type": "boolean", "description": "Inspect only staged (`git diff --cached`) changes." },
                    "code": { "type": "boolean", "description": "Include changed-line source snippets for each touched Scope." },
                    "format": { "type": "string", "enum": ["text", "json"], "description": "Output format (default: text)." }
                }
            }
        },
        {
            "name": "mela_check",
            "description": "Validate Scope hashes, @ref / @implements hashes, AST call hints, and external package versions. Returns diagnostics with exact `file:line` snippets.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "root": { "type": "string", "description": "Optional project root directory override." },
                    "strict": { "type": "boolean", "description": "Treat configured strict rules and missing hashes as errors." },
                    "paths": { "type": "array", "items": { "type": "string" }, "description": "Optional files or directories to narrow validation reporting." },
                    "format": { "type": "string", "enum": ["text", "json"], "description": "Output format (default: text)." }
                }
            }
        },
        {
            "name": "mela_hash",
            "description": "Compute Scope hashes and optionally write updated `@hash` lines in-place (`write: true`), surfacing any stale downstream `@ref` lines for manual review.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "root": { "type": "string", "description": "Optional project root directory override." },
                    "write": { "type": "boolean", "description": "Rewrite Scope `@hash` lines in-place (never modifies `@ref` / `@implements` hashes)." },
                    "scopes": { "type": "array", "items": { "type": "string" }, "description": "Optional Scope IDs to filter." },
                    "all": { "type": "boolean", "description": "List up-to-date Scopes as well as changed Scopes." },
                    "format": { "type": "string", "enum": ["text", "json"], "description": "Output format (default: text)." }
                }
            }
        },
        {
            "name": "mela_graph",
            "description": "Render project dependency and spec topology (text tree, JSON, Mermaid, Graphviz DOT, or Markdown atlas).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "root": { "type": "string", "description": "Optional project root directory override." },
                    "scope": { "type": "string", "description": "Optional Scope ID to focus the graph around." },
                    "depth": { "type": "integer", "minimum": 0, "description": "Traversal depth." },
                    "direction": { "type": "string", "enum": ["down", "up", "both"], "description": "Traversal direction." },
                    "expand": { "type": "string", "enum": ["none", "summary", "full"], "description": "Intent expansion level in text mode." },
                    "format": { "type": "string", "enum": ["text", "json", "mermaid", "dot", "markdown"], "description": "Graph output format (default: text)." }
                }
            }
        },
        {
            "name": "mela_prompt",
            "description": "Return the active Meta-lang AI workflow prompt or the progressive full-coverage onboarding guide (`bootstrap: true`).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "root": { "type": "string", "description": "Optional project root directory override." },
                    "bootstrap": { "type": "boolean", "description": "Return the brownfield progressive onboarding guide instead of the steady-state workflow prompt." }
                }
            }
        }
    ])
}

fn invoke_self_cli(
    root: &Path,
    force_zero: bool,
    sub_args: &[String],
) -> Result<(i32, String, String)> {
    let exe = env::current_exe().context("failed to locate current mela executable")?;
    let mut cmd = Command::new(exe);
    cmd.env("NO_COLOR", "1")
        .arg("--color")
        .arg("never")
        .arg("--root")
        .arg(root);
    if force_zero {
        cmd.arg("--zero");
    }
    cmd.args(sub_args);
    let out = cmd
        .output()
        .context("failed to invoke mela CLI subcommand")?;
    let code = out.status.code().unwrap_or(1);
    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
    Ok((code, stdout, stderr))
}

fn read_resource(
    uri: &str,
    default_root: &Path,
    force_zero: bool,
) -> Result<(String, String), String> {
    let (mime, args): (&str, Vec<String>) = match uri {
        "mela://prompt" => ("text/markdown", vec!["prompt".to_string()]),
        "mela://bootstrap" => (
            "text/markdown",
            vec!["prompt".to_string(), "--bootstrap".to_string()],
        ),
        "mela://context" => ("text/plain", vec!["context".to_string()]),
        "mela://status" => (
            "text/plain",
            vec!["status".to_string(), "--summary".to_string()],
        ),
        _ => return Err(format!("Unknown resource URI: {uri}")),
    };
    let (code, stdout, stderr) = invoke_self_cli(default_root, force_zero, &args)
        .map_err(|e| format!("failed to read resource {uri}: {e}"))?;
    if code != 0 && stdout.trim().is_empty() {
        return Err(format!("resource {uri} failed: {}", stderr.trim()));
    }
    Ok((mime.to_string(), stdout))
}

fn resolve_tool_root(arguments: &Value, default_root: &Path) -> PathBuf {
    arguments
        .get("root")
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| default_root.to_path_buf())
}

fn opt_bool(arguments: &Value, key: &str) -> bool {
    arguments.get(key).and_then(Value::as_bool).unwrap_or(false)
}

fn opt_str<'a>(arguments: &'a Value, key: &str) -> Option<&'a str> {
    arguments
        .get(key)
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
}

fn opt_u64(arguments: &Value, key: &str) -> Option<u64> {
    arguments.get(key).and_then(Value::as_u64)
}

fn opt_str_array(arguments: &Value, key: &str) -> Vec<String> {
    arguments
        .get(key)
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

fn execute_tool_call(
    name: &str,
    arguments: &Value,
    default_root: &Path,
    force_zero: bool,
) -> Value {
    let root = resolve_tool_root(arguments, default_root);
    let mut args: Vec<String> = Vec::new();
    let allow_exit_1 = name == "mela_check";

    match name {
        "mela_status" => {
            args.push("status".to_string());
            if opt_bool(arguments, "summary") {
                args.push("--summary".to_string());
            }
            if opt_bool(arguments, "untracked") {
                args.push("--untracked".to_string());
            }
            if opt_bool(arguments, "all_symbols") {
                args.push("--all-symbols".to_string());
            }
            if let Some(d) = opt_u64(arguments, "depth") {
                args.push("--depth".to_string());
                args.push(d.to_string());
            }
            if let Some(fmt) = opt_str(arguments, "format") {
                args.push("--format".to_string());
                args.push(fmt.to_string());
            }
            args.extend(opt_str_array(arguments, "paths"));
        }
        "mela_context" => {
            args.push("context".to_string());
            if let Some(s) = opt_str(arguments, "scope") {
                args.push(s.to_string());
            }
            if let Some(d) = opt_u64(arguments, "depth") {
                args.push("--depth".to_string());
                args.push(d.to_string());
            }
            if opt_bool(arguments, "reverse") {
                args.push("--reverse".to_string());
            }
            if let Some(tok) = opt_u64(arguments, "tokens") {
                args.push("--tokens".to_string());
                args.push(tok.to_string());
            }
            if let Some(fmt) = opt_str(arguments, "format") {
                args.push("--format".to_string());
                args.push(fmt.to_string());
            }
        }
        "mela_inspect" => {
            let scopes = opt_str_array(arguments, "scopes");
            if scopes.is_empty() {
                return tool_error("`scopes` must be a non-empty array of Scope IDs");
            }
            args.push("inspect".to_string());
            args.extend(scopes);
            if opt_bool(arguments, "code") {
                args.push("--code".to_string());
            }
            if opt_bool(arguments, "with_deps") {
                args.push("--with-deps".to_string());
            }
            if opt_bool(arguments, "with_callers") {
                args.push("--with-callers".to_string());
            }
            if let Some(ml) = opt_u64(arguments, "max_lines") {
                args.push("--max-lines".to_string());
                args.push(ml.to_string());
            }
            if let Some(fmt) = opt_str(arguments, "format") {
                args.push("--format".to_string());
                args.push(fmt.to_string());
            }
        }
        "mela_search" => {
            let Some(query) = opt_str(arguments, "query") else {
                return tool_error("`query` must be a non-empty string");
            };
            args.push("search".to_string());
            if opt_bool(arguments, "text") {
                args.push("--text".to_string());
            }
            if opt_bool(arguments, "any") {
                args.push("--any".to_string());
            }
            if let Some(c) = opt_u64(arguments, "context_lines") {
                args.push("--context-lines".to_string());
                args.push(c.to_string());
            }
            if let Some(lim) = opt_u64(arguments, "limit") {
                args.push("--limit".to_string());
                args.push(lim.to_string());
            }
            if let Some(fmt) = opt_str(arguments, "format") {
                args.push("--format".to_string());
                args.push(fmt.to_string());
            }
            args.push(query.to_string());
        }
        "mela_impact" => {
            args.push("impact".to_string());
            if let Some(base) = opt_str(arguments, "base") {
                args.push("--base".to_string());
                args.push(base.to_string());
            }
            if opt_bool(arguments, "staged") {
                args.push("--staged".to_string());
            }
            if opt_bool(arguments, "code") {
                args.push("--code".to_string());
            }
            if let Some(fmt) = opt_str(arguments, "format") {
                args.push("--format".to_string());
                args.push(fmt.to_string());
            }
        }
        "mela_check" => {
            args.push("check".to_string());
            if opt_bool(arguments, "strict") {
                args.push("--strict".to_string());
            }
            if let Some(fmt) = opt_str(arguments, "format") {
                args.push("--format".to_string());
                args.push(fmt.to_string());
            }
            args.extend(opt_str_array(arguments, "paths"));
        }
        "mela_hash" => {
            args.push("hash".to_string());
            if opt_bool(arguments, "write") {
                args.push("--write".to_string());
            }
            if opt_bool(arguments, "all") {
                args.push("--all".to_string());
            }
            if let Some(fmt) = opt_str(arguments, "format") {
                args.push("--format".to_string());
                args.push(fmt.to_string());
            }
            args.extend(opt_str_array(arguments, "scopes"));
        }
        "mela_graph" => {
            args.push("graph".to_string());
            if let Some(s) = opt_str(arguments, "scope") {
                args.push(s.to_string());
            }
            if let Some(d) = opt_u64(arguments, "depth") {
                args.push("--depth".to_string());
                args.push(d.to_string());
            }
            if let Some(dir) = opt_str(arguments, "direction") {
                args.push("--direction".to_string());
                args.push(dir.to_string());
            }
            if let Some(exp) = opt_str(arguments, "expand") {
                args.push("--expand".to_string());
                args.push(exp.to_string());
            }
            if let Some(fmt) = opt_str(arguments, "format") {
                args.push("--format".to_string());
                args.push(fmt.to_string());
            }
        }
        "mela_prompt" => {
            args.push("prompt".to_string());
            if opt_bool(arguments, "bootstrap") {
                args.push("--bootstrap".to_string());
            }
        }
        _ => return tool_error(&format!("Unknown tool: {name}")),
    }

    match invoke_self_cli(&root, force_zero, &args) {
        Ok((code, stdout, stderr)) => {
            let is_err = if allow_exit_1 {
                code != 0 && code != 1
            } else {
                code != 0
            };
            let text = if !stdout.is_empty() && !stderr.is_empty() && is_err {
                format!("{stdout}\n{stderr}")
            } else if !stdout.is_empty() {
                stdout
            } else if !stderr.is_empty() {
                stderr
            } else {
                format!("(exit code {code})")
            };
            json!({
                "content": [{ "type": "text", "text": text }],
                "isError": is_err
            })
        }
        Err(err) => tool_error(&err.to_string()),
    }
}

fn tool_error(msg: &str) -> Value {
    json!({
        "content": [{ "type": "text", "text": msg }],
        "isError": true
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_mcp_config_with_and_without_root() {
        let plain: Value = serde_json::from_str(&format_mcp_config("mela", None)).unwrap();
        assert_eq!(plain["mcpServers"]["mela"]["command"], "mela");
        assert_eq!(plain["mcpServers"]["mela"]["args"], json!(["mcp"]));

        let rooted: Value =
            serde_json::from_str(&format_mcp_config("melao", Some(Path::new("/tmp/proj"))))
                .unwrap();
        assert_eq!(rooted["mcpServers"]["melao"]["command"], "melao");
        assert_eq!(
            rooted["mcpServers"]["melao"]["args"],
            json!(["--root", "/tmp/proj", "mcp"])
        );
    }

    #[test]
    fn reads_both_newline_and_content_length_frames() {
        let nl = b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"ping\"}\n";
        let mut r1 = BufReader::new(&nl[..]);
        let (f1, body1) = read_jsonrpc_message(&mut r1).unwrap().unwrap();
        assert_eq!(f1, Framing::Newline);
        assert!(body1.contains("\"ping\""));

        let payload = "{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"ping\"}";
        let cl = format!("Content-Length: {}\r\n\r\n{}", payload.len(), payload);
        let mut r2 = BufReader::new(cl.as_bytes());
        let (f2, body2) = read_jsonrpc_message(&mut r2).unwrap().unwrap();
        assert_eq!(f2, Framing::ContentLength);
        assert_eq!(body2, payload);
    }
}
