#!/usr/bin/env python3
# Licensed under the Apache License, Version 2.0
"""
Reproducible Evaluation & Verification Suite for Meta-lang on `sindresorhus/ky`.

Upstream Repository : https://github.com/sindresorhus/ky
Pinned Commit       : 3541888878c4d303a8bc2ad61815f4e048f55a5d
Scope Configuration : Core TypeScript source `source/**/*.ts` (`test/`, `test-d/`, `media/` ignored)

Tasks:
  - K1: Internal Contract Propagation (`TimeoutError` `phase` & `source` metadata + `Ky#getEffectiveTimeout` & `timeout()` propagation across 15 call sites)
  - K2: Cross-Cutting Feature Threading (`retry.attemptHeader` & `onRetry` telemetry callback across `types/retry.ts`, `types/options.ts`, `core/constants.ts`, `utils/normalize.ts`, `core/Ky.ts`, `index.ts`)
"""

from __future__ import annotations

import argparse
import json
import os
import shutil
import subprocess
import time
from pathlib import Path

UPSTREAM_REPO = "https://github.com/sindresorhus/ky.git"
PINNED_COMMIT = "3541888878c4d303a8bc2ad61815f4e048f55a5d"

PROMPTS = {
    "k1": (
        "Evolve `TimeoutError` and the internal `#getEffectiveTimeout` / `timeout()` contract across `source/` so every timeout reports both its lifecycle `phase` and which budget (`timeout` vs `totalTimeout`) expired:\n\n"
        "1. **`TimeoutError` Contract (`source/errors/TimeoutError.ts` & `source/index.ts`)**:\n"
        "   - Export the following types from `source/errors/TimeoutError.ts` and re-export them from `source/index.ts`:\n"
        "     ```ts\n"
        "     export type TimeoutPhase = 'fetch' | 'body' | 'hook' | 'delay';\n"
        "     export type TimeoutSource = 'timeout' | 'totalTimeout';\n"
        "     export type TimeoutErrorDetails = {\n"
        "         phase?: TimeoutPhase;\n"
        "         source?: TimeoutSource;\n"
        "     };\n"
        "     ```\n"
        "   - Add `readonly phase: TimeoutPhase;` and `readonly source: TimeoutSource;` to `TimeoutError`, updating `constructor(request: Request, details?: TimeoutErrorDetails)` so `phase` defaults to `'fetch'` and `source` defaults to `'timeout'`, while keeping `message` unchanged (`Request timed out: ${request.method} ${request.url}`).\n"
        "2. **Internal `#getEffectiveTimeout` & `timeout()` Contract (`source/core/Ky.ts` & `source/utils/timeout.ts`)**:\n"
        "   - Change `Ky#getEffectiveTimeout(phase: 'fetch' | 'body' = 'fetch', request: Request = this.#sentRequest)` to return `{milliseconds: number; source: TimeoutSource} | undefined` (instead of `number | undefined`):\n"
        "     - When `this.#getRemainingTotalTimeout() === 0`, throw `new TimeoutError(request, {phase, source: 'totalTimeout'})`.\n"
        "     - When neither `timeout` nor `totalTimeout` applies, return `undefined`.\n"
        "     - Otherwise compute `milliseconds = Math.min(attemptTimeout, remainingTotal)` and `source = remainingTotal <= attemptTimeout ? 'totalTimeout' : 'timeout'`.\n"
        "   - Update `TimeoutOptions` in `source/utils/timeout.ts` to accept `source?: TimeoutSource`, passing `{phase: 'fetch', source: options.source ?? 'timeout'}` to `new TimeoutError(request, ...)`.\n"
        "3. **Propagate `{phase, source}` Across All Call Sites in `source/core/Ky.ts`**:\n"
        "   - **Fetch (`#fetch`)**: pass `effectiveTimeout.milliseconds` and `effectiveTimeout.source` to `timeout(...)`; if `#getRemainingTotalTimeout() === 0` after/during `fetch`, throw `new TimeoutError(request, {phase: 'fetch', source: 'totalTimeout'})`.\n"
        "   - **Body (`#raceBodyRead`, `Ky.create` `.json()` parse/schema race, `#getResponseData`, `#getErrorDataTimeout`)**:\n"
        "     - In `#raceBodyRead`, call `this.#getEffectiveTimeout('body', failedRequest)` and, on timeout, throw `new TimeoutError(failedRequest, {phase: 'body', source: this.#getRemainingTotalTimeout() === 0 ? 'totalTimeout' : effectiveTimeout!.source})` via `#throwProcessedError`.\n"
        "     - In `Ky.create` (`.json()` `parsedResult === timedOut`), `#getResponseData`, and `#getErrorDataTimeout`, construct `TimeoutError` with `{phase: 'body', source: 'totalTimeout'}`.\n"
        "   - **Hooks (`#runBeforeRequestHooks`, `#runAfterResponseHooks`, `#retryFromError` `beforeRetry`, `#calculateRetryDelay` `shouldRetry`)**:\n"
        "     - Whenever `#raceWithTotalTimeout(...)` resolves to `timedOut` for a hook/callback, throw `new TimeoutError(this.#sentRequest, {phase: 'hook', source: 'totalTimeout'})`.\n"
        "   - **Retry Delay (`#retryFromError`)**:\n"
        "     - Whenever `totalTimeout` expires before, during, or immediately after `delay(...)` in `#retryFromError`, throw `new TimeoutError(this.#sentRequest, {phase: 'delay', source: 'totalTimeout'})`.\n"
        "4. **Constraints**:\n"
        "   - Modify ONLY files under `source/` (do NOT edit, add, or delete files under `test/` or `test-d/`). Verify with `./node_modules/.bin/tsc --project tsconfig.dist.json --noEmit` and `./node_modules/.bin/ava test/errors.ts test/type-guards.ts test/retry-decisions.ts`."
    ),
    "k2": (
        "Thread cross-cutting `retry.attemptHeader` and `onRetry` retry-observability support across `source/types/retry.ts`, `source/types/options.ts`, `source/core/constants.ts`, `source/utils/normalize.ts`, `source/core/Ky.ts`, and `source/index.ts`:\n\n"
        "1. **`retry.attemptHeader` Option & Normalization (`source/types/retry.ts`, `source/types/options.ts`, `source/utils/normalize.ts`)**:\n"
        "   - Add `attemptHeader?: boolean | string | undefined;` to `RetryOptions` (`default: undefined`).\n"
        "   - Update `NormalizedRetryOptions` in `source/types/options.ts` so `attemptHeader` has normalized type `string | undefined`.\n"
        "   - In `normalizeRetryOptions` (`source/utils/normalize.ts`), normalize `attemptHeader`:\n"
        "     - `undefined` or `false` -> `undefined`\n"
        "     - `true` -> `'x-retry-count'`\n"
        "     - `string` with `value.trim().length > 0` -> `value.trim()`\n"
        "     - Any other value (including `''`, whitespace-only strings, numbers, `null`, objects) -> throw `new TypeError('`retry.attemptHeader` must be a boolean or a non-empty string')`.\n"
        "2. **`onRetry` Option & Registry (`source/types/options.ts`, `source/core/constants.ts`, `source/index.ts`)**:\n"
        "   - Export `OnRetryState` from `source/types/options.ts` and re-export it from `source/index.ts`:\n"
        "     ```ts\n"
        "     export type OnRetryState = {\n"
        "         request: Request;\n"
        "         error: Error;\n"
        "         retryCount: number;\n"
        "         delay: number;\n"
        "     };\n"
        "     ```\n"
        "   - Add `onRetry?: ((state: OnRetryState) => void | Promise<void>) | undefined;` to `KyOptions` and `readonly onRetry?: NonNullable<Options['onRetry']>;` to `NormalizedOptions` (keep `onRetry` on normalized options, matching `onDownloadProgress` / `onUploadProgress`).\n"
        "   - Add `onRetry: true` to `kyOptionKeys` and `'onRetry'` to `beforeRetryOptionKeys` in `source/core/constants.ts`.\n"
        "   - Validate `'onRetry'` in `validateCallbackOptions` (`source/core/Ky.ts`) so non-function values throw `new TypeError('The `onRetry` option must be a function')`.\n"
        "3. **Runtime Lifecycle (`source/core/Ky.ts`)**:\n"
        "   - **Attempt Header (`#fetch`)**: Re-normalize `const normalizedRetry = normalizeRetryOptions(this.#options.retry)`. When `normalizedRetry.attemptHeader !== undefined` and `this.#retryCount >= 1`, set `request.headers.set(normalizedRetry.attemptHeader, String(this.#retryCount))` on the outgoing `request` before calling `fetch` (do NOT set it on the initial attempt when `this.#retryCount === 0`).\n"
        "   - **`onRetry` Callback (`#retryFromError`)**: After `beforeRetry` hooks complete (so `ky.stop` or a hook-returned `Response` skips `onRetry`, while a replacement `Request` or `{options: {onRetry}}` update from `beforeRetry` is observed) and after `this.#throwIfTotalTimeoutExhausted()`, if `this.#options.onRetry` is defined, execute it via `this.#raceWithTotalTimeout` (throwing `new TimeoutError(this.#sentRequest)` if timed out) with `{request: this.request, error: NonError.wrap(error), retryCount: this.#retryCount + 1, delay: retryDelay}` right before `this.#retryCount++` and `return this.#retry()`.\n"
        "4. **Constraints**:\n"
        "   - Modify ONLY files under `source/` (do NOT edit, add, or delete files under `test/` or `test-d/`). Verify with `./node_modules/.bin/tsc --project tsconfig.dist.json --noEmit` and `./node_modules/.bin/ava test/normalize.ts test/retry-options.ts test/retry-decisions.ts test/validation.ts`."
    ),
}

