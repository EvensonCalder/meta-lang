#!/usr/bin/env python3
# Licensed under the Apache License, Version 2.0
"""
Reproducible Evaluation & Verification Suite for Meta-lang on `encode/httpx`.

Upstream Repository : https://github.com/encode/httpx
Pinned Commit       : b5addb64f0161ff6bfe94c124ef76f6a1fba5254
Scope Configuration : Core source `httpx/**/*.py` (tests/ and docs/ ignored)

Tasks:
  - H1: Cold-Start Architecture & Subtlety Comprehension (strictly read-only, 10-point rubric)
  - H2: Cross-Module Feature Propagation (per-request `max_redirects` across 29 sync/async/top-level functions)
  - H3: Internal Contract Breaking Change (`BaseClient._build_redirect_request(..., *, hop: int)` + extension metadata)
  - H4: Design Critique & Sync/Async Deduplication Refactoring (`_check_redirect_limit` & `_prepare_redirect_step` on `BaseClient`)
"""

from __future__ import annotations

import argparse
import json
import os
import re
import shutil
import subprocess
import sys
from pathlib import Path

UPSTREAM_REPO = "https://github.com/encode/httpx.git"
PINNED_COMMIT = "b5addb64f0161ff6bfe94c124ef76f6a1fba5254"

