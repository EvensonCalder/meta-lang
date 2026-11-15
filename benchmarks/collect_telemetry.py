#!/usr/bin/env python3
# Licensed under the Apache License, Version 2.0
"""
Telemetry & Tool-Call Trace Extractor for Headless Agent Runs (`agy --output-format json`).

Extracts token usage, wall-clock duration, and fine-grained tool-call trace statistics
(total trajectory steps, `read_file` count, relative-path errors, `rg`/`grep` calls,
`mela` CLI calls, and step index of first file edit) from agent JSON outputs and
conversation `transcript.jsonl` logs.
"""

from __future__ import annotations

import argparse
import json
import re
from pathlib import Path


def _unquote(val: object) -> str:
    s = str(val or "")
    if len(s) >= 2 and s.startswith('"') and s.endswith('"'):
        try:
            return str(json.loads(s))
        except Exception:
            return s.strip('"')
    return s


def parse_transcript(brain_root: Path, conversation_id: str) -> dict:
    tf = brain_root / conversation_id / ".system_generated/logs/transcript.jsonl"
    if not tf.exists():
        return {}

    total_steps = 0
    read_file_calls = 0
    relative_path_errors = 0
    edit_calls = 0
    first_edit_step = None
    rg_calls = 0
    mela_calls = 0

    for line in tf.read_text(errors="replace").splitlines():
        if not line.strip():
            continue
        obj = json.loads(line)
        step_idx = obj.get("step_index", total_steps)
        total_steps = max(total_steps, step_idx)

        for tc in obj.get("tool_calls", []):
            name = tc.get("name", "")
            args = tc.get("args", tc.get("arguments", {})) or {}
            if name == "read_file":
                read_file_calls += 1
                p = _unquote(args.get("Path", ""))
                if p and not p.startswith("/"):
                    relative_path_errors += 1
            elif name in ("edit_file", "write_file"):
                edit_calls += 1
                p = _unquote(args.get("Path", ""))
                if p and not p.startswith("/"):
                    relative_path_errors += 1
                if first_edit_step is None:
                    first_edit_step = step_idx
            elif name == "run_command":
                cmd = _unquote(args.get("CommandLine", ""))
                if re.search(r"(^|\s|&&|\||;)(rg|grep)\b", cmd):
                    rg_calls += 1
                if re.search(r"(^|\s|&&|\||;)melao?\b", cmd):
                    mela_calls += len(
                        re.findall(
                            r"\bmelao?\s+(?:--root\s+\S+\s+)?(context|search|inspect|explain|hash|check|status|graph)",
                            cmd,
                        )
                    ) or 1
                if re.search(r"(write_text\(|open\([^)]*['\"]w['\"]|sed\s+-i|perl\s+-[a-z]*i)", cmd):
                    edit_calls += 1
                    if first_edit_step is None:
                        first_edit_step = step_idx

    return {
        "steps": total_steps,
        "read_file_calls": read_file_calls,
        "relative_path_errors": relative_path_errors,
        "edit_calls": edit_calls,
        "first_edit_step": first_edit_step,
        "rg_calls": rg_calls,
        "mela_calls": mela_calls,
    }


def extract_codex_metrics(jsonl_file: Path, objects: list[dict]) -> dict:
    usage = {}
    commands = 0
    read_cmds = 0
    edit_calls = 0
    first_edit_step = None
    rg_calls = 0
    mela_calls = 0

    for obj in objects:
        if obj.get("type") == "turn.completed":
            usage = obj.get("usage", {}) or usage
        elif obj.get("type") == "item.completed":
            item = obj.get("item", {}) or {}
            if item.get("type") == "command_execution":
                commands += 1
                cmd = str(item.get("command", ""))
                if re.search(r"(^|\s|&&|\||;|')(sed\s+-n|cat|head|tail|rtk\s+read)\b", cmd):
                    read_cmds += 1
                if re.search(r"(^|\s|&&|\||;|')(rg|grep)\b", cmd):
                    rg_calls += 1
                if re.search(r"(^|\s|&&|\||;|')melao?\b", cmd):
                    mela_calls += len(
                        re.findall(
                            r"\bmelao?\s+(?:--root\s+\S+\s+)?(context|search|inspect|explain|hash|check|status|graph)",
                            cmd,
                        )
                    ) or 1
                if re.search(r"(write_text\(|open\([^)]*['\"]w['\"]|sed\s+-i|perl\s+-[a-z]*i|apply_patch)", cmd):
                    edit_calls += 1
                    if first_edit_step is None:
                        first_edit_step = commands

    total_in = usage.get("input_tokens", 0)
    cached_in = usage.get("cached_input_tokens", 0)
    uncached_in = max(0, total_in - cached_in)
    out_tok = usage.get("output_tokens", 0)
    return {
        "run": jsonl_file.stem,
        "harness": "codex-exec",
        "cli_status": "completed" if usage else "incomplete",
        "input_tokens": uncached_in,
        "output_tokens": out_tok,
        "cache_read_tokens": cached_in,
        "total_tokens": total_in + out_tok,
        "steps": commands,
        "read_file_calls": read_cmds,
        "relative_path_errors": 0,
        "edit_calls": edit_calls,
        "first_edit_step": first_edit_step,
        "rg_calls": rg_calls,
        "mela_calls": mela_calls,
    }


def extract_run_metrics(json_file: Path, brain_root: Path) -> dict:
    raw_lines = [l for l in json_file.read_text().splitlines() if l.strip().startswith("{")]
    if not raw_lines:
        return {"run": json_file.stem, "status": "EMPTY"}
    objects = [json.loads(l) for l in raw_lines]
    if objects[0].get("type") == "thread.started":
        return extract_codex_metrics(json_file, objects)
    data = objects[-1]
    usage = data.get("usage", {})
    cid = data.get("conversation_id", "")
    trace = parse_transcript(brain_root, cid) if cid else {}
    return {
        "run": json_file.stem,
        "conversation_id": cid,
        "cli_status": data.get("status"),
        "duration_seconds": round(float(data.get("duration_seconds", 0.0)), 2),
        "input_tokens": usage.get("input_tokens", 0),
        "output_tokens": usage.get("output_tokens", 0),
        "thinking_tokens": usage.get("thinking_tokens", 0),
        "cache_read_tokens": usage.get("cache_read_tokens", 0),
        "total_tokens": usage.get("total_tokens", 0),
        **trace,
    }


def main() -> None:
    parser = argparse.ArgumentParser(description="Collect agent run telemetry and trace statistics.")
    parser.add_argument("json_files", nargs="+", type=Path, help="agy --output-format json files")
    parser.add_argument(
        "--brain-root",
        type=Path,
        default=Path.home() / ".gemini/antigravity-cli/brain",
        help="Directory containing headless CLI conversation transcripts",
    )
    parser.add_argument("-o", "--output", type=Path, help="Write JSON summary to file")
    args = parser.parse_args()

    rows = [extract_run_metrics(jf, args.brain_root) for jf in args.json_files]
    text = json.dumps(rows, indent=2)
    if args.output:
        args.output.parent.mkdir(parents=True, exist_ok=True)
        args.output.write_text(text + "\n")
    else:
        print(text)


if __name__ == "__main__":
    main()
