#!/usr/bin/env python3
"""Reproducible 3-arm multi-language benchmark runner (`nomela` vs `melao` vs `mela`) for go-chi/chi (Go) and sindresorhus/ky (TypeScript)."""

from __future__ import annotations

import argparse
import concurrent.futures
import json
import os
import re
import shutil
import subprocess
import sys
import threading
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "benchmarks"))
import collect_telemetry  # noqa: E402
import standardize_telemetry  # noqa: E402

BRAIN_ROOT = Path.home() / ".gemini" / "antigravity-cli" / "brain"
ROLLOUT_LOCK = threading.Lock()
GRADE_LOCK = threading.Lock()


def ensure_baselines(
    bench_root: Path,
    dogfood_root: Path,
    mela_bin: Path,
    melao_bin: Path,
) -> Path:
    chi_up = bench_root / "chi-upstream"
    ky_up = bench_root / "ky-upstream"
    chi_mela = bench_root / "chi-mela"
    ky_mela = bench_root / "ky-mela"
    chi_melao = bench_root / "chi-melao"
    ky_melao = bench_root / "ky-melao"

    if not (chi_up.is_dir() and ky_up.is_dir()):
        raise SystemExit(f"Missing upstream checkouts under {bench_root}")

    # Isolate `melao-bin/` on PATH so `melao` arm runs pure zero-AST `melao` exclusively
    melao_bin_dir = bench_root / "melao-bin"
    if melao_bin_dir.exists():
        shutil.rmtree(melao_bin_dir)
    melao_bin_dir.mkdir(parents=True, exist_ok=True)
    shutil.copy2(melao_bin, melao_bin_dir / "melao")
    os.symlink(melao_bin_dir / "melao", melao_bin_dir / "mela")

    for dst, repo_name, upstream, is_zero in [
        (chi_mela, "chi", chi_up, False),
        (ky_mela, "ky", ky_up, False),
        (chi_melao, "chi", chi_up, True),
        (ky_melao, "ky", ky_up, True),
    ]:
        if dst.exists():
            shutil.rmtree(dst)
        dogfood = dogfood_root / repo_name
        patch_file = ROOT / "benchmarks" / repo_name / "mela_baseline.patch"
        if dogfood.is_dir():
            shutil.copytree(
                dogfood,
                dst,
                ignore=shutil.ignore_patterns("node_modules", ".git", "cache.json"),
            )
        elif patch_file.is_file():
            shutil.copytree(
                upstream,
                dst,
                ignore=shutil.ignore_patterns("node_modules", ".git", "cache.json"),
            )
            subprocess.run(["git", "init", "-q"], cwd=dst, check=True)
            subprocess.run(["git", "apply", str(patch_file)], cwd=dst, check=True)
            shutil.rmtree(dst / ".git", ignore_errors=True)
        else:
            raise SystemExit(f"Missing both {dogfood} and {patch_file}")

        cfg_file = dst / ".mela" / "config.toml"
        if is_zero and cfg_file.exists():
            cfg_txt = cfg_file.read_text()
            cfg_txt = re.sub(r'mode\s*=\s*"auto"', 'mode = "zero"', cfg_txt)
            cfg_file.write_text(cfg_txt)
            subprocess.run([str(melao_bin), "--root", str(dst), "prompt", "--write"], check=True)
            subprocess.run([str(melao_bin), "--root", str(dst), "hash", "--write"], check=True, stdout=subprocess.DEVNULL)
        elif cfg_file.exists():
            subprocess.run([str(mela_bin), "--root", str(dst), "prompt", "--write"], check=True)
            subprocess.run([str(mela_bin), "--root", str(dst), "hash", "--write"], check=True, stdout=subprocess.DEVNULL)

        subprocess.run(["git", "init", "-q"], cwd=dst, check=True)
        subprocess.run(["git", "config", "user.email", "bench@meta-lang.local"], cwd=dst, check=True)
        subprocess.run(["git", "config", "user.name", "Meta-lang Bench"], cwd=dst, check=True)
        subprocess.run(["git", "add", "-A"], cwd=dst, check=True)
        subprocess.run(["git", "commit", "-q", "-m", "baseline"], cwd=dst, check=True)

    return melao_bin_dir


