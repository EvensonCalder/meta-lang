#!/usr/bin/env python3
# Licensed under the Apache License, Version 2.0
"""
Differential Parity, Fault-Injection Governance & Latency Audit Suite for Meta-lang (`mela` / `melao`).

Why this exists:
Task-completion benchmarks only measure agent search efficiency and token usage; they cannot detect
static-analysis false negatives (e.g., `mela check --strict` silently returning `OK` when an AST call
is missing its `@ref`) or `mela` vs `melao` span/hash drift.

For each target repository, this suite quantitatively evaluates:
1. Baseline Strict Precision: `mela check --strict` and `melao check --strict` exit 0 (0 false positives).
2. Differential Parity (`mela` vs `melao`): Scope count, `(file, start_line, end_line)` span match, and
   `computed_hash` parity across all Scopes.
3. `@ref` Deletion Fault-Injection Recall: Deletes each internal code->code `@ref` one-by-one (in an
   isolated temp copy, re-hashing the caller via `mela hash --write` so `ScopeHashMismatch` does not mask
   call analysis) and checks whether `mela check --strict --format json` emits `W003` (`UnreferencedCall`).
4. Upstream Mutation Stale-Propagation Recall: Appends a body mutation inside each referenced code Scope,
   runs `mela hash --write`, and verifies `E005` (`RefHashStale`) / `E008` (`ImplementsHashStale`) fires
   for every inbound caller/implementor.
5. Runtime Latency: Median wall-clock latency (ms) of `mela check --strict`, `melao check --strict`, and
   `mela search`.
"""

from __future__ import annotations

import argparse
import json
import re
import shutil
import statistics
import subprocess
import sys
import tempfile
import time
from pathlib import Path

REF_LINE_RE = re.compile(r"@ref\s+(?:default\s+)?([^\s@:]+)")


def run_cmd(cmd: list[str], cwd: Path) -> subprocess.CompletedProcess[str]:
    return subprocess.run(cmd, cwd=cwd, capture_output=True, text=True)


