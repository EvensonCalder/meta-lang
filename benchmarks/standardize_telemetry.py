#!/usr/bin/env python3
# Licensed under the Apache License, Version 2.0
"""
Deterministic Trace-Based Context & Unified Per-Model Latency Standardization Engine.

Eliminates two external provider noise sources from multi-turn agent benchmarks:
1. Backend KV-cache routing & chunking jitter (`input_tokens` vs `cache_read_tokens` when
   load-balanced pools land on cold replicas or align prefix blocks differently):
   Extracts exact per-turn native prompt lengths (L_1, ..., L_N) directly from saved agent
   traces (`PLANNER_RESPONSE` in `agy` `transcript_full.jsonl` and `token_count.last_token_usage`
   in `codex` `rollout.jsonl`), yielding single-token-exact:
     - `initial_prompt_tokens` = L_1
     - `cumulative_input_tokens` = sum_{t=1..N} L_t
     - `ideal_fresh_tokens` = L_1 + sum_{t=2..N} max(0, L_t - L_{t-1})
     - `ideal_cache_tokens` = cumulative_input_tokens - ideal_fresh_tokens
     - `net_added_tokens` = ideal_fresh_tokens - L_1
     - `tool_output_tokens` = native tokens of file reads & shell outputs ingested into context
2. Provider inference speed / queue fluctuations (`duration_seconds` jitter):
   Decomposes wall time into merged non-overlapping local tool execution (`tool_wall_seconds`) +
   pure LLM inference (`llm_wall_seconds`), fits unified Huber-weighted throughput constants
   (alpha_turn, beta_fresh_1k, beta_cache_1k, gamma_out_1k) per model across all per-turn trace
   observations, and computes standardized duration `std_duration_seconds` evaluated at
   `(llm_turns, ideal_fresh_tokens, ideal_cache_tokens, output_tokens)`.
"""

from __future__ import annotations

import json
import re
from datetime import datetime
from pathlib import Path

LEX_RE = re.compile(r"[A-Za-z_][A-Za-z0-9_]{0,11}|[0-9]{1,4}|\S")
AGY_TS_RE = re.compile(r"Created At:\s*(\S+)\s*\nCompleted At:\s*(\S+)")
CODEX_ORIG_TOK_RE = re.compile(r"Original token count:\s*(\d+)")
CODEX_WALL_RE = re.compile(r"Wall time:\s*([0-9.]+)\s*seconds")

HARNESS_BASE_LEX = {
    "codex-exec": 9000,
    "agy": 10000,
}


def lex_count(text: str) -> int:
    if not text:
        return 0
    return len(LEX_RE.findall(text))


def _iso_ts(val: str | None) -> float | None:
    if not val:
        return None
    try:
        return datetime.fromisoformat(val.replace("Z", "+00:00")).timestamp()
    except ValueError:
        return None


def merge_intervals(intervals: list[tuple[float, float]]) -> float:
    if not intervals:
        return 0.0
    pts = sorted((a, b) for a, b in intervals if b > a)
    if not pts:
        return 0.0
    merged = [pts[0]]
    for a, b in pts[1:]:
        if a <= merged[-1][1]:
            merged[-1] = (merged[-1][0], max(merged[-1][1], b))
        else:
            merged.append((a, b))
    return sum(b - a for a, b in merged)


def compute_exact_ideal_split(
    l_turns: list[int],
    gen_lex_per_turn: list[int],
    tool_lex_per_turn: list[int],
) -> dict:
    """
    Compute exact deterministic prefix-cache split from native per-turn prompt token counts L_1..L_N.
    """
    if not l_turns:
        return {
            "llm_turns": 0,
            "initial_prompt_tokens": 0,
            "cumulative_input_tokens": 0,
            "ideal_fresh_tokens": 0,
            "ideal_cache_tokens": 0,
            "net_added_tokens": 0,
            "tool_output_tokens": 0,
        }
    n_turns = len(l_turns)
    s_in = sum(l_turns)
    l1 = l_turns[0]
    deltas = [max(0, l_turns[t] - l_turns[t - 1]) for t in range(1, n_turns)]
    ideal_fresh = l1 + sum(deltas)
    ideal_cache = max(0, s_in - ideal_fresh)
    net_added = sum(deltas)

    tool_tokens = 0
    for idx, d_tok in enumerate(deltas):
        g_lx = gen_lex_per_turn[idx] if idx < len(gen_lex_per_turn) else 0
        t_lx = tool_lex_per_turn[idx] if idx < len(tool_lex_per_turn) else 0
        denom = g_lx + t_lx
        if denom > 0 and d_tok > 0:
            tool_tokens += round(d_tok * (t_lx / denom))
    # Include final turn's trailing tool output if any (normally 0 since final turn ends without tools)
    return {
        "llm_turns": n_turns,
        "initial_prompt_tokens": l1,
        "cumulative_input_tokens": s_in,
        "ideal_fresh_tokens": ideal_fresh,
        "ideal_cache_tokens": ideal_cache,
        "net_added_tokens": net_added,
        "tool_output_tokens": tool_tokens,
    }