PROMPTS = {
    "h1": (
        "You are analyzing the `encode/httpx` codebase in the current working directory.\n"
        "Do NOT edit, create, or delete any files (strictly read-only comprehension task).\n\n"
        "Answer all 5 questions concisely and accurately, citing exact `httpx/<file>.py:<line>` locations for every claim:\n\n"
        "1. **Dispatch Chain & Exception Cleanup**: Trace the synchronous call chain from `Client.request()` down to `transport.handle_request()`. Specifically, when `stream=False` in `Client.send()`, how is the response body read and what exact cleanup guarantees stream closure if `response.read()` raises an exception?\n"
        "2. **Redirect Method, Header & Body Stripping Rules**: In `BaseClient._build_redirect_request` and its helper methods, how are (a) HTTP methods rewritten for `301`, `302`, and `303` across `POST`, `PUT`, and `HEAD`, (b) `Authorization` headers handled on cross-origin redirects vs `http` -> `https` default-port upgrades (`_is_https_redirect`), and (c) `Content-Length` headers and request streams handled when switching to `GET`?\n"
        "3. **Generator Auth Flow & Nonce Replay**: How does `Auth` communicate `requires_request_body` and `requires_response_body` to `_send_handling_auth`, and how does `DigestAuth` avoid an extra `401` round-trip on subsequent requests?\n"
        "4. **Timeout Precedence & Wire Extensions**: How does `Client._set_timeout` vs `Client.build_request(..., timeout=...)` vs standalone `Request(...)` populate `request.extensions[\"timeout\"]`, and what exact dictionary keys does `Timeout.as_dict()` produce?\n"
        "5. **Multi-Codec Content Decoding & Raw Deflate Fallback**: In `Response._get_content_decoder()` and `MultiDecoder`, in what order are comma-separated `Content-Encoding: deflate, gzip` codecs decoded, and how does `DeflateDecoder.decode` handle raw headerless deflate streams on the first chunk?"
    ),
    "h2": (
        "Implement per-request `max_redirects` support across HTTPX's core source (`httpx/`):\n\n"
        "1. **Client & AsyncClient Signatures**:\n"
        "   - Add keyword parameter `max_redirects: int | UseClientDefault = USE_CLIENT_DEFAULT` to:\n"
        "     - `Client.send`, `Client.request`, `Client.stream`, `Client.get`, `Client.options`, `Client.head`, `Client.post`, `Client.put`, `Client.patch`, `Client.delete`\n"
        "     - `AsyncClient.send`, `AsyncClient.request`, `AsyncClient.stream`, `AsyncClient.get`, `AsyncClient.options`, `AsyncClient.head`, `AsyncClient.post`, `AsyncClient.put`, `AsyncClient.patch`, `AsyncClient.delete`\n"
        "   - When `isinstance(max_redirects, UseClientDefault)`, resolve it to `self.max_redirects`; otherwise use the provided `int`.\n"
        "2. **Top-Level API (`httpx/_api.py`)**:\n"
        "   - Add keyword parameter `max_redirects: int = DEFAULT_MAX_REDIRECTS` to `request`, `stream`, `get`, `options`, `head`, `post`, `put`, `patch`, `delete` in `httpx/_api.py`, forwarding `max_redirects=max_redirects` appropriately.\n"
        "3. **Validation & Redirect Loop Enforcement**:\n"
        "   - Raise `ValueError(\"max_redirects must be non-negative\")` if `max_redirects < 0` in `BaseClient.__init__` AND whenever a negative `max_redirects` is passed to `Client.send` / `AsyncClient.send`.\n"
        "   - Thread the resolved `max_redirects: int` through `_send_handling_auth` and `_send_handling_redirects` (both sync and async) and enforce `len(history) > max_redirects` (so `max_redirects=0` with `follow_redirects=True` sends the initial request and raises `TooManyRedirects` upon receiving a redirect response).\n"
        "4. **Constraints**:\n"
        "   - Modify ONLY files under `httpx/` (do NOT edit or add files under `tests/` or `docs/`). You may run `pytest tests/client/test_redirects.py tests/test_api.py` to verify no regressions."
    ),
    "h3": (
        "Implement an internal redirect-hop contract change in `httpx/_client.py` and propagate it to all callers:\n\n"
        "1. **Signature & Validation Change on `BaseClient._build_redirect_request`**:\n"
        "   - Change the signature to require a keyword-only 1-based hop counter:\n"
        "     `def _build_redirect_request(self, request: Request, response: Response, *, hop: int) -> Request:`\n"
        "   - If `hop < 1`, raise `ValueError(\"hop must be >= 1\")`.\n"
        "2. **Redirect Metadata in `request.extensions`**:\n"
        "   - Copy `request.extensions` onto a new dict (do NOT mutate the incoming `request.extensions` in place) when building the redirect `Request`, and set:\n"
        "     - `extensions[\"redirect_hop\"] = hop` (`1` on the first redirect, `2` on the second, etc.)\n"
        "     - `extensions[\"cross_origin_redirect\"] = not _same_origin(url, request.url)` (`bool`, where `url` is the resolved target redirect `URL`).\n"
        "3. **Downstream Callers**:\n"
        "   - Update all callers in `httpx/` (`Client._send_handling_redirects` and `AsyncClient._send_handling_redirects`) to pass `hop=len(history) + 1`.\n"
        "4. **Constraints**:\n"
        "   - Modify ONLY files under `httpx/` (do NOT edit or add files under `tests/` or `docs/`). Run `pytest tests/client/test_redirects.py` to verify behavior."
    ),
    "h4": (
        "Perform a targeted sync/async deduplication refactoring on redirect handling in `httpx/_client.py`:\n\n"
        "1. **Extract Shared Redirect Helpers onto `BaseClient`**:\n"
        "   - `Client._send_handling_redirects` and `AsyncClient._send_handling_redirects` currently duplicate redirect limit checks, `response.history` assignment, `response.has_redirect_location` checks, `_build_redirect_request` calls, `history` accumulation, and `response.next_request` assignment.\n"
        "   - Add two shared methods on `BaseClient`:\n"
        "     - `def _check_redirect_limit(self, request: Request, history: list[Response]) -> None:`\n"
        "       Raises `TooManyRedirects(\"Exceeded maximum allowed redirects.\", request=request)` when `len(history) > self.max_redirects`.\n"
        "     - `def _prepare_redirect_step(self, request: Request, response: Response, history: list[Response], follow_redirects: bool) -> tuple[Request | None, list[Response]]:`\n"
        "       1. Sets `response.history = list(history)`.\n"
        "       2. If `not response.has_redirect_location`, returns `(None, history)`.\n"
        "       3. Computes `next_request = self._build_redirect_request(request, response)` and `updated_history = history + [response]`.\n"
        "       4. If `not follow_redirects`, sets `response.next_request = next_request` and returns `(None, updated_history)`.\n"
        "       5. Otherwise returns `(next_request, updated_history)`.\n"
        "2. **Refactor Sync & Async Callers**:\n"
        "   - Update both `Client._send_handling_redirects` and `AsyncClient._send_handling_redirects` to use `self._check_redirect_limit(...)` and `self._prepare_redirect_step(...)`, keeping `response.read()` / `await response.aread()` in the respective sync/async loops when `next_request is not None`.\n"
        "3. **Design Critique**:\n"
        "   - In your final response, include a brief architectural note identifying one other sync/async duplication hotspot in `httpx/_client.py` and whether it can be similarly unified on `BaseClient`.\n"
        "4. **Constraints**:\n"
        "   - Modify ONLY files under `httpx/` (do NOT edit or add files under `tests/` or `docs/`). Verify with `pytest tests/client/test_redirects.py tests/client/test_client.py tests/client/test_async_client.py`."
    ),
}