def get_prompt(task: str, condition: str) -> str:
    is_chi = task.startswith("c")
    script = ROOT / "benchmarks" / ("chi/verify_chi.py" if is_chi else "ky/verify_ky.py")
    cmd = ["python3", str(script), "--print-prompt", task]
    if condition == "melao":
        cmd.append("--melao")
    elif condition == "mela":
        cmd.append("--mela")
    cp = subprocess.run(cmd, capture_output=True, text=True, check=True)
    return cp.stdout.strip()


def prepare_workspace(bench_root: Path, run_id: str, task: str, condition: str) -> Path:
    is_chi = task.startswith("c")
    repo_prefix = "chi" if is_chi else "ky"
    if condition == "mela":
        src = bench_root / f"{repo_prefix}-mela"
    elif condition == "melao":
        src = bench_root / f"{repo_prefix}-melao"
    else:
        src = bench_root / f"{repo_prefix}-upstream"

    run_dir = bench_root / "runs" / run_id
    ws = run_dir / "ws"
    if run_dir.exists():
        shutil.rmtree(run_dir)
    run_dir.mkdir(parents=True, exist_ok=True)
    subprocess.run(["git", "clone", "-q", str(src), str(ws)], check=True)
    if not is_chi:
        nm_src = (bench_root / "ky-upstream" / "node_modules").resolve()
        nm_dst = ws / "node_modules"
        if not nm_dst.exists():
            os.symlink(nm_src, nm_dst)
    return ws


def grade_workspace(
    ws: Path,
    task: str,
    condition: str,
    bench_root: Path,
    mela_bin: Path,
    melao_bin: Path,
) -> dict:
    is_chi = task.startswith("c")
    verify_script = ROOT / "benchmarks" / ("chi/verify_chi.py" if is_chi else "ky/verify_ky.py")
    upstream = bench_root / ("chi-upstream" if is_chi else "ky-upstream")
    active_bin = melao_bin if condition == "melao" else mela_bin
    v_cmd = [
        "python3",
        str(verify_script),
        "--task",
        task,
        "--workspace",
        str(ws),
        "--upstream",
        str(upstream),
        "--mela-bin",
        str(active_bin),
    ]
    if condition == "melao":
        v_cmd.append("--melao")
    elif condition == "mela":
        v_cmd.append("--mela")
    v_cp = subprocess.run(v_cmd, capture_output=True, text=True, check=True)
    grade = json.loads(v_cp.stdout)

    # Post-hoc AST governance check on `mela` and `melao` workspaces (`UnreferencedCall` count)
    if condition in ("mela", "melao") and (ws / ".mela" / "config.toml").exists():
        cfg_path = ws / ".mela" / "config.toml"
        orig_cfg = cfg_path.read_text()
        try:
            if condition == "melao":
                cfg_path.write_text(re.sub(r'mode\s*=\s*"zero"', 'mode = "auto"', orig_cfg))
            ast_cp = subprocess.run(
                [str(mela_bin), "check", "--format", "json"],
                cwd=ws,
                capture_output=True,
                text=True,
            )
            if ast_cp.stdout.strip().startswith("{"):
                ast_rep = json.loads(ast_cp.stdout)
                diags = ast_rep.get("diagnostics", [])
                grade["ast_error_count"] = ast_rep.get("error_count", 0)
                grade["ast_warning_count"] = ast_rep.get("warning_count", 0)
                grade["ast_unreferenced_calls"] = sum(
                    1 for d in diags if d.get("code") == "UNREFERENCED_CALL"
                )
        finally:
            if condition == "melao":
                cfg_path.write_text(orig_cfg)

    return grade


def _run_streaming_jsonl(
    cmd: list[str],
    cwd: Path,
    env: dict[str, str],
    log_json: Path,
    stderr_log: Path,
    timeout_sec: int,
) -> tuple[float, bool]:
    """Stream stdout JSONL line-by-line while stamping each JSON object with monotonic `_ts`."""
    t0 = time.perf_counter()
    timed_out = False
    with log_json.open("w") as out_f, stderr_log.open("w") as err_f:
        proc = subprocess.Popen(
            cmd,
            cwd=cwd,
            env=env,
            stdout=subprocess.PIPE,
            stderr=err_f,
            text=True,
            bufsize=1,
        )

        def _kill_on_timeout() -> None:
            nonlocal timed_out
            timed_out = True
            try:
                proc.kill()
            except OSError:
                pass

        timer = threading.Timer(timeout_sec, _kill_on_timeout)
        timer.daemon = True
        timer.start()
        try:
            assert proc.stdout is not None
            for raw_ln in proc.stdout:
                rel_ts = round(time.perf_counter() - t0, 4)
                stripped = raw_ln.strip()
                if stripped.startswith("{") and stripped.endswith("}"):
                    try:
                        obj = json.loads(stripped)
                        obj["_ts"] = rel_ts
                        out_f.write(json.dumps(obj, ensure_ascii=False) + "\n")
                        out_f.flush()
                        continue
                    except json.JSONDecodeError:
                        pass
                out_f.write(raw_ln)
                out_f.flush()
            proc.wait()
        finally:
            timer.cancel()

    wall = round(time.perf_counter() - t0, 2)
    return wall, timed_out