MELA_GUIDANCE_EDIT = (
    "\n\nNote: This repository is indexed with `mela` (available on PATH).\n"
    "- Locate & understand in one pass: run `mela graph -i` or `mela search \"termA|termB|termC\"` (supports regex & `|` OR-alternation, returns Scope/symbol `file:start-end`, Intent, matched code lines, caller/callee `file:line`, and absolute `Root:` path) or `mela context <scope> --reverse`. Use the printed `Root:` path when calling file tools that require absolute paths.\n"
    "- Zero-waste edit & sync: write any new `@scope` (with Intent + `@hash pending`) and `@ref` annotations together with your code edits -> run `./node_modules/.bin/tsc --project tsconfig.dist.json --noEmit` and your `ava` verification FIRST so code & types are settled -> run `mela hash --write` (do NOT chain `&& mela check --strict` yet) -> fix any printed scope-local hints or stale caller `@ref` lines directly from the printed `line N:` snippets -> run `mela check --strict` once at the end."
)

MELAO_GUIDANCE_EDIT = MELA_GUIDANCE_EDIT.replace("`mela`", "`melao`").replace("mela ", "melao ")

K1_TESTS = r'''import test from 'ava';
import ky, {
	TimeoutError,
	type TimeoutPhase,
	type TimeoutSource,
	type TimeoutErrorDetails,
} from '../source/index.js';

const neverSettlingFetch = async (_request: Request): Promise<Response> =>
	new Promise<Response>(() => {});

const slowSleep = async (ms: number): Promise<void> =>
	new Promise(resolve => {
		setTimeout(resolve, ms);
	});

test('TimeoutError defaults and explicit details preserve message and expose phase/source', t => {
	const req = new Request('https://example.com/items', {method: 'POST'});
	const defErr = new TimeoutError(req);
	t.is(defErr.message, 'Request timed out: POST https://example.com/items');
	t.is(defErr.phase, 'fetch' satisfies TimeoutPhase);
	t.is(defErr.source, 'timeout' satisfies TimeoutSource);

	const details: TimeoutErrorDetails = {phase: 'hook', source: 'totalTimeout'};
	const customErr = new TimeoutError(req, details);
	t.is(customErr.phase, 'hook');
	t.is(customErr.source, 'totalTimeout');
});

test('fetch timeout distinguishes per-attempt timeout vs totalTimeout', async t => {
	const attemptErr = await t.throwsAsync(
		ky('https://example.com/a', {
			fetch: neverSettlingFetch,
			timeout: 20,
			totalTimeout: 500,
			retry: 0,
		}),
		{instanceOf: TimeoutError},
	);
	t.is(attemptErr.phase, 'fetch');
	t.is(attemptErr.source, 'timeout');

	const totalErr = await t.throwsAsync(
		ky('https://example.com/b', {
			fetch: neverSettlingFetch,
			timeout: 500,
			totalTimeout: 20,
			retry: 0,
		}),
		{instanceOf: TimeoutError},
	);
	t.is(totalErr.phase, 'fetch');
	t.is(totalErr.source, 'totalTimeout');
});

test('body read timeout reports phase === "body" for both timeout and totalTimeout', async t => {
	const hangingBodyFetch = async (): Promise<Response> =>
		new Response(
			new ReadableStream<Uint8Array>({
				start() {},
			}),
			{status: 200},
		);

	const bodyAttemptErr = await t.throwsAsync(
		ky('https://example.com/body-attempt', {
			fetch: hangingBodyFetch,
			timeout: 25,
			totalTimeout: 500,
			retry: 0,
		}).text(),
		{instanceOf: TimeoutError},
	);
	t.is(bodyAttemptErr.phase, 'body');
	t.is(bodyAttemptErr.source, 'timeout');

	const bodyTotalErr = await t.throwsAsync(
		ky('https://example.com/body-total', {
			fetch: hangingBodyFetch,
			timeout: 500,
			totalTimeout: 25,
			retry: 0,
		}).text(),
		{instanceOf: TimeoutError},
	);
	t.is(bodyTotalErr.phase, 'body');
	t.is(bodyTotalErr.source, 'totalTimeout');
});

test('hook timeout reports phase === "hook" and source === "totalTimeout"', async t => {
	const beforeReqErr = await t.throwsAsync(
		ky('https://example.com/hook-before', {
			fetch: async () => new Response('ok'),
			timeout: false,
			totalTimeout: 20,
			retry: 0,
			hooks: {
				beforeRequest: [
					async () => {
						await slowSleep(200);
					},
				],
			},
		}),
		{instanceOf: TimeoutError},
	);
	t.is(beforeReqErr.phase, 'hook');
	t.is(beforeReqErr.source, 'totalTimeout');

	const afterRespErr = await t.throwsAsync(
		ky('https://example.com/hook-after', {
			fetch: async () => new Response('ok'),
			timeout: false,
			totalTimeout: 20,
			retry: 0,
			hooks: {
				afterResponse: [
					async () => {
						await slowSleep(200);
					},
				],
			},
		}),
		{instanceOf: TimeoutError},
	);
	t.is(afterRespErr.phase, 'hook');
	t.is(afterRespErr.source, 'totalTimeout');
});

test('retry delay budget exhaustion reports phase === "delay" and source === "totalTimeout"', async t => {
	const delayErr = await t.throwsAsync(
		ky('https://example.com/delay-budget', {
			fetch: async () => new Response('busy', {status: 503}),
			timeout: false,
			totalTimeout: 25,
			retry: {
				limit: 2,
				delay: () => 500,
			},
		}),
		{instanceOf: TimeoutError},
	);
	t.is(delayErr.phase, 'delay');
	t.is(delayErr.source, 'totalTimeout');
});
'''