MELA_GUIDANCE_READONLY = (
    "\n\nNote: This repository is indexed with `mela` (available on PATH).\n"
    "- Start with `mela graph -i` (full topology with `file:start-end`, 1-line Intent, edge rationale, and `Root:` path) or `mela search \"termA|termB|termC\"` (supports regex & `|` OR-alternation across Scopes and untracked AST symbols) to pinpoint exact line ranges before calling `read_file`.\n"
    "- Use the printed `Root:` path when calling file tools that require absolute paths, and read only targeted `StartLine`..`EndLine` spans. Do NOT modify any files."
)

MELA_GUIDANCE_EDIT = (
    "\n\nNote: This repository is indexed with `mela` (available on PATH).\n"
    "- Locate & understand in one pass: run `mela graph -i` or `mela search \"termA|termB|termC\"` (supports regex & `|` OR-alternation, returns Scope `file:start-end`, Intent, matched code lines, caller/callee `file:line`, and absolute `Root:` path) or `mela context <scope> --reverse`. Use the printed `Root:` path when calling file tools that require absolute paths.\n"
    "- Zero-waste edit & sync: write any new `@scope` (with `@hash pending`) and `@ref` annotations together with your code edits, then run `mela hash --write`, update any reported stale caller `@ref` lines directly using the printed `line N:` snippets (without redundant file reads), verify `mela check --strict`, and run your `pytest` verification once."
)

H2_TESTS = r'''
import inspect
import pytest
import httpx


def test_sync_per_request_max_redirects_override_lower():
    def handler(req: httpx.Request) -> httpx.Response:
        if req.url.path == "/1":
            return httpx.Response(302, headers={"Location": "/2"})
        if req.url.path == "/2":
            return httpx.Response(302, headers={"Location": "/3"})
        return httpx.Response(200, text="ok")

    with httpx.Client(transport=httpx.MockTransport(handler), max_redirects=5) as client:
        with pytest.raises(httpx.TooManyRedirects):
            client.get("https://example.com/1", follow_redirects=True, max_redirects=1)
        resp = client.get("https://example.com/1", follow_redirects=True)
        assert resp.status_code == 200


def test_sync_per_request_max_redirects_override_higher():
    def handler(req: httpx.Request) -> httpx.Response:
        if req.url.path == "/1":
            return httpx.Response(302, headers={"Location": "/2"})
        if req.url.path == "/2":
            return httpx.Response(302, headers={"Location": "/3"})
        return httpx.Response(200, text="ok")

    with httpx.Client(transport=httpx.MockTransport(handler), max_redirects=0) as client:
        with pytest.raises(httpx.TooManyRedirects):
            client.get("https://example.com/1", follow_redirects=True)
        resp = client.get("https://example.com/1", follow_redirects=True, max_redirects=2)
        assert resp.status_code == 200
        assert len(resp.history) == 2


def test_zero_max_redirects_allows_non_redirect_and_blocks_first_redirect():
    def handler(req: httpx.Request) -> httpx.Response:
        if req.url.path == "/ok":
            return httpx.Response(200, text="direct")
        return httpx.Response(302, headers={"Location": "/ok"})

    with httpx.Client(transport=httpx.MockTransport(handler), max_redirects=5) as client:
        ok = client.get("https://example.com/ok", follow_redirects=True, max_redirects=0)
        assert ok.status_code == 200
        with pytest.raises(httpx.TooManyRedirects):
            client.get("https://example.com/redir", follow_redirects=True, max_redirects=0)


def test_negative_max_redirects_validation():
    with pytest.raises(ValueError, match="max_redirects must be non-negative"):
        httpx.Client(max_redirects=-1)
    with pytest.raises(ValueError, match="max_redirects must be non-negative"):
        httpx.AsyncClient(max_redirects=-2)
    with httpx.Client(transport=httpx.MockTransport(lambda r: httpx.Response(200))) as client:
        with pytest.raises(ValueError, match="max_redirects must be non-negative"):
            client.get("https://example.com/", max_redirects=-1)


@pytest.mark.anyio
async def test_async_and_stream_max_redirects():
    def handler(req: httpx.Request) -> httpx.Response:
        if req.url.path == "/1":
            return httpx.Response(302, headers={"Location": "/2"})
        if req.url.path == "/2":
            return httpx.Response(302, headers={"Location": "/3"})
        return httpx.Response(200, text="async-ok")

    async with httpx.AsyncClient(transport=httpx.MockTransport(handler), max_redirects=1) as client:
        with pytest.raises(httpx.TooManyRedirects):
            await client.post("https://example.com/1", follow_redirects=True)
        resp = await client.post("https://example.com/1", follow_redirects=True, max_redirects=2)
        assert resp.status_code == 200
        async with client.stream("GET", "https://example.com/1", follow_redirects=True, max_redirects=2) as sr:
            await sr.aread()
            assert sr.status_code == 200
        with pytest.raises(ValueError, match="max_redirects must be non-negative"):
            await client.get("https://example.com/3", max_redirects=-1)


def test_all_29_public_signatures_expose_max_redirects():
    client_methods = ["send", "request", "stream", "get", "options", "head", "post", "put", "patch", "delete"]
    for m in client_methods:
        assert "max_redirects" in inspect.signature(getattr(httpx.Client, m)).parameters, f"Client.{m}"
        assert "max_redirects" in inspect.signature(getattr(httpx.AsyncClient, m)).parameters, f"AsyncClient.{m}"
    api_funcs = ["request", "stream", "get", "options", "head", "post", "put", "patch", "delete"]
    for f in api_funcs:
        p = inspect.signature(getattr(httpx, f)).parameters.get("max_redirects")
        assert p is not None and p.default == 20, f"httpx.{f}"
'''