def run_single(
    spec: dict,
    bench_root: Path,
    mela_bin: Path,
    melao_bin: Path,
    melao_bin_dir: Path,
    timeout_sec: int = 900,
) -> tuple[dict, list[dict], list[dict]]:
    run_id = spec["run"]
    harness = spec["harness"]
    model = spec["model"]
    effort = spec.get("effort")
    task = spec["task"]
    condition = spec["condition"]

    ws = prepare_workspace(bench_root, run_id, task, condition)
    run_dir = ws.parent
    log_json = run_dir / f"{run_id}.jsonl"
    rollout_json = run_dir / "rollout.jsonl"
    last_msg = run_dir / "last_message.txt"
    stderr_log = run_dir / "stderr.log"
    prompt = get_prompt(task, condition)

    env = os.environ.copy()
    if condition == "melao":
        env["PATH"] = f"{melao_bin_dir}:{env.get('PATH', '')}"
    elif condition == "mela":
        env["PATH"] = f"{mela_bin.parent}:{env.get('PATH', '')}"

    if harness == "codex-exec":
        # Omit `--ephemeral` so Codex writes per-turn `token_count` rollout JSONL, then move it into `run_dir`
        cmd = [
            "codex",
            "exec",
            "--json",
            "--dangerously-bypass-approvals-and-sandbox",
            "-C",
            str(ws),
            "-m",
            model,
        ]
        if effort:
            cmd.extend(["-c", f'model_reasoning_effort="{effort}"'])
        cmd.extend(["-o", str(last_msg), prompt])
        wall, timed_out = _run_streaming_jsonl(cmd, ws, env, log_json, stderr_log, timeout_sec)
        with ROLLOUT_LOCK:
            standardize_telemetry.find_and_archive_codex_rollout(log_json, rollout_json)
    elif harness == "agy":
        cmd = [
            "agy",
            "-p",
            prompt,
            "--model",
            model,
            "--mode",
            "auto",
            "--dangerously-skip-permissions",
            "--disable-slash-commands",
            "--output-format",
            "json",
        ]
        if effort:
            cmd.extend(["--effort", effort])
        t0 = time.perf_counter()
        timed_out = False
        try:
            with log_json.open("w") as out_f, stderr_log.open("w") as err_f:
                subprocess.run(
                    cmd,
                    cwd=ws,
                    env=env,
                    stdout=out_f,
                    stderr=err_f,
                    timeout=timeout_sec,
                    check=False,
                )
        except subprocess.TimeoutExpired:
            timed_out = True
        wall = round(time.perf_counter() - t0, 2)
    else:
        raise ValueError(f"Unknown harness: {harness}")

    metrics = collect_telemetry.extract_run_metrics(log_json, BRAIN_ROOT)
    if harness == "codex-exec" and log_json.exists():
        fc_count = 0
        first_fc_idx = None
        step_counter = 0
        for ln in log_json.read_text(errors="replace").splitlines():
            if not ln.strip().startswith("{"):
                continue
            obj = json.loads(ln)
            if obj.get("type") == "item.completed":
                item = obj.get("item", {}) or {}
                itype = item.get("type")
                if itype in ("command_execution", "file_change"):
                    step_counter += 1
                if itype == "file_change":
                    fc_count += 1
                    if first_fc_idx is None:
                        first_fc_idx = step_counter
        if fc_count > 0:
            metrics["steps"] = step_counter
            metrics["edit_calls"] = metrics.get("edit_calls", 0) + fc_count
            if metrics.get("first_edit_step") is None or (
                first_fc_idx is not None and first_fc_idx < metrics["first_edit_step"]
            ):
                metrics["first_edit_step"] = first_fc_idx

    if not metrics.get("duration_seconds"):
        metrics["duration_seconds"] = wall
    if timed_out:
        metrics["cli_status"] = "TIMEOUT"

    if harness == "codex-exec":
        std_det, trace_steps, turn_samples = standardize_telemetry.extract_codex_trace_details(
            log_json,
            rollout_json if rollout_json.exists() else None,
            prompt,
            int(metrics.get("input_tokens") or 0),
            int(metrics.get("cache_read_tokens") or 0),
            float(metrics["duration_seconds"]),
        )
    else:
        std_det, trace_steps, turn_samples = standardize_telemetry.extract_agy_trace_details(
            BRAIN_ROOT,
            str(metrics.get("conversation_id") or ""),
            int(metrics.get("input_tokens") or 0),
            int(metrics.get("cache_read_tokens") or 0),
            float(metrics["duration_seconds"]),
        )
    metrics.update(std_det)

    with GRADE_LOCK:
        grade = grade_workspace(ws, task, condition, bench_root, mela_bin, melao_bin)
    is_chi = task.startswith("c")

    row = {
        **metrics,
        "run": run_id,
        "harness": harness,
        "model": model,
        "effort": effort,
        "model_label": spec["model_label"],
        "repo": "chi" if is_chi else "ky",
        "language": "Go" if is_chi else "TypeScript",
        "task": task,
        "condition": condition,
        "passed": grade["passed"],
        "mela_check_ok": grade.get("mela_check_ok"),
        "mela_strict_ok": grade.get("mela_strict_ok"),
        "ast_unreferenced_calls": grade.get("ast_unreferenced_calls"),
        "grade": grade,
    }
    print(
        f"[DONE] {run_id:34s} | pass={str(row['passed']):5s} | "
        f"turns={row.get('llm_turns', 0):2d} | fresh*={row.get('ideal_fresh_tokens', 0):6d} (api={row.get('input_tokens', 0):6d}) | "
        f"out={row.get('output_tokens', 0):5d} | steps={row.get('steps', 0):2d} | reads={row.get('read_file_calls', 0):2d} | "
        f"mela={row.get('mela_calls', 0):2d} | unref={str(row.get('ast_unreferenced_calls')):4s} | "
        f"t={row.get('duration_seconds', 0):.1f}s (tool={row.get('tool_wall_seconds', 0):.1f}s)",
        flush=True,
    )
    return row, trace_steps, turn_samples