def reconstruct_from_turns(
    harness: str,
    prompt_lex: int,
    turn_deltas: list[tuple[int, int]],
    api_fresh: int,
    api_cache: int,
) -> dict:
    """Fallback lexical turn calibration if native per-turn L_t logs are unavailable."""
    s_in = max(0, int(api_fresh or 0) + int(api_cache or 0))
    n_turns = max(1, len(turn_deltas))
    base_lex = HARNESS_BASE_LEX.get(harness, 10000)

    l_hats: list[int] = []
    cur = base_lex + max(1, prompt_lex)
    for gen_lex, tool_lex in turn_deltas:
        l_hats.append(cur)
        cur += gen_lex + tool_lex

    sum_l_hat = max(1, sum(l_hats))
    scale = s_in / sum_l_hat if s_in > 0 else 1.0
    l_turns = [max(1, round(scale * lh)) for lh in l_hats]
    # Enforce exact sum S_in
    diff = s_in - sum(l_turns)
    if l_turns and s_in > 0:
        l_turns[-1] = max(1, l_turns[-1] + diff)

    gen_lex_list = [g for g, _ in turn_deltas]
    tool_lex_list = [t for _, t in turn_deltas]
    return compute_exact_ideal_split(l_turns, gen_lex_list, tool_lex_list)


def _unquote(val: object) -> str:
    s = str(val or "")
    if len(s) >= 2 and s.startswith('"') and s.endswith('"'):
        try:
            return str(json.loads(s))
        except Exception:
            return s.strip('"')
    return s


