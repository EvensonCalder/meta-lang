// End-to-end stdio JSON-RPC 2.0 tests for `mela mcp` and `melao mcp`.

use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

use serde_json::{Value, json};
use tempfile::TempDir;

const MELA: &str = env!("CARGO_BIN_EXE_mela");
const MELAO: &str = env!("CARGO_BIN_EXE_melao");

fn run_mcp_session(bin: &str, root: &Path, requests: &[Value]) -> Vec<Value> {
    let mut child = Command::new(bin)
        .arg("--root")
        .arg(root)
        .arg("mcp")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn mela mcp");

    {
        let stdin = child.stdin.as_mut().expect("stdin");
        for req in requests {
            let line = serde_json::to_string(req).unwrap();
            writeln!(stdin, "{line}").unwrap();
        }
    }

    let out = child.wait_with_output().expect("wait mela mcp");
    assert!(
        out.status.success(),
        "mcp server exited {:?}, stderr:\n{}",
        out.status.code(),
        String::from_utf8_lossy(&out.stderr)
    );

    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| serde_json::from_str::<Value>(l).expect("valid JSON-RPC response line"))
        .collect()
}

fn build_mcp_fixture() -> TempDir {
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::write(
        root.join("src/auth.ts"),
        r#"// @scope auth.verify
// @hash pending
// Verify HMAC signature before returning subject id.
export function verifyToken(raw: string): string {
    const marker = "MCP_TEST_SENTINEL";
    return `${marker}:${raw}`;
}
"#,
    )
    .unwrap();
    std::fs::write(
        root.join("src/untracked.ts"),
        "export function helperFn() { return 'MCP_TEST_SENTINEL'; }\n",
    )
    .unwrap();

    let init = Command::new(MELA)
        .arg("--root")
        .arg(root)
        .arg("init")
        .output()
        .unwrap();
    assert!(init.status.success());

    let hash = Command::new(MELA)
        .arg("--root")
        .arg(root)
        .args(["hash", "--write"])
        .output()
        .unwrap();
    assert!(hash.status.success());

    dir
}

#[test]
fn mcp_print_config_emits_valid_client_snippet() {
    let dir = TempDir::new().unwrap();
    let out = Command::new(MELA)
        .args(["mcp", "--print-config"])
        .output()
        .unwrap();
    assert!(out.status.success());
    let j: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(j["mcpServers"]["mela"]["command"], "mela");
    assert_eq!(j["mcpServers"]["mela"]["args"], json!(["mcp"]));

    let rooted = Command::new(MELAO)
        .arg("--root")
        .arg(dir.path())
        .args(["mcp", "--print-config"])
        .output()
        .unwrap();
    assert!(rooted.status.success());
    let rj: Value = serde_json::from_slice(&rooted.stdout).unwrap();
    assert_eq!(rj["mcpServers"]["melao"]["command"], "melao");
    assert_eq!(rj["mcpServers"]["melao"]["args"][0], "--root");
    assert_eq!(rj["mcpServers"]["melao"]["args"][2], "mcp");
}

