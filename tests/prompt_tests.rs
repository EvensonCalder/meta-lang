use std::fs;
use std::process::Command;

use tempfile::TempDir;

fn mela(root: &std::path::Path, args: &[&str]) -> (bool, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_mela"))
        .arg("--root")
        .arg(root)
        .args(args)
        .output()
        .expect("run mela");
    (
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).into_owned(),
    )
}

#[test]
fn empty_prompt_file_falls_back_to_rendered_prompt() {
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    assert!(mela(root, &["init"]).0);

    // Simulates `mela prompt > .mela/prompt.md`, where the shell truncates the file before mela reads it.
    fs::write(root.join(".mela/prompt.md"), "").unwrap();
    fs::write(root.join(".mela/bootstrap.md"), "\n  \n").unwrap();

    let (ok, text) = mela(root, &["prompt"]);
    assert!(ok);
    assert!(text.contains("Meta-lang AI Workflow"), "got: {text:?}");

    let (ok, boot) = mela(root, &["prompt", "--bootstrap"]);
    assert!(ok);
    assert!(boot.trim().len() > 100, "got: {boot:?}");
}

#[test]
fn custom_prompt_file_is_printed_verbatim_and_write_regenerates_it() {
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    assert!(mela(root, &["init"]).0);

    fs::write(root.join(".mela/prompt.md"), "# Team rules\nBe careful.\n").unwrap();
    let (ok, text) = mela(root, &["prompt"]);
    assert!(ok);
    assert_eq!(text, "# Team rules\nBe careful.\n");

    let (ok, msg) = mela(root, &["prompt", "--write"]);
    assert!(ok);
    assert!(msg.contains(".mela/prompt.md"), "got: {msg:?}");
    let regenerated = fs::read_to_string(root.join(".mela/prompt.md")).unwrap();
    assert!(regenerated.contains("Meta-lang AI Workflow"));

    let (ok, _) = mela(root, &["prompt", "--bootstrap", "--write"]);
    assert!(ok);
    let boot = fs::read_to_string(root.join(".mela/bootstrap.md")).unwrap();
    assert!(boot.trim().len() > 100);
}