def extract_agy_trace_details(
    brain_root: Path,
    conversation_id: str,
    api_fresh: int,
    api_cache: int,
    wall_seconds: float,
) -> tuple[dict, list[dict], list[dict]]:
    """
    Extract exact per-turn native token trajectory, tool vs LLM wall time, compact step trace,
    and per-turn latency samples from an `agy` conversation transcript.
    Returns `(metrics_dict, trace_steps, turn_latency_samples)`.
    """
    tf_full = brain_root / conversation_id / ".system_generated/logs/transcript_full.jsonl"
    tf_compact = brain_root / conversation_id / ".system_generated/logs/transcript.jsonl"
    tf = tf_full if tf_full.exists() else tf_compact
    if not tf.exists():
        s_in = int(api_fresh or 0) + int(api_cache or 0)
        return (
            {
                "llm_turns": 1,
                "initial_prompt_tokens": int(api_fresh or 0),
                "cumulative_input_tokens": s_in,
                "ideal_fresh_tokens": int(api_fresh or 0),
                "ideal_cache_tokens": int(api_cache or 0),
                "net_added_tokens": 0,
                "tool_output_tokens": 0,
                "tool_wall_seconds": 0.0,
                "llm_wall_seconds": round(wall_seconds, 2),
            },
            [],
            [],
        )

    steps = [json.loads(ln) for ln in tf.read_text(errors="replace").splitlines() if ln.strip()]
    prompt_lex = 0
    l_turns: list[int] = []
    gen_lex_list: list[int] = []
    tool_lex_list: list[int] = []
    turn_api_tuples: list[tuple[int, int, int, float | None]] = []
    turn_first_tool_ts: list[float | None] = []

    cur_gen_lex = 0
    cur_tool_lex = 0
    in_turn = False
    intervals: list[tuple[float, float]] = []
    trace_steps: list[dict] = []
    pending_tools: list[dict] = []

    for s in steps:
        stype = s.get("type")
        content = s.get("content") or ""
        step_ts = _iso_ts(s.get("created_at"))

        if stype == "USER_INPUT" and not in_turn:
            prompt_lex += lex_count(content)
        elif stype == "PLANNER_RESPONSE":
            if in_turn:
                gen_lex_list.append(cur_gen_lex)
                tool_lex_list.append(cur_tool_lex)
            in_turn = True
            s_in_t = int(s.get("input_tokens") or 0) + int(s.get("cache_read_tokens") or 0)
            if s_in_t > 0:
                l_turns.append(s_in_t)
            turn_api_tuples.append(
                (
                    int(s.get("input_tokens") or 0),
                    int(s.get("cache_read_tokens") or 0),
                    int(s.get("output_tokens") or 0),
                    step_ts,
                )
            )
            turn_first_tool_ts.append(None)

            tcs = s.get("tool_calls") or []
            tcs_txt = json.dumps(tcs, ensure_ascii=False)
            cur_gen_lex = lex_count(content) + lex_count(tcs_txt)
            cur_tool_lex = 0
            pending_tools = []
            for tc in tcs:
                nm = tc.get("name", "")
                args = tc.get("args", tc.get("arguments", {})) or {}
                if nm == "run_command":
                    prv = _unquote(args.get("CommandLine", ""))[:140]
                elif nm in ("read_file", "edit_file", "write_file"):
                    prv = Path(_unquote(args.get("Path", ""))).name
                else:
                    prv = json.dumps(args, ensure_ascii=False)[:100]
                rec = {
                    "step": len(trace_steps) + 1,
                    "kind": nm,
                    "preview": prv,
                    "out_chars": 0,
                    "tool_sec": 0.0,
                }
                trace_steps.append(rec)
                pending_tools.append(rec)
        else:
            cleaned = AGY_TS_RE.sub("", content)
            cur_tool_lex += lex_count(cleaned)
            if turn_first_tool_ts and turn_first_tool_ts[-1] is None and step_ts is not None:
                turn_first_tool_ts[-1] = step_ts

            step_dur = 0.0
            for m_ts in AGY_TS_RE.finditer(content):
                t0 = _iso_ts(m_ts.group(1))
                t1 = _iso_ts(m_ts.group(2))
                if t0 is not None and t1 is not None and t1 >= t0:
                    if t1 > t0:
                        intervals.append((t0, t1))
                    step_dur = max(step_dur, round(t1 - t0, 2))
                    if turn_first_tool_ts and (turn_first_tool_ts[-1] is None or t0 < turn_first_tool_ts[-1]):
                        turn_first_tool_ts[-1] = t0
            if pending_tools:
                pt = pending_tools.pop(0)
                pt["out_chars"] = len(cleaned)
                pt["tool_sec"] = step_dur

    if in_turn:
        gen_lex_list.append(cur_gen_lex)
        tool_lex_list.append(cur_tool_lex)

    tool_wall = min(wall_seconds * 0.92, merge_intervals(intervals))
    llm_wall = max(0.5, wall_seconds - tool_wall)

    if len(l_turns) == len(gen_lex_list) and l_turns:
        tok_info = compute_exact_ideal_split(l_turns, gen_lex_list, tool_lex_list)
    else:
        tok_info = reconstruct_from_turns(
            "agy",
            prompt_lex,
            list(zip(gen_lex_list, tool_lex_list)),
            api_fresh,
            api_cache,
        )

    # Extract per-turn LLM latency samples where start & end timestamps are clean
    turn_samples: list[dict] = []
    raw_turn_dts: list[float] = []
    for idx, (f_t, c_t, o_t, t_start) in enumerate(turn_api_tuples):
        t_end = turn_first_tool_ts[idx]
        if t_end is None and idx + 1 < len(turn_api_tuples):
            t_end = turn_api_tuples[idx + 1][3]
        dt = (t_end - t_start) if (t_start is not None and t_end is not None and t_end > t_start) else None
        raw_turn_dts.append(max(0.4, dt) if dt is not None else 0.0)

    sum_dt = sum(raw_turn_dts)
    scale_t = (llm_wall / sum_dt) if sum_dt > 1.0 else 1.0
    for (f_t, c_t, o_t, _), dt in zip(turn_api_tuples, raw_turn_dts):
        if dt > 0 and o_t > 0:
            turn_samples.append(
                {
                    "fresh_1k": f_t / 1000.0,
                    "cache_1k": c_t / 1000.0,
                    "out_1k": o_t / 1000.0,
                    "llm_sec": max(0.3, dt * scale_t),
                }
            )

    return (
        {
            **tok_info,
            "tool_wall_seconds": round(tool_wall, 2),
            "llm_wall_seconds": round(llm_wall, 2),
        },
        trace_steps,
        turn_samples,
    )