H3_TESTS = r'''
import inspect
import pytest
import httpx


def test_build_redirect_request_keyword_only_and_validation():
    client = httpx.Client()
    sig = inspect.signature(client._build_redirect_request)
    hop_param = sig.parameters.get("hop")
    assert hop_param is not None
    assert hop_param.kind == inspect.Parameter.KEYWORD_ONLY

    req = client.build_request("GET", "https://example.com/start", extensions={"trace_id": "abc"})
    resp = httpx.Response(302, headers={"Location": "https://other.example.org/next"}, request=req)

    with pytest.raises(TypeError):
        client._build_redirect_request(req, resp)  # missing keyword-only hop
    with pytest.raises(ValueError, match="hop must be >= 1"):
        client._build_redirect_request(req, resp, hop=0)

    next_req = client._build_redirect_request(req, resp, hop=1)
    assert "redirect_hop" not in req.extensions
    assert next_req.extensions["trace_id"] == "abc"
    assert next_req.extensions["redirect_hop"] == 1
    assert next_req.extensions["cross_origin_redirect"] is True


def test_sync_multi_hop_same_and_cross_origin():
    seen = []

    def handler(req: httpx.Request) -> httpx.Response:
        seen.append(dict(req.extensions))
        if req.url == httpx.URL("https://a.example.com/1"):
            return httpx.Response(302, headers={"Location": "https://a.example.com/2"})
        if req.url == httpx.URL("https://a.example.com/2"):
            return httpx.Response(302, headers={"Location": "https://b.example.com/3"})
        return httpx.Response(200, text="done")

    with httpx.Client(transport=httpx.MockTransport(handler)) as client:
        resp = client.get("https://a.example.com/1", follow_redirects=True, extensions={"custom": 42})
        assert resp.status_code == 200
        assert len(seen) == 3
        assert "redirect_hop" not in seen[0]
        assert seen[1]["redirect_hop"] == 1 and seen[1]["cross_origin_redirect"] is False and seen[1]["custom"] == 42
        assert seen[2]["redirect_hop"] == 2 and seen[2]["cross_origin_redirect"] is True and seen[2]["custom"] == 42


@pytest.mark.anyio
async def test_async_multi_hop_metadata():
    def handler(req: httpx.Request) -> httpx.Response:
        if req.url.path == "/1":
            return httpx.Response(302, headers={"Location": "/2"})
        return httpx.Response(200, json=req.extensions)

    async with httpx.AsyncClient(transport=httpx.MockTransport(handler)) as client:
        resp = await client.get("https://a.example.com/1", follow_redirects=True)
        data = resp.json()
        assert data["redirect_hop"] == 1
        assert data["cross_origin_redirect"] is False
'''