MATRIX = [
    # 1. GPT-6 Luna (low) — 3-arm (`nomela`, `melao`, `mela`) across all 4 tasks
    *[
        {
            "run": f"poly-{t}-luna-low-{cond}",
            "harness": "codex-exec",
            "model": "group/gpt-6-luna",
            "effort": "low",
            "model_label": "GPT-6 Luna (low)",
            "task": t,
            "condition": cond,
        }
        for t in ("c1", "c2", "k1", "k2")
        for cond in ("nomela", "melao", "mela")
    ],
    # 2. GPT-6 Luna (high) — 3-arm (`nomela`, `melao`, `mela`) across all 4 tasks
    *[
        {
            "run": f"poly-{t}-luna-high-{cond}",
            "harness": "codex-exec",
            "model": "group/gpt-6-luna",
            "effort": "high",
            "model_label": "GPT-6 Luna (high)",
            "task": t,
            "condition": cond,
        }
        for t in ("c1", "c2", "k1", "k2")
        for cond in ("nomela", "melao", "mela")
    ],
    # 3. GPT-6.1 Sol — 3-arm (`nomela`, `melao`, `mela`) across all 4 tasks
    *[
        {
            "run": f"poly-{t}-sol-{cond}",
            "harness": "codex-exec",
            "model": "codex/gpt-6.1-sol",
            "effort": "medium",
            "model_label": "GPT-6.1 Sol",
            "task": t,
            "condition": cond,
        }
        for t in ("c1", "c2", "k1", "k2")
        for cond in ("nomela", "melao", "mela")
    ],
    # 4. GPT-6 Astra — 3-arm (`nomela`, `melao`, `mela`) across all 4 tasks
    *[
        {
            "run": f"poly-{t}-astra-{cond}",
            "harness": "codex-exec",
            "model": "codex/gpt-6-astra",
            "effort": "medium",
            "model_label": "GPT-6 Astra",
            "task": t,
            "condition": cond,
        }
        for t in ("c1", "c2", "k1", "k2")
        for cond in ("nomela", "melao", "mela")
    ],
    # 5. Gemini 4 Hydrogen — 3-arm (`nomela`, `melao`, `mela`) across all 4 tasks
    *[
        {
            "run": f"poly-{t}-hydrogen-{cond}",
            "harness": "agy",
            "model": "gemini-4-hydrogen-medium",
            "effort": None,
            "model_label": "Gemini 4 Hydrogen",
            "task": t,
            "condition": cond,
        }
        for t in ("c1", "c2", "k1", "k2")
        for cond in ("nomela", "melao", "mela")
    ],
    # 6. Gemini 4 Argon — 3-arm (`nomela`, `melao`, `mela`) across all 4 tasks
    *[
        {
            "run": f"poly-{t}-argon-{cond}",
            "harness": "agy",
            "model": "gemini-4-argon-medium",
            "effort": None,
            "model_label": "Gemini 4 Argon",
            "task": t,
            "condition": cond,
        }
        for t in ("c1", "c2", "k1", "k2")
        for cond in ("nomela", "melao", "mela")
    ],
    # 7. Gemini 4 Carbon — 3-arm (`nomela`, `melao`, `mela`) on `c2` & `k1`
    *[
        {
            "run": f"poly-{t}-carbon-{cond}",
            "harness": "agy",
            "model": "gemini-4-carbon-medium",
            "effort": None,
            "model_label": "Gemini 4 Carbon",
            "task": t,
            "condition": cond,
        }
        for t in ("c2", "k1")
        for cond in ("nomela", "melao", "mela")
    ],
]