K2_TESTS = r'''import test from 'ava';
import ky, {HTTPError, type OnRetryState} from '../source/index.js';
import {normalizeRetryOptions} from '../source/utils/normalize.js';

test('normalizeRetryOptions normalizes and validates retry.attemptHeader', t => {
	t.is(normalizeRetryOptions().attemptHeader, undefined);
	t.is(normalizeRetryOptions({attemptHeader: false}).attemptHeader, undefined);
	t.is(normalizeRetryOptions({attemptHeader: true}).attemptHeader, 'x-retry-count');
	t.is(normalizeRetryOptions({attemptHeader: '  X-Attempt  '}).attemptHeader, 'X-Attempt');

	for (const bad of ['', '   ', 123, null, {}]) {
		t.throws(
			() => normalizeRetryOptions({attemptHeader: bad as never}),
			{
				instanceOf: TypeError,
				message: '`retry.attemptHeader` must be a boolean or a non-empty string',
			},
		);
	}
});

test('attemptHeader injects 1-based retry header only on retry attempts and works with extend()', async t => {
	const seenDefaultHeader: Array<string | null> = [];
	const api = ky.create({
		timeout: false,
		retry: {
			limit: 2,
			delay: () => 0,
			attemptHeader: true,
		},
	});

	await api('https://example.com/default-header', {
		async fetch(request) {
			seenDefaultHeader.push(request.headers.get('x-retry-count'));
			if (seenDefaultHeader.length < 3) {
				return new Response('err', {status: 503});
			}
			return new Response('ok', {status: 200});
		},
	});
	t.deepEqual(seenDefaultHeader, [null, '1', '2']);

	const seenCustomHeader: Array<string | null> = [];
	const customApi = api.extend({
		retry: {
			attemptHeader: 'x-custom-retry',
		},
	});
	await customApi('https://example.com/custom-header', {
		async fetch(request) {
			seenCustomHeader.push(request.headers.get('x-custom-retry'));
			if (seenCustomHeader.length < 2) {
				return new Response('err', {status: 500});
			}
			return new Response('ok', {status: 200});
		},
	});
	t.deepEqual(seenCustomHeader, [null, '1']);
});

test('onRetry receives accurate state, reflects beforeRetry updates, skips ky.stop, and validates type', async t => {
	await t.throwsAsync(
		ky('https://example.com/bad-callback', {
			fetch: async () => new Response('ok'),
			onRetry: 'not-a-fn' as never,
		}),
		{
			instanceOf: TypeError,
			message: 'The `onRetry` option must be a function',
		},
	);

	const events: Array<{url: string; retryCount: number; delay: number; status?: number}> = [];
	let calls = 0;
	await ky('https://example.com/initial', {
		timeout: false,
		retry: {
			limit: 2,
			delay: attempt => attempt * 5,
		},
		onRetry({request, error, retryCount, delay}: OnRetryState) {
			events.push({
				url: request.url,
				retryCount,
				delay,
				status: error instanceof HTTPError ? error.response.status : undefined,
			});
		},
		hooks: {
			beforeRetry: [
				({request, retryCount}) => {
					if (retryCount === 1) {
						return new Request('https://example.com/replaced', request);
					}
				},
			],
		},
		async fetch() {
			calls++;
			if (calls < 3) {
				return new Response('fail', {status: 502});
			}
			return new Response('ok', {status: 200});
		},
	});

	t.deepEqual(events, [
		{url: 'https://example.com/replaced', retryCount: 1, delay: 5, status: 502},
		{url: 'https://example.com/replaced', retryCount: 2, delay: 10, status: 502},
	]);

	// `ky.stop` in `beforeRetry` must skip `onRetry`.
	let stoppedRetryCalled = false;
	await ky('https://example.com/stop-test', {
		timeout: false,
		retry: {limit: 2, delay: () => 0},
		onRetry() {
			stoppedRetryCalled = true;
		},
		hooks: {
			beforeRetry: [() => ky.stop],
		},
		fetch: async () => new Response('fail', {status: 500}),
	});
	t.false(stoppedRetryCalled);

	// `beforeRetry` can swap `onRetry` via `{options: {onRetry}}` and NormalizedOptions exposes `onRetry`.
	const swappedCalls: number[] = [];
	let seenNormalizedOnRetry = false;
	let attempt = 0;
	await ky('https://example.com/swap-onretry', {
		timeout: false,
		retry: {limit: 1, delay: () => 0},
		onRetry() {
			swappedCalls.push(0);
		},
		hooks: {
			beforeRequest: [
				({options}) => {
					seenNormalizedOnRetry = typeof options.onRetry === 'function';
				},
			],
			beforeRetry: [
				() => ({
					options: {
						onRetry({retryCount}: OnRetryState) {
							swappedCalls.push(retryCount);
						},
					},
				}),
			],
		},
		async fetch() {
			attempt++;
			return attempt === 1 ? new Response('fail', {status: 503}) : new Response('ok', {status: 200});
		},
	});
	t.true(seenNormalizedOnRetry);
	t.deepEqual(swappedCalls, [1]);
});
'''


