#!/usr/bin/env python3
# Licensed under the Apache License, Version 2.0
"""
Standalone Official Verifier Harness for SWE-bench Pro V2 (`v2/tasks/`) Workspaces.

Clones a clean base checkout, overlays only non-test files modified/created by the agent,
applies the official `tests/test_patch.patch`, executes the official test runner (`run_script.sh` + `parser.py`
or `pytest` for Python tasks), and verifies every `fail_to_pass` and `pass_to_pass` test case
alongside `mela check` (when `--mela` is set).
"""

from __future__ import annotations

import argparse
import ast
import json
import os
import re
import shutil
import subprocess
import sys
from pathlib import Path

CODE_DIRS = {"tests", "test", "__tests__", "spec", "specs"}
DATA_DIRS = {"testdata", "test_data", "fixtures", "fixture", "mocks", "mock", "__snapshots__"}


def is_test_code(rel_path: str) -> bool:
    segs = rel_path.split("/")
    parents, base = segs[:-1], segs[-1]
    if any(s in DATA_DIRS for s in parents):
        return False
    if any(s in CODE_DIRS for s in parents):
        return True
    if base == "conftest.py":
        return True
    if re.search(r"_test\.(go|py|js|jsx|ts|tsx)$", base):
        return True
    if re.search(r"^test_.*\.py$", base):
        return True
    if re.search(r"\.(test|spec)\.(js|jsx|ts|tsx)$", base):
        return True
    return False


def parse_list(val: object) -> list[str]:
    if isinstance(val, list):
        return [str(x) for x in val]
    if isinstance(val, str):
        try:
            return [str(x) for x in json.loads(val)]
        except Exception:
            return [str(x) for x in ast.literal_eval(val)]
    return []


def verify_workspace(
    instance_dir: Path,
    base_repo: Path,
    workspace: Path,
    runner: str,
    mela_bin: str | None,
    pytest_bin: str,
    work_dir: Path,
) -> dict:
    mela_check_ok = None
    mela_strict_ok = None
    mela_check_out = ""
    if mela_bin:
        cp = subprocess.run([mela_bin, "check"], cwd=workspace, capture_output=True, text=True)
        mela_check_ok = cp.returncode == 0
        cp_strict = subprocess.run([mela_bin, "check", "--strict"], cwd=workspace, capture_output=True, text=True)
        mela_strict_ok = cp_strict.returncode == 0
        mela_check_out = (cp_strict.stdout + cp_strict.stderr).strip() or (cp.stdout + cp.stderr).strip()

    if work_dir.exists():
        shutil.rmtree(work_dir)
    work_dir.parent.mkdir(parents=True, exist_ok=True)
    subprocess.run(["git", "clone", "-q", "--shared", str(base_repo), str(work_dir)], check=True)

    modified = subprocess.run(
        ["git", "diff", "--name-only", "HEAD"], cwd=workspace, capture_output=True, text=True
    ).stdout.splitlines()
    untracked = subprocess.run(
        ["git", "ls-files", "--others", "--exclude-standard"], cwd=workspace, capture_output=True, text=True
    ).stdout.splitlines()

    for rel in set(modified + untracked):
        if not rel or is_test_code(rel):
            continue
        src = workspace / rel
        dst = work_dir / rel
        if src.exists():
            dst.parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(src, dst)
        elif dst.exists():
            dst.unlink()

    test_dir = instance_dir / "tests"
    test_patch = test_dir / "test_patch.patch"
    ap = subprocess.run(["git", "apply", "--verbose", str(test_patch)], cwd=work_dir, capture_output=True, text=True)
    if ap.returncode != 0:
        return {
            "workspace": workspace.name,
            "passed": False,
            "error": f"git apply failed: {ap.stderr}",
            "mela_check_ok": mela_check_ok,
            "mela_strict_ok": mela_strict_ok,
            "mela_check_out": mela_check_out,
        }

    cfg = json.loads((test_dir / "config.json").read_text())
    selected = parse_list(cfg.get("selected_test_files_to_run", []))
    fail_to_pass = set(parse_list(cfg.get("fail_to_pass", [])))
    pass_to_pass = set(parse_list(cfg.get("pass_to_pass", [])))
    required = fail_to_pass | pass_to_pass

    stdout_file = work_dir.parent / f"{workspace.name}.stdout"
    stderr_file = work_dir.parent / f"{workspace.name}.stderr"
    out_json = work_dir.parent / f"{workspace.name}.parsed.json"
    if out_json.exists():
        out_json.unlink()

    if runner == "go_run_script":
        cmd = ["bash", str(test_dir / "run_script.sh")]
        if selected:
            cmd.append(",".join(selected))
        res = subprocess.run(cmd, cwd=work_dir, capture_output=True, text=True)
        stdout_file.write_text(res.stdout)
        stderr_file.write_text(res.stderr)
        subprocess.run(
            [sys.executable, str(test_dir / "parser.py"), str(stdout_file), str(stderr_file), str(out_json)],
            cwd=work_dir,
            check=True,
        )
        parsed = json.loads(out_json.read_text())
        passed_set = {t["name"] for t in parsed.get("tests", []) if t.get("status") == "PASSED"}
    elif runner == "ansible_pytest":
        env = os.environ.copy()
        env["PYTHONPATH"] = f"{work_dir}/test/lib:{work_dir}/lib"
        res = subprocess.run([pytest_bin, "-v", *selected], cwd=work_dir, env=env, capture_output=True, text=True)
        stdout_file.write_text(res.stdout)
        stderr_file.write_text(res.stderr)
        passed_set = set()
        for line in res.stdout.splitlines():
            m = re.match(r"^(\S+::\S+)\s+PASSED\b", line.strip())
            if m:
                passed_set.add(m.group(1))
    else:
        raise ValueError(f"Unsupported runner: {runner}")

    missing = sorted(required - passed_set)
    return {
        "workspace": workspace.name,
        "passed": len(missing) == 0 and (mela_check_ok is not False),
        "official_tests_passed": len(missing) == 0,
        "required_count": len(required),
        "passed_required": len(required & passed_set),
        "missing": missing,
        "mela_check_ok": mela_check_ok,
        "mela_strict_ok": mela_strict_ok,
        "mela_check_out": mela_check_out,
    }


def main() -> None:
    parser = argparse.ArgumentParser(description="Verify a SWE-bench Pro V2 workspace.")
    parser.add_argument("--instance-dir", type=Path, required=True, help="Path to v2/tasks/instance_...")
    parser.add_argument("--base-repo", type=Path, required=True, help="Clean base git repository")
    parser.add_argument("--workspace", type=Path, required=True, help="Modified agent workspace")
    parser.add_argument("--runner", choices=["go_run_script", "ansible_pytest"], default="go_run_script")
    parser.add_argument("--mela", action="store_true", help="Also require `mela check` to pass (auto-enabled when .mela/config.toml exists)")
    parser.add_argument("--mela-bin", default="mela", help="Path to mela binary")
    parser.add_argument("--pytest-bin", default="pytest", help="Path to pytest binary (for ansible_pytest)")
    args = parser.parse_args()

    has_mela_cfg = (args.workspace / ".mela" / "config.toml").exists()
    work_dir = Path("/tmp/mela-verify-swe") / args.workspace.name
    result = verify_workspace(
        args.instance_dir,
        args.base_repo,
        args.workspace,
        args.runner,
        args.mela_bin if (args.mela or has_mela_cfg) else None,
        args.pytest_bin,
        work_dir,
    )
    print(json.dumps(result, indent=2))


if __name__ == "__main__":
    main()