def measure_ms(cmd: list[str], cwd: Path, runs: int = 5) -> float:
    samples: list[float] = []
    for _ in range(runs):
        t0 = time.perf_counter()
        subprocess.run(cmd, cwd=cwd, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        samples.append((time.perf_counter() - t0) * 1000.0)
    return round(statistics.median(samples), 2)


def copy_repo_clean(src: Path, dst: Path) -> None:
    def _ignore(dirpath: str, names: list[str]) -> set[str]:
        ignored = {".git", "node_modules", "target", ".venv", "__pycache__", ".pytest_cache"}
        return {n for n in names if n in ignored}

    shutil.copytree(src, dst, ignore=_ignore)


def append_body_mutation(file_path: Path, end_line: int) -> bool:
    ext = file_path.suffix.lower()
    lines = file_path.read_text(encoding="utf-8").splitlines(keepends=True)
    if not lines or end_line < 1 or end_line > len(lines):
        return False
    idx = max(0, end_line - 1)
    # Insert a harmless statement/token inside the Scope body so ScopeHash changes cleanly
    if ext == ".py":
        indent_m = re.match(r"^(\s*)", lines[idx])
        indent = indent_m.group(1) if indent_m else "    "
        lines.insert(idx, f"{indent}_mela_mut = 1\n")
    elif ext in {".rs", ".go", ".ts", ".tsx", ".js", ".jsx"}:
        # Insert before the closing `}` line of the item/file
        target = lines[idx]
        if "}" in target:
            pos = target.rfind("}")
            stmt = "_ = 0;" if ext == ".go" else "let _mela_mut = 1;" if ext == ".rs" else "void 0;"
            lines[idx] = target[:pos] + f" {stmt} " + target[pos:]
        else:
            lines.append("\nconst _mela_mut = 1;\n")
    else:
        return False
    file_path.write_text("".join(lines), encoding="utf-8")
    return True


def audit_repo(repo: Path, mela_bin: str, melao_bin: str, runs: int) -> dict:
    repo = repo.resolve()
    mela_strict = run_cmd([mela_bin, "check", "--strict", "--format", "json"], repo)
    melao_strict = run_cmd([melao_bin, "check", "--strict", "--format", "json"], repo)

    g_mela_cp = run_cmd([mela_bin, "graph", "--format", "json"], repo)
    g_melao_cp = run_cmd([melao_bin, "graph", "--format", "json"], repo)
    g_mela = json.loads(g_mela_cp.stdout) if g_mela_cp.returncode == 0 else {"nodes": [], "edges": []}
    g_melao = json.loads(g_melao_cp.stdout) if g_melao_cp.returncode == 0 else {"nodes": [], "edges": []}

    nodes_mela = {
        n["id"]: n for n in g_mela.get("nodes", []) if n.get("file") and n.get("kind") != "external"
    }
    nodes_melao = {
        n["id"]: n for n in g_melao.get("nodes", []) if n.get("file") and n.get("kind") != "external"
    }
    all_ids = sorted(set(nodes_mela) | set(nodes_melao))

    span_matches = 0
    hash_matches = 0
    parity_diffs: list[dict] = []
    for sid in all_ids:
        nm = nodes_mela.get(sid)
        no = nodes_melao.get(sid)
        if not nm or not no:
            parity_diffs.append({"scope": sid, "reason": "missing_in_one_engine"})
            continue
        sm = (nm.get("file"), nm.get("start_line"), nm.get("end_line"))
        so = (no.get("file"), no.get("start_line"), no.get("end_line"))
        hm = nm.get("computed_hash")
        ho = no.get("computed_hash")
        if sm == so:
            span_matches += 1
        if hm == ho:
            hash_matches += 1
        if sm != so or hm != ho:
            parity_diffs.append(
                {
                    "scope": sid,
                    "mela_span": sm,
                    "melao_span": so,
                    "mela_hash": hm,
                    "melao_hash": ho,
                }
            )

    code_scopes = {
        sid: n
        for sid, n in nodes_mela.items()
        if not str(n.get("file", "")).endswith(".md")
    }

    # Fault-injection in isolated scratch copy
    ref_total = 0
    ref_caught = 0
    ref_missed: list[dict] = []

    stale_targets_tested = 0
    stale_edges_expected = 0
    stale_edges_caught = 0

    with tempfile.TemporaryDirectory(prefix="mela-gov-") as tmp:
        work = Path(tmp) / repo.name
        copy_repo_clean(repo, work)

        # 1. @ref deletion recall across internal code->code edges
        scanned_files = sorted({n["file"] for n in code_scopes.values()})
        for rel_file in scanned_files:
            fpath = work / rel_file
            if not fpath.is_file():
                continue
            orig_text = fpath.read_text(encoding="utf-8")
            orig_lines = orig_text.splitlines(keepends=True)
            for idx, line in enumerate(orig_lines):
                m = REF_LINE_RE.search(line)
                if not m:
                    continue
                target_id = m.group(1)
                if target_id not in code_scopes:
                    continue
                ref_total += 1
                mut_lines = orig_lines[:idx] + orig_lines[idx + 1 :]
                fpath.write_text("".join(mut_lines), encoding="utf-8")
                run_cmd([mela_bin, "hash", "--write"], work)
                chk = run_cmd([mela_bin, "check", "--strict", "--format", "json"], work)
                try:
                    payload = json.loads(chk.stdout)
                    diags = payload.get("diagnostics", [])
                except Exception:
                    diags = []
                caught = any(
                    d.get("code") == "UNREFERENCED_CALL" and d.get("file") == rel_file
                    for d in diags
                )
                if caught:
                    ref_caught += 1
                else:
                    ref_missed.append({"file": rel_file, "line": idx + 1, "target": target_id})
                fpath.write_text(orig_text, encoding="utf-8")

        # 2. Upstream Scope mutation stale-hash propagation recall
        inbound_by_target: dict[str, list[dict]] = {}
        for edge in g_mela.get("edges", []):
            tgt = edge.get("to")
            if tgt in code_scopes and edge.get("kind") in {"depends", "implements"}:
                inbound_by_target.setdefault(tgt, []).append(edge)

        for tgt_id, edges in sorted(inbound_by_target.items()):
            node = code_scopes[tgt_id]
            rel_file = node["file"]
            fpath = work / rel_file
            orig_text = fpath.read_text(encoding="utf-8")
            if append_body_mutation(fpath, int(node["end_line"])):
                run_cmd([mela_bin, "hash", "--write"], work)
                chk = run_cmd([mela_bin, "check", "--strict", "--format", "json"], work)
                try:
                    diags = json.loads(chk.stdout).get("diagnostics", [])
                except Exception:
                    diags = []
                stale_diags = [
                    d for d in diags if d.get("code") in {"REF_HASH_STALE", "IMPLEMENTS_HASH_STALE"}
                ]
                # Check if hash actually mutated
                g_after = json.loads(run_cmd([mela_bin, "graph", "--format", "json"], work).stdout)
                after_map = {n["id"]: n for n in g_after.get("nodes", [])}
                if after_map.get(tgt_id, {}).get("computed_hash") != node.get("computed_hash"):
                    stale_targets_tested += 1
                    # Exclude self-edges inside the exact same scope if any
                    ext_edges = [e for e in edges if e.get("from") != tgt_id]
                    stale_edges_expected += len(ext_edges)
                    caught_sources = {d.get("scope_id") for d in stale_diags}
                    for e in ext_edges:
                        if e.get("from") in caught_sources:
                            stale_edges_caught += 1
            fpath.write_text(orig_text, encoding="utf-8")

    mela_check_ms = measure_ms([mela_bin, "check", "--strict"], repo, runs=runs)
    melao_check_ms = measure_ms([melao_bin, "check", "--strict"], repo, runs=runs)
    mela_search_ms = measure_ms([mela_bin, "search", "config|auth|route|request"], repo, runs=runs)

    return {
        "repo": repo.name,
        "path": str(repo),
        "mela_strict_ok": mela_strict.returncode == 0,
        "melao_strict_ok": melao_strict.returncode == 0,
        "total_scopes": len(all_ids),
        "span_parity": f"{span_matches}/{len(all_ids)}",
        "hash_parity": f"{hash_matches}/{len(all_ids)}",
        "parity_pct": round(100.0 * hash_matches / max(1, len(all_ids)), 1),
        "parity_diffs": parity_diffs,
        "ref_deletion_recall": f"{ref_caught}/{ref_total}",
        "ref_deletion_recall_pct": round(100.0 * ref_caught / max(1, ref_total), 1) if ref_total else 100.0,
        "ref_missed": ref_missed,
        "stale_propagation": f"{stale_edges_caught}/{stale_edges_expected}",
        "stale_propagation_pct": round(100.0 * stale_edges_caught / max(1, stale_edges_expected), 1)
        if stale_edges_expected
        else 100.0,
        "latency_ms": {
            "mela_check_strict": mela_check_ms,
            "melao_check_strict": melao_check_ms,
            "mela_search": mela_search_ms,
        },
    }


def main() -> None:
    parser = argparse.ArgumentParser(description="Run differential parity & fault-injection governance audit.")
    parser.add_argument("repos", nargs="+", type=Path, help="Paths to mela-onboarded repositories")
    parser.add_argument("--mela", default="./target/release/mela", help="Path to mela binary")
    parser.add_argument("--melao", default="./target/release/melao", help="Path to melao binary")
    parser.add_argument("--runs", type=int, default=5, help="Timing iterations per repo")
    parser.add_argument("--out", type=Path, help="Optional JSON output path")
    args = parser.parse_args()

    mela_bin = str(Path(args.mela).resolve()) if Path(args.mela).exists() else args.mela
    melao_bin = str(Path(args.melao).resolve()) if Path(args.melao).exists() else args.melao

    results = [audit_repo(r, mela_bin, melao_bin, args.runs) for r in args.repos]
    summary = {"results": results}
    if args.out:
        args.out.parent.mkdir(parents=True, exist_ok=True)
        args.out.write_text(json.dumps(summary, indent=2) + "\n", encoding="utf-8")
    print(json.dumps(summary, indent=2))


if __name__ == "__main__":
    main()