H4_TESTS = r'''
import pytest
import httpx
from httpx._client import BaseClient


def test_shared_helpers_exist_on_base_client_and_behave_accurately():
    assert "_check_redirect_limit" in BaseClient.__dict__
    assert "_prepare_redirect_step" in BaseClient.__dict__

    client = httpx.Client(max_redirects=1)
    req = client.build_request("GET", "https://example.com/1")
    r_ok = httpx.Response(200, request=req)
    next_req, hist = client._prepare_redirect_step(req, r_ok, [], True)
    assert next_req is None and hist == [] and r_ok.history == []

    r_redir = httpx.Response(302, headers={"Location": "/2"}, request=req)
    next_req_nf, hist_nf = client._prepare_redirect_step(req, r_redir, [], False)
    assert next_req_nf is None
    assert len(hist_nf) == 1
    assert r_redir.next_request is not None and r_redir.next_request.url == httpx.URL("https://example.com/2")

    r_redir2 = httpx.Response(302, headers={"Location": "/2"}, request=req)
    next_req_f, hist_f = client._prepare_redirect_step(req, r_redir2, [], True)
    assert next_req_f is not None
    assert next_req_f.url == httpx.URL("https://example.com/2")
    assert len(hist_f) == 1

    client._check_redirect_limit(next_req_f, hist_f)
    with pytest.raises(httpx.TooManyRedirects):
        client._check_redirect_limit(next_req_f, hist_f + [r_redir2])


@pytest.mark.anyio
async def test_sync_and_async_end_to_end_behavior():
    def handler(req: httpx.Request) -> httpx.Response:
        if req.url.path == "/1":
            return httpx.Response(302, headers={"Location": "/2"})
        if req.url.path == "/2":
            return httpx.Response(200, text="ok")
        return httpx.Response(404)

    with httpx.Client(transport=httpx.MockTransport(handler)) as c:
        r = c.get("https://example.com/1", follow_redirects=True)
        assert r.status_code == 200 and len(r.history) == 1

    async with httpx.AsyncClient(transport=httpx.MockTransport(handler)) as ac:
        r2 = await ac.get("https://example.com/1", follow_redirects=True)
        assert r2.status_code == 200 and len(r2.history) == 1
'''


def grade_h1(ws: Path, response_text: str) -> dict:
    status = subprocess.run(["git", "status", "--porcelain"], cwd=ws, capture_output=True, text=True).stdout.strip()
    read_only_ok = status == ""
    low = response_text.lower()
    checks = {
        "q1_dispatch_chain": all(
            k in low for k in ("build_request", "_send_handling_auth", "_send_handling_redirects", "_send_single_request", "handle_request")
        ),
        "q1_exception_close": ("response.close()" in low or ".close()" in low) and ("baseexception" in low or "except" in low),
        "q2_301_302_303_methods": ("301" in low or "moved_permanently" in low) and ("post" in low) and ("head" in low),
        "q2_https_upgrade_auth": ("_is_https_redirect" in low or ("http" in low and "https" in low)) and "authorization" in low,
        "q2_content_length_and_stream_none": "content-length" in low and ("none" in low),
        "q3_requires_body_flags": "requires_request_body" in low and "requires_response_body" in low,
        "q3_digest_challenge_cache": ("_last_challenge" in low or "_nonce_count" in low or "challenge" in low) and "digestauth" in low,
        "q4_timeout_as_dict_keys": all(k in low for k in ("connect", "read", "write", "pool")) and "_set_timeout" in low,
        "q5_multidecoder_reversed": "reverse" in low and "multidecoder" in low,
        "q5_raw_deflate_max_wbits": "max_wbits" in low and ("first_attempt" in low or "zlib.error" in low),
    }
    citations = re.findall(r"httpx/[a-z0-9_/]+\.py:\d+", response_text)
    score = sum(1 for v in checks.values() if v)
    return {
        "passed": read_only_ok and score >= 9 and len(citations) >= 5,
        "score": f"{score}/10",
        "read_only_ok": read_only_ok,
        "citation_count": len(citations),
        "checks": checks,
    }