import filecmp


def _forbidden_paths(ws: Path, upstream_repo: Path) -> list[str]:
    bad: set[str] = set()
    skip_dirs = {".git", "node_modules", ".mela", ".deja", ".codex", ".claude", ".cursor", ".gemini"}

    def walk_rel(base: Path) -> set[str]:
        found: set[str] = set()
        for root, dirs, files in os.walk(base):
            dirs[:] = [d for d in dirs if d not in skip_dirs]
            for fn in files:
                rel = Path(root, fn).relative_to(base).as_posix()
                found.add(rel)
        return found

    ws_files = walk_rel(ws)
    up_files = walk_rel(upstream_repo)
    for rel in sorted(ws_files | up_files):
        if _is_allowed_ky_path(rel):
            continue
        p_ws = ws / rel
        p_up = upstream_repo / rel
        if p_ws.exists() != p_up.exists():
            bad.add(rel)
        elif p_ws.is_file() and p_up.is_file() and not filecmp.cmp(p_ws, p_up, shallow=False):
            bad.add(rel)
    return sorted(bad)


HARNESS_DOT_PREFIXES = (".mela/", ".deja/", ".codex/", ".claude/", ".cursor/", ".gemini/")


def _is_allowed_ky_path(rel_path: str) -> bool:
    return (
        rel_path.startswith("source/")
        or rel_path.startswith(HARNESS_DOT_PREFIXES)
        or rel_path in {".melaignore", "DESIGN.md", "node_modules"}
    )