def enrich_and_persist_all(
    existing: dict[str, dict],
    trace_map: dict[str, list[dict]],
    turn_samples_map: dict[str, list[dict]],
    bench_root: Path,
    out_path: Path,
) -> None:
    """Ensure every row has trace-derived ideal token metrics + unified per-model standardized latency."""
    for run_id, row in existing.items():
        if row.get("harness") == "agy":
            cid = str(row.get("conversation_id") or "")
            if cid and ("ideal_fresh_tokens" not in row or run_id not in turn_samples_map):
                det, t_steps, t_samps = standardize_telemetry.extract_agy_trace_details(
                    BRAIN_ROOT,
                    cid,
                    int(row.get("input_tokens") or 0),
                    int(row.get("cache_read_tokens") or 0),
                    float(row.get("duration_seconds") or 0.0),
                )
                row.update(det)
                if t_steps:
                    trace_map[run_id] = t_steps
                if t_samps:
                    turn_samples_map[run_id] = t_samps
        elif row.get("harness") == "codex-exec":
            run_dir = bench_root / "runs" / run_id
            log_json = run_dir / f"{run_id}.jsonl"
            rollout_json = run_dir / "rollout.jsonl"
            if log_json.exists() and ("ideal_fresh_tokens" not in row or run_id not in turn_samples_map):
                prompt = get_prompt(row["task"], row["condition"])
                det, t_steps, t_samps = standardize_telemetry.extract_codex_trace_details(
                    log_json,
                    rollout_json if rollout_json.exists() else None,
                    prompt,
                    int(row.get("input_tokens") or 0),
                    int(row.get("cache_read_tokens") or 0),
                    float(row.get("duration_seconds") or 0.0),
                )
                row.update(det)
                if t_steps:
                    trace_map[run_id] = t_steps
                if t_samps:
                    turn_samples_map[run_id] = t_samps

    order_map = {s["run"]: idx for idx, s in enumerate(MATRIX)}
    ordered = sorted(
        existing.values(),
        key=lambda r: (order_map.get(r["run"], 9999), r["run"]),
    )
    ordered, model_rates = standardize_telemetry.standardize_all_runs(ordered, turn_samples_map)

    out_path.parent.mkdir(parents=True, exist_ok=True)
    out_path.write_text(json.dumps(ordered, indent=2) + "\n")

    rates_path = out_path.parent / "polyglot_model_latency_models.json"
    rates_path.write_text(json.dumps(model_rates, indent=2) + "\n")

    traces_path = out_path.parent / "polyglot_trace_summaries.json"
    ordered_traces = {r["run"]: trace_map[r["run"]] for r in ordered if r["run"] in trace_map}
    traces_path.write_text(json.dumps(ordered_traces, indent=2) + "\n")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--filter", default="", help="Regex filter on run id")
    parser.add_argument("--only-missing", action="store_true", help="Skip runs already present in --out")
    parser.add_argument("--regrade-existing", action="store_true", help="Re-grade existing workspaces under bench-root/runs")
    parser.add_argument("--restandardize-only", action="store_true", help="Recompute trace splits and latency models without running new agents")
    parser.add_argument("--jobs", type=int, default=5, help="Parallel workers")
    parser.add_argument("--timeout", type=int, default=900)
    parser.add_argument("--bench-root", type=Path, default=Path("/tmp/mela-bench3"))
    parser.add_argument("--dogfood-root", type=Path, default=Path("/tmp/mela-dogfood"))
    parser.add_argument("--mela-bin", type=Path, default=ROOT / "target" / "release" / "mela")
    parser.add_argument(
        "--melao-bin",
        type=Path,
        default=Path("/tmp/mela-bench3/target-melao-pure/release/melao"),
    )
    parser.add_argument("--skip-baseline-refresh", action="store_true")
    parser.add_argument(
        "--out",
        type=Path,
        default=ROOT / "benchmarks" / "results" / "polyglot_chi_ky_results.json",
    )
    args = parser.parse_args()

    melao_bin = args.melao_bin if args.melao_bin.exists() else (ROOT / "target" / "release" / "melao")
    melao_bin_dir = args.bench_root / "melao-bin"

    existing: dict[str, dict] = {}
    if args.out.exists():
        for r in json.loads(args.out.read_text()):
            existing[r["run"]] = r

    trace_map: dict[str, list[dict]] = {}
    traces_path = args.out.parent / "polyglot_trace_summaries.json"
    if traces_path.exists():
        trace_map.update(json.loads(traces_path.read_text()))
    turn_samples_map: dict[str, list[dict]] = {}

    if args.restandardize_only:
        enrich_and_persist_all(existing, trace_map, turn_samples_map, args.bench_root, args.out)
        print(f"Re-standardized {len(existing)} runs -> {args.out}")
        return

    if not args.skip_baseline_refresh:
        melao_bin_dir = ensure_baselines(args.bench_root, args.dogfood_root, args.mela_bin, melao_bin)

    if args.regrade_existing:
        for run_id, row in list(existing.items()):
            ws = args.bench_root / "runs" / run_id / "ws"
            if not ws.is_dir():
                continue
            grade = grade_workspace(ws, row["task"], row["condition"], args.bench_root, args.mela_bin, melao_bin)
            row["passed"] = grade["passed"]
            row["mela_check_ok"] = grade.get("mela_check_ok")
            row["mela_strict_ok"] = grade.get("mela_strict_ok")
            row["ast_unreferenced_calls"] = grade.get("ast_unreferenced_calls")
            row["grade"] = grade
            existing[run_id] = row
        enrich_and_persist_all(existing, trace_map, turn_samples_map, args.bench_root, args.out)
        print(f"Re-graded {len(existing)} existing runs -> {args.out}")
        if not args.filter and not args.only_missing:
            return

    selected = [
        s
        for s in MATRIX
        if (not args.filter or re.search(args.filter, s["run"]))
        and (not args.only_missing or s["run"] not in existing)
    ]
    print(f"Running {len(selected)} benchmark configurations (jobs={args.jobs})...", flush=True)

    with concurrent.futures.ThreadPoolExecutor(max_workers=args.jobs) as pool:
        futs = {
            pool.submit(
                run_single,
                spec,
                args.bench_root,
                args.mela_bin,
                melao_bin,
                melao_bin_dir,
                args.timeout,
            ): spec
            for spec in selected
        }
        for fut in concurrent.futures.as_completed(futs):
            row, t_steps, t_samps = fut.result()
            existing[row["run"]] = row
            trace_map[row["run"]] = t_steps
            turn_samples_map[row["run"]] = t_samps
            # Persist incrementally after every finished run so progress is crash-safe
            enrich_and_persist_all(existing, trace_map, turn_samples_map, args.bench_root, args.out)


if __name__ == "__main__":
    main()