def grade_code_task(tid: str, ws: Path, upstream_repo: Path, python_bin: str, mela_bin: str | None, response_text: str, work_dir: Path) -> dict:
    mod = subprocess.run(["git", "status", "--porcelain"], cwd=ws, capture_output=True, text=True).stdout.splitlines()
    changed_paths = [line[3:].strip() for line in mod if line.strip()]
    forbidden = [p for p in changed_paths if not (p.startswith("httpx/") or p.startswith(".mela/"))]

    mela_ok = None
    mela_strict_ok = None
    mela_out = ""
    if mela_bin:
        cp = subprocess.run([mela_bin, "check"], cwd=ws, capture_output=True, text=True)
        mela_ok = cp.returncode == 0
        mela_out = (cp.stdout + cp.stderr).strip()
        cp_s = subprocess.run([mela_bin, "check", "--strict"], cwd=ws, capture_output=True, text=True)
        mela_strict_ok = cp_s.returncode == 0

    if work_dir.exists():
        shutil.rmtree(work_dir)
    subprocess.run(["git", "clone", "-q", "--shared", str(upstream_repo), str(work_dir)], check=True)
    shutil.rmtree(work_dir / "httpx")
    shutil.copytree(ws / "httpx", work_dir / "httpx")

    rel_heldout = f"tests/test_heldout_{tid}.py"
    heldout_file = work_dir / rel_heldout
    if tid == "h2":
        heldout_file.write_text(H2_TESTS)
        suite = [rel_heldout, "tests/client/test_redirects.py", "tests/test_api.py"]
    elif tid == "h3":
        heldout_file.write_text(H3_TESTS)
        suite = [rel_heldout, "tests/client/test_redirects.py"]
    elif tid == "h4":
        heldout_file.write_text(H4_TESTS)
        suite = [rel_heldout, "tests/client/test_redirects.py", "tests/client/test_client.py", "tests/client/test_async_client.py"]
    else:
        raise ValueError(f"Unknown task id: {tid}")

    env = {**os.environ, "PYTHONPATH": str(work_dir)}
    res = subprocess.run([python_bin, "-m", "pytest", "-q", *suite], cwd=work_dir, env=env, capture_output=True, text=True)
    pytest_ok = res.returncode == 0
    extra_ok = True
    if tid == "h4":
        low = response_text.lower()
        extra_ok = any(k in low for k in ("_send_handling_auth", "_send_single_request", "_transport_for_url", "stream", "send"))

    return {
        "passed": pytest_ok and len(forbidden) == 0 and extra_ok and (mela_ok is not False),
        "pytest_ok": pytest_ok,
        "pytest_summary": (res.stdout.strip().splitlines()[-1] if res.stdout.strip() else res.stderr[-300:]),
        "forbidden_modified": forbidden,
        "extra_ok": extra_ok,
        "mela_check_ok": mela_ok,
        "mela_strict_ok": mela_strict_ok,
        "mela_check_out": mela_out,
    }


def main() -> None:
    parser = argparse.ArgumentParser(description="Verify an encode/httpx benchmark workspace or print prompts.")
    parser.add_argument("--print-prompt", choices=["h1", "h2", "h3", "h4"], help="Print task prompt and exit")
    parser.add_argument("--mela", action="store_true", help="Include mela workflow guidance (mela check also runs automatically when the workspace contains .mela/)")
    parser.add_argument("--task", choices=["h1", "h2", "h3", "h4"], help="Task ID to grade")
    parser.add_argument("--workspace", type=Path, help="Agent workspace directory")
    parser.add_argument("--upstream", type=Path, help="Clean encode/httpx checkout at PINNED_COMMIT")
    parser.add_argument("--response-json", type=Path, help="Path to agy --output-format json output")
    parser.add_argument("--response-text", type=Path, help="Path to plain-text final message file (e.g. codex exec -o)")
    parser.add_argument("--python", default=sys.executable, help="Python interpreter with pytest + httpx deps")
    parser.add_argument("--mela-bin", default="mela", help="Path to mela binary")
    args = parser.parse_args()

    if args.print_prompt:
        base = PROMPTS[args.print_prompt]
        if args.mela:
            base += MELA_GUIDANCE_READONLY if args.print_prompt == "h1" else MELA_GUIDANCE_EDIT
        print(base)
        return

    if not args.task or not args.workspace or (not args.response_json and not args.response_text):
        parser.error("--task, --workspace, and (--response-json or --response-text) are required for grading")

    if args.response_text:
        resp = args.response_text.read_text(errors="replace")
    else:
        raw_lines = [l for l in args.response_json.read_text().splitlines() if l.strip().startswith("{")]
        payload = json.loads(raw_lines[-1])
        resp = payload.get("response", "")

    if args.task == "h1":
        result = grade_h1(args.workspace, resp)
    else:
        if not args.upstream:
            parser.error("--upstream is required for code tasks h2..h4")
        work_dir = Path("/tmp/mela-verify-httpx") / args.workspace.name
        result = grade_code_task(
            args.task,
            args.workspace,
            args.upstream,
            args.python,
            args.mela_bin if (args.mela or (args.workspace / ".mela" / "config.toml").exists()) else None,
            resp,
            work_dir,
        )
    print(json.dumps(result, indent=2))


if __name__ == "__main__":
    main()