#[test]
fn mcp_stdio_handshake_tools_resources_and_errors_work_end_to_end() {
    let dir = build_mcp_fixture();
    let root = dir.path();

    let responses = run_mcp_session(
        MELA,
        root,
        &[
            json!({
                "jsonrpc": "2.0",
                "id": 1,
                "method": "initialize",
                "params": {
                    "protocolVersion": "2025-03-26",
                    "capabilities": {},
                    "clientInfo": { "name": "test-client", "version": "1.0" }
                }
            }),
            // Notification has no id -> must NOT produce a response
            json!({
                "jsonrpc": "2.0",
                "method": "notifications/initialized"
            }),
            json!({ "jsonrpc": "2.0", "id": 2, "method": "ping" }),
            json!({ "jsonrpc": "2.0", "id": 3, "method": "tools/list" }),
            json!({
                "jsonrpc": "2.0",
                "id": 4,
                "method": "tools/call",
                "params": {
                    "name": "mela_status",
                    "arguments": { "summary": true, "format": "json" }
                }
            }),
            json!({
                "jsonrpc": "2.0",
                "id": 5,
                "method": "tools/call",
                "params": {
                    "name": "mela_inspect",
                    "arguments": { "scopes": ["auth.verify"], "code": true }
                }
            }),
            json!({
                "jsonrpc": "2.0",
                "id": 6,
                "method": "tools/call",
                "params": {
                    "name": "mela_search",
                    "arguments": { "query": "MCP_TEST_SENTINEL", "text": true }
                }
            }),
            json!({
                "jsonrpc": "2.0",
                "id": 7,
                "method": "tools/call",
                "params": {
                    "name": "mela_check",
                    "arguments": { "strict": true }
                }
            }),
            json!({ "jsonrpc": "2.0", "id": 8, "method": "resources/list" }),
            json!({
                "jsonrpc": "2.0",
                "id": 9,
                "method": "resources/read",
                "params": { "uri": "mela://prompt" }
            }),
            json!({ "jsonrpc": "2.0", "id": 10, "method": "unknown/method" }),
        ],
    );

    // 10 requests with IDs -> exactly 10 responses (notification skipped)
    assert_eq!(responses.len(), 10, "got: {responses:#?}");

    // 1. initialize
    assert_eq!(responses[0]["id"], 1);
    assert_eq!(responses[0]["result"]["protocolVersion"], "2025-03-26");
    assert_eq!(responses[0]["result"]["serverInfo"]["name"], "mela");

    // 2. ping
    assert_eq!(responses[1]["id"], 2);
    assert_eq!(responses[1]["result"], json!({}));

    // 3. tools/list
    let tools = responses[2]["result"]["tools"].as_array().unwrap();
    assert_eq!(tools.len(), 9);
    assert!(tools.iter().any(|t| t["name"] == "mela_inspect"));
    assert!(tools.iter().any(|t| t["name"] == "mela_impact"));

    // 4. mela_status --summary --format json
    assert_eq!(responses[3]["result"]["isError"], false);
    let status_text = responses[3]["result"]["content"][0]["text"]
        .as_str()
        .unwrap();
    let status_json: Value = serde_json::from_str(status_text).unwrap();
    assert_eq!(status_json["scope_count"], 1);
    assert!(
        !status_json["directory_summary"]
            .as_array()
            .unwrap()
            .is_empty()
    );

    // 5. mela_inspect --code
    assert_eq!(responses[4]["result"]["isError"], false);
    let inspect_text = responses[4]["result"]["content"][0]["text"]
        .as_str()
        .unwrap();
    assert!(inspect_text.contains("Source Code"), "{inspect_text}");
    assert!(inspect_text.contains("MCP_TEST_SENTINEL"), "{inspect_text}");

    // 6. mela_search --text
    assert_eq!(responses[5]["result"]["isError"], false);
    let search_text = responses[5]["result"]["content"][0]["text"]
        .as_str()
        .unwrap();
    assert!(search_text.contains("scope: auth.verify"), "{search_text}");
    assert!(search_text.contains("[untracked"), "{search_text}");

    // 7. mela_check --strict
    assert_eq!(responses[6]["result"]["isError"], false);
    let check_text = responses[6]["result"]["content"][0]["text"]
        .as_str()
        .unwrap();
    assert!(check_text.contains("OK:"), "{check_text}");

    // 8. resources/list
    let resources = responses[7]["result"]["resources"].as_array().unwrap();
    assert_eq!(resources.len(), 4);

    // 9. resources/read mela://prompt
    let prompt_text = responses[8]["result"]["contents"][0]["text"]
        .as_str()
        .unwrap();
    assert!(prompt_text.contains("Meta-lang"), "{prompt_text}");

    // 10. unknown method -> -32601
    assert_eq!(responses[9]["error"]["code"], -32601);

    // Also verify `melao mcp` works in zero mode
    let melao_resps = run_mcp_session(
        MELAO,
        root,
        &[
            json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {} }),
            json!({
                "jsonrpc": "2.0",
                "id": 2,
                "method": "tools/call",
                "params": { "name": "mela_check", "arguments": { "strict": true } }
            }),
        ],
    );
    assert_eq!(melao_resps[0]["result"]["serverInfo"]["name"], "melao");
    assert_eq!(melao_resps[1]["result"]["isError"], false);
}