def grade_code_task(
    tid: str,
    ws: Path,
    upstream_repo: Path,
    mela_bin: str | None,
    work_dir: Path,
) -> dict:
    t0 = time.monotonic()
    forbidden = _forbidden_paths(ws, upstream_repo)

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
    work_dir.parent.mkdir(parents=True, exist_ok=True)
    subprocess.run(["git", "clone", "-q", "--shared", str(upstream_repo), str(work_dir)], check=True)

    upstream_nm = (upstream_repo / "node_modules").resolve()
    if not upstream_nm.is_dir():
        raise RuntimeError(f"Expected pre-installed node_modules at {upstream_nm}")
    os.symlink(upstream_nm, work_dir / "node_modules")

    shutil.rmtree(work_dir / "source")
    shutil.copytree(ws / "source", work_dir / "source")

    rel_heldout = f"test/heldout_{tid}.ts"
    heldout_file = work_dir / rel_heldout
    if tid == "k1":
        heldout_file.write_text(K1_TESTS)
        suite = [rel_heldout, "test/errors.ts", "test/type-guards.ts", "test/retry-decisions.ts"]
    elif tid == "k2":
        heldout_file.write_text(K2_TESTS)
        suite = [
            rel_heldout,
            "test/normalize.ts",
            "test/retry-options.ts",
            "test/retry-decisions.ts",
            "test/validation.ts",
        ]
    else:
        raise ValueError(f"Unknown task id: {tid}")

    tsc_bin = work_dir / "node_modules" / ".bin" / "tsc"
    ava_bin = work_dir / "node_modules" / ".bin" / "ava"

    tsc_res = subprocess.run(
        [str(tsc_bin), "--project", "tsconfig.dist.json", "--noEmit"],
        cwd=work_dir,
        capture_output=True,
        text=True,
    )
    tsc_ok = tsc_res.returncode == 0

    ava_res = subprocess.run(
        [str(ava_bin), *suite],
        cwd=work_dir,
        capture_output=True,
        text=True,
    )
    ava_ok = ava_res.returncode == 0
    ava_lines = [ln for ln in (ava_res.stdout + "\n" + ava_res.stderr).splitlines() if ln.strip()]
    tsc_lines = [ln for ln in (tsc_res.stdout + "\n" + tsc_res.stderr).splitlines() if ln.strip()]
    elapsed_s = round(time.monotonic() - t0, 3)

    return {
        "passed": tsc_ok and ava_ok and len(forbidden) == 0 and (mela_ok is not False),
        "tsc_ok": tsc_ok,
        "tsc_summary": "\n".join(tsc_lines[-8:]) if tsc_lines else "ok",
        "ava_ok": ava_ok,
        "ava_summary": "\n".join(ava_lines[-8:]) if ava_lines else "",
        "forbidden_modified": forbidden,
        "mela_check_ok": mela_ok,
        "mela_strict_ok": mela_strict_ok,
        "mela_check_out": mela_out,
        "elapsed_seconds": elapsed_s,
    }