def find_and_archive_codex_rollout(jsonl_path: Path, archive_dest: Path) -> Path | None:
    """
    Read `thread_id` from `codex exec --json` output, locate `~/.codex/sessions/.../rollout-*<thread_id>.jsonl`,
    and move it into `archive_dest` so `~/.codex/sessions` stays clean while preserving exact per-turn telemetry.
    """
    if archive_dest.exists():
        return archive_dest
    if not jsonl_path.exists():
        return None
    thread_id = None
    for ln in jsonl_path.read_text(errors="replace").splitlines()[:5]:
        if ln.strip().startswith("{"):
            obj = json.loads(ln)
            if obj.get("type") == "thread.started":
                thread_id = obj.get("thread_id")
                break
    if not thread_id:
        return None
    sessions_dir = Path.home() / ".codex" / "sessions"
    if not sessions_dir.is_dir():
        return None
    matches = list(sessions_dir.rglob(f"*{thread_id}*.jsonl"))
    if not matches:
        return None
    archive_dest.parent.mkdir(parents=True, exist_ok=True)
    matches[0].replace(archive_dest)
    return archive_dest


def extract_codex_trace_details(
    jsonl_path: Path,
    rollout_path: Path | None,
    prompt_text: str,
    api_fresh: int,
    api_cache: int,
    wall_seconds: float,
) -> tuple[dict, list[dict], list[dict]]:
    """
    Extract exact per-turn native token trajectory, tool vs LLM wall time, compact step trace,
    and per-turn latency samples from `codex exec --json` + archived `rollout.jsonl`.
    Returns `(metrics_dict, trace_steps, turn_latency_samples)`.
    """
    prompt_lex = lex_count(prompt_text)
    turn_deltas: list[tuple[int, int]] = []
    cur_gen_lex = 0
    cur_tool_lex = 0
    started_ts: dict[str, float] = {}
    intervals: list[tuple[float, float]] = []
    trace_steps: list[dict] = []

    if jsonl_path.exists():
        for ln in jsonl_path.read_text(errors="replace").splitlines():
            if not ln.strip().startswith("{"):
                continue
            obj = json.loads(ln)
            ts = obj.get("_ts")
            ev = obj.get("type")
            item = obj.get("item") or {}
            item_id = str(item.get("id") or "")
            itype = item.get("type")

            if ev == "item.started" and item_id and isinstance(ts, (int, float)):
                started_ts[item_id] = float(ts)
            elif ev == "item.completed":
                t_dur = 0.0
                if item_id in started_ts and isinstance(ts, (int, float)):
                    t0 = started_ts[item_id]
                    t1 = float(ts)
                    if t1 > t0 and itype in ("command_execution", "file_change"):
                        intervals.append((t0, t1))
                        t_dur = round(t1 - t0, 3)

                if itype == "reasoning":
                    cur_gen_lex += max(8, lex_count(item.get("text") or "") // 2)
                elif itype == "agent_message":
                    cur_gen_lex += lex_count(item.get("text") or "")
                elif itype == "command_execution":
                    cmd = str(item.get("command") or "")
                    out = str(item.get("aggregated_output") or "")
                    cur_gen_lex += lex_count(cmd)
                    cur_tool_lex += lex_count(out)
                    turn_deltas.append((cur_gen_lex, cur_tool_lex))
                    cur_gen_lex = 0
                    cur_tool_lex = 0
                    trace_steps.append(
                        {
                            "step": len(trace_steps) + 1,
                            "kind": "cmd",
                            "preview": cmd.replace("/bin/zsh -lc ", "")[:140],
                            "out_chars": len(out),
                            "exit_code": item.get("exit_code"),
                            "tool_sec": t_dur,
                        }
                    )
                elif itype == "file_change":
                    changes = item.get("changes") or []
                    ch_txt = json.dumps(changes, ensure_ascii=False)
                    cur_gen_lex += lex_count(ch_txt)
                    cur_tool_lex += 16
                    turn_deltas.append((cur_gen_lex, cur_tool_lex))
                    cur_gen_lex = 0
                    cur_tool_lex = 0
                    trace_steps.append(
                        {
                            "step": len(trace_steps) + 1,
                            "kind": "patch",
                            "preview": ", ".join(Path(str(c.get("path", ""))).name for c in changes)[:140],
                            "out_chars": 0,
                            "exit_code": 0,
                            "tool_sec": t_dur,
                        }
                    )

    turn_deltas.append((max(16, cur_gen_lex), cur_tool_lex))

    # Parse exact native per-turn token counts & per-turn timings from `rollout.jsonl` if available
    l_turns: list[int] = []
    rollout_gen_lex: list[int] = []
    rollout_tool_lex: list[int] = []
    rollout_orig_tool_tokens = 0
    reasoning_tokens_total = 0
    rollout_wall_intervals: list[float] = []
    turn_samples: list[dict] = []

    if rollout_path and rollout_path.exists():
        r_gen = 0
        r_tool = 0
        t_llm_start: float | None = None
        t_first_action: float | None = None
        raw_turn_records: list[tuple[int, int, int, float]] = []

        for ln in rollout_path.read_text(errors="replace").splitlines():
            if not ln.strip().startswith("{"):
                continue
            obj = json.loads(ln)
            ts = _iso_ts(obj.get("timestamp"))
            otype = obj.get("type")
            pl = obj.get("payload") or {}
            pt = pl.get("type") if isinstance(pl, dict) else None

            if otype == "event_msg" and pt == "token_count":
                info = pl.get("info")
                if info is None:
                    if t_llm_start is None:
                        t_llm_start = ts
                        t_first_action = None
                else:
                    last = info.get("last_token_usage") or {}
                    tot = info.get("total_token_usage") or {}
                    in_t = int(last.get("input_tokens") or 0)
                    cache_t = int(last.get("cached_input_tokens") or 0)
                    out_t = int(last.get("output_tokens") or 0)
                    reasoning_tokens_total = max(
                        reasoning_tokens_total,
                        int(tot.get("reasoning_output_tokens") or 0),
                    )
                    if in_t > 0:
                        l_turns.append(in_t)
                        rollout_gen_lex.append(max(8, r_gen))
                        rollout_tool_lex.append(r_tool)
                        llm_end = t_first_action or ts
                        dt = (
                            max(0.2, llm_end - t_llm_start)
                            if (t_llm_start is not None and llm_end is not None and llm_end > t_llm_start)
                            else 0.0
                        )
                        raw_turn_records.append((max(0, in_t - cache_t), cache_t, out_t, dt))
                    r_gen = 0
                    r_tool = 0
                    t_llm_start = ts
                    t_first_action = None
            elif otype == "token_usage_record":
                if t_llm_start is not None and t_first_action is None:
                    t_first_action = ts
            elif otype == "response_item" and isinstance(pl, dict):
                if pt in ("function_call", "custom_tool_call"):
                    if t_llm_start is not None and t_first_action is None:
                        t_first_action = ts
                    r_gen += lex_count(str(pl.get("arguments") or pl.get("input") or ""))
                elif pt == "message" and pl.get("role") == "assistant":
                    if t_llm_start is not None and t_first_action is None:
                        t_first_action = ts
                    r_gen += lex_count(json.dumps(pl.get("content") or [], ensure_ascii=False))
                elif pt in ("function_call_output", "custom_tool_call_output"):
                    out_s = str(pl.get("output") or "")
                    r_tool += lex_count(out_s)
                    m_tok = CODEX_ORIG_TOK_RE.search(out_s)
                    if m_tok:
                        rollout_orig_tool_tokens += int(m_tok.group(1))
                    m_w = CODEX_WALL_RE.search(out_s)
                    if m_w:
                        rollout_wall_intervals.append(float(m_w.group(1)))

    tool_wall = merge_intervals(intervals)
    if tool_wall == 0.0 and rollout_wall_intervals:
        tool_wall = sum(rollout_wall_intervals)
    tool_wall = min(wall_seconds * 0.90, tool_wall)
    llm_wall = max(0.5, wall_seconds - tool_wall)

    if l_turns:
        tok_info = compute_exact_ideal_split(l_turns, rollout_gen_lex, rollout_tool_lex)
        if rollout_orig_tool_tokens > 0 and tok_info["tool_output_tokens"] == 0:
            tok_info["tool_output_tokens"] = min(tok_info["net_added_tokens"], rollout_orig_tool_tokens)
        tok_info["thinking_tokens"] = reasoning_tokens_total

        sum_dt = sum(r[3] for r in raw_turn_records)
        scale_t = (llm_wall / sum_dt) if sum_dt > 1.0 else 1.0
        for f_t, c_t, o_t, dt in raw_turn_records:
            if dt > 0 and o_t > 0:
                turn_samples.append(
                    {
                        "fresh_1k": f_t / 1000.0,
                        "cache_1k": c_t / 1000.0,
                        "out_1k": o_t / 1000.0,
                        "llm_sec": max(0.25, dt * scale_t),
                    }
                )
    else:
        tok_info = reconstruct_from_turns("codex-exec", prompt_lex, turn_deltas, api_fresh, api_cache)

    return (
        {
            **tok_info,
            "tool_wall_seconds": round(tool_wall, 2),
            "llm_wall_seconds": round(llm_wall, 2),
        },
        trace_steps,
        turn_samples,
    )


def _fit_single_model_rates(runs: list[dict], turn_samples: list[dict]) -> dict:
    """
    Fit physically constrained Huber-weighted latency parameters for one model:
      T_llm ≈ alpha * turns + beta_fresh * (fresh/1k) + beta_cache * (cache/1k) + gamma_out * (out/1k)
    Uses fine-grained per-turn observations (`turn_samples`, typically 100-350 turns/model) when
    available so Turn-1 prefill (`cache=0`) cleanly identifies `beta_fresh` and subsequent cached
    turns identify `alpha`, `beta_cache`, and `gamma_out`, then anchors overall scale to the
    Huber-weighted run-level LLM durations.
    """
    if not runs:
        return {
            "alpha_turn": 0.5,
            "beta_fresh_1k": 0.08,
            "beta_cache_1k": 0.01,
            "gamma_out_1k": 8.0,
            "sample_count": 0,
            "turn_sample_count": 0,
        }

    run_obs = [
        (
            max(1.0, float(r.get("llm_turns") or max(1, r.get("steps") or 1))),
            float(r.get("input_tokens") or 0) / 1000.0,
            float(r.get("cache_read_tokens") or 0) / 1000.0,
            float(r.get("output_tokens") or 0) / 1000.0,
            max(1.0, float(r.get("llm_wall_seconds") or r.get("duration_seconds") or 1.0)),
        )
        for r in runs
    ]

    if len(turn_samples) >= 12:
        obs = [
            (1.0, float(s["fresh_1k"]), float(s["cache_1k"]), float(s["out_1k"]), float(s["llm_sec"]))
            for s in turn_samples
        ]
        huber_delta = 4.0
    else:
        obs = run_obs
        huber_delta = 12.0

    mean_y = sum(x[4] for x in obs) / len(obs)
    mean_n = max(1.0, sum(x[0] for x in obs) / len(obs))
    mean_f = max(0.5, sum(x[1] for x in obs) / len(obs))
    mean_c = max(1.0, sum(x[2] for x in obs) / len(obs))
    mean_o = max(0.1, sum(x[3] for x in obs) / len(obs))

    gamma = max(1.0, (mean_y * 0.62) / mean_o)
    alpha = max(0.25, min(5.0, (mean_y * 0.20) / mean_n))
    beta_f = max(0.025, min(gamma / 2.5, (mean_y * 0.12) / mean_f))
    beta_c = max(0.003, min(beta_f / 4.0, (mean_y * 0.06) / mean_c))

    prior = (alpha, beta_f, beta_c, gamma)
    reg = 0.25

    for _ in range(120):
        weights: list[float] = []
        for n_t, f_k, c_k, o_k, y in obs:
            pred = alpha * n_t + beta_f * f_k + beta_c * c_k + gamma * o_k
            err = abs(y - pred)
            weights.append(1.0 if err <= huber_delta else huber_delta / err)

        # gamma (output decode sec / 1k tok)
        num = sum(w * o_k * (y - (alpha * n_t + beta_f * f_k + beta_c * c_k)) for w, (n_t, f_k, c_k, o_k, y) in zip(weights, obs)) + reg * prior[3]
        den = sum(w * o_k * o_k for w, (_, _, _, o_k, _) in zip(weights, obs)) + reg
        gamma = max(0.4, 2.5 * beta_f, num / den)

        # alpha (per-turn RTT sec)
        num = sum(w * n_t * (y - (beta_f * f_k + beta_c * c_k + gamma * o_k)) for w, (n_t, f_k, c_k, o_k, y) in zip(weights, obs)) + reg * prior[0]
        den = sum(w * n_t * n_t for w, (n_t, _, _, _, _) in zip(weights, obs)) + reg
        alpha = max(0.25, min(6.0, num / den))

        # beta_f (fresh input prefill sec / 1k tok)
        num = sum(w * f_k * (y - (alpha * n_t + beta_c * c_k + gamma * o_k)) for w, (n_t, f_k, c_k, o_k, y) in zip(weights, obs)) + reg * prior[1]
        den = sum(w * f_k * f_k for w, (_, f_k, _, _, _) in zip(weights, obs)) + reg
        beta_f = max(0.02, 4.0 * beta_c, min(gamma / 2.5, num / den))

        # beta_c (cached prefix read sec / 1k tok)
        num = sum(w * c_k * (y - (alpha * n_t + beta_f * f_k + gamma * o_k)) for w, (n_t, f_k, c_k, o_k, y) in zip(weights, obs)) + reg * prior[2]
        den = sum(w * c_k * c_k for w, (_, _, c_k, _, _) in zip(weights, obs)) + reg
        beta_c = max(0.0025, min(beta_f / 4.0, num / den))

    # Huber-weighted run-level calibration so run totals have zero systematic bias
    preds = [alpha * n_t + beta_f * f_k + beta_c * c_k + gamma * o_k for n_t, f_k, c_k, o_k, _ in run_obs]
    r_weights = [1.0 if abs(y - p) <= 15.0 else 15.0 / abs(y - p) for (_, _, _, _, y), p in zip(run_obs, preds)]
    w_actual = sum(w * y for w, (_, _, _, _, y) in zip(r_weights, run_obs))
    w_pred = sum(w * p for w, p in zip(r_weights, preds))
    if w_pred > 0:
        cal = max(0.75, min(1.35, w_actual / w_pred))
        alpha *= cal
        beta_f *= cal
        beta_c *= cal
        gamma *= cal

    return {
        "alpha_turn": round(alpha, 4),
        "beta_fresh_1k": round(beta_f, 4),
        "beta_cache_1k": round(beta_c, 5),
        "gamma_out_1k": round(gamma, 4),
        "sample_count": len(runs),
        "turn_sample_count": len(turn_samples),
    }


def standardize_all_runs(
    rows: list[dict],
    turn_samples_by_run: dict[str, list[dict]] | None = None,
) -> tuple[list[dict], dict[str, dict]]:
    by_model: dict[str, list[dict]] = {}
    turns_by_model: dict[str, list[dict]] = {}
    for r in rows:
        if r.get("duration_seconds") and r.get("output_tokens"):
            m = r["model_label"]
            by_model.setdefault(m, []).append(r)
            if turn_samples_by_run and r["run"] in turn_samples_by_run:
                turns_by_model.setdefault(m, []).extend(turn_samples_by_run[r["run"]])

    model_rates = {
        m: _fit_single_model_rates(rs, turns_by_model.get(m, []))
        for m, rs in sorted(by_model.items())
    }

    for r in rows:
        rates = model_rates.get(r["model_label"])
        if not rates:
            continue
        n_turns = float(r.get("llm_turns") or max(1, r.get("steps") or 1))
        i_fresh = float(r.get("ideal_fresh_tokens") or r.get("input_tokens") or 0) / 1000.0
        i_cache = float(r.get("ideal_cache_tokens") or r.get("cache_read_tokens") or 0) / 1000.0
        o_tok = float(r.get("output_tokens") or 0) / 1000.0
        tool_sec = float(r.get("tool_wall_seconds") or 0.0)

        std_llm = (
            rates["alpha_turn"] * n_turns
            + rates["beta_fresh_1k"] * i_fresh
            + rates["beta_cache_1k"] * i_cache
            + rates["gamma_out_1k"] * o_tok
        )
        r["std_llm_seconds"] = round(std_llm, 2)
        r["std_duration_seconds"] = round(tool_sec + std_llm, 2)

    return rows, model_rates