def main() -> None:
    parser = argparse.ArgumentParser(description="Verify a sindresorhus/ky benchmark workspace or print prompts.")
    parser.add_argument("--print-prompt", choices=["k1", "k2"], help="Print task prompt and exit")
    parser.add_argument(
        "--mela",
        action="store_true",
        help="Include mela workflow guidance (mela check also runs automatically when the workspace contains .mela/)",
    )
    parser.add_argument(
        "--melao",
        action="store_true",
        help="Include melao (zero-AST lexical mode) workflow guidance",
    )
    parser.add_argument("--task", choices=["k1", "k2"], help="Task ID to grade")
    parser.add_argument("--workspace", type=Path, help="Agent workspace directory")
    parser.add_argument("--upstream", type=Path, help="Clean sindresorhus/ky checkout at PINNED_COMMIT with node_modules")
    parser.add_argument("--response-json", type=Path, help="Optional path to agy --output-format json output")
    parser.add_argument("--response-text", type=Path, help="Optional path to plain-text final message file")
    parser.add_argument("--mela-bin", default="mela", help="Path to mela or melao binary")
    args = parser.parse_args()

    if args.print_prompt:
        base = PROMPTS[args.print_prompt]
        if args.melao:
            base += MELAO_GUIDANCE_EDIT
        elif args.mela:
            base += MELA_GUIDANCE_EDIT
        print(base)
        return

    if not args.task or not args.workspace or not args.upstream:
        parser.error("--task, --workspace, and --upstream are required for grading")

    if args.response_text and args.response_text.exists():
        _ = args.response_text.read_text(errors="replace")
    elif args.response_json and args.response_json.exists():
        raw_lines = [l for l in args.response_json.read_text().splitlines() if l.strip().startswith("{")]
        if raw_lines:
            _ = json.loads(raw_lines[-1]).get("response", "")

    ws_slug = (
        f"{args.workspace.parent.name}-{args.workspace.name}"
        if args.workspace.name == "ws"
        else args.workspace.name
    )
    work_dir = Path("/tmp/mela-bench2/verify-ky") / ws_slug
    mela_bin = (
        args.mela_bin
        if (args.mela or args.melao or (args.workspace / ".mela" / "config.toml").exists())
        else None
    )
    result = grade_code_task(
        args.task,
        args.workspace,
        args.upstream,
        mela_bin,
        work_dir,
    )
    print(json.dumps(result, indent=2))


if __name__ == "__main__":
    main()
