# Meta-lang Benchmark Suite — `sindresorhus/ky` (TypeScript)

Reproducible A/B evaluation and held-out verification harness for **Meta-lang (`mela`)** on [`sindresorhus/ky`](https://github.com/sindresorhus/ky).

- **Upstream Repository**: `https://github.com/sindresorhus/ky.git`
- **Pinned Commit**: `3541888878c4d303a8bc2ad61815f4e048f55a5d`
- **Scope Configuration**: Core TypeScript source `source/**/*.ts` (`test/`, `test-d/`, `media/` ignored via `.melaignore`)
- **Verifier**: [`verify_ky.py`](verify_ky.py)
- **Reference Solutions**: [`solutions/k1.patch`](solutions/k1.patch), [`solutions/k2.patch`](solutions/k2.patch)

---

## Tasks & Governed `@scope` Coverage

| Task | Category | Summary | Exercised `@scope` Units |
| :--- | :--- | :--- | :--- |
| **`k1`** | Internal Contract Propagation | Evolve `TimeoutError` (`phase: 'fetch' \| 'body' \| 'hook' \| 'delay'`, `source: 'timeout' \| 'totalTimeout'`), refactor `Ky#getEffectiveTimeout` to return `{milliseconds: number; source: TimeoutSource} \| undefined` and `timeout()` to accept `source?: TimeoutSource`, and propagate accurate `{phase, source}` metadata across all 15 `TimeoutError` construction sites in `source/core/Ky.ts` (fetch, body/json read, hooks, and retry backoff delay). | `errors.TimeoutError`, `utils.timeout`, `core.Ky.getEffectiveTimeout`, `core.Ky.fetch`, `core.Ky.raceBodyRead`, `core.Ky.create`, `core.Ky.calculateRetryDelay`, `core.Ky.runBeforeRequestHooks`, `core.Ky.runAfterResponseHooks`, `core.Ky.retryFromError`, `index.createInstance` |
| **`k2`** | Cross-Cutting Feature Threading | Thread `retry.attemptHeader?: boolean \| string` (normalizing `true -> 'x-retry-count'`, trimmed non-empty header names, `false/undefined -> undefined`, and throwing `TypeError` on invalid inputs) and top-level `onRetry?: (state: OnRetryState) => void \| Promise<void>` across `types/retry.ts`, `types/options.ts`, `core/constants.ts` (`kyOptionKeys` & `beforeRetryOptionKeys`), `utils/normalize.ts`, `core/Ky.ts` (`validateCallbackOptions`, `#retryFromError`, `#fetch`), and `index.ts`. | `utils.normalize.normalizeRetryOptions`, `utils.merge.validateAndMerge`, `core.Ky.create`, `core.Ky.retryFromError`, `core.Ky.fetch`, `index.createInstance` |

---

## Layout

- [`verify_ky.py`](verify_ky.py) — Prompt generator (`--print-prompt <k1|k2> [--mela]`) and isolated verifier (`--task <k1|k2> --workspace <ws> --upstream <clean>`).
- [`solutions/k1.patch`](solutions/k1.patch) — Clean reference diff for `k1` (`source/errors/TimeoutError.ts`, `source/utils/timeout.ts`, `source/core/Ky.ts`, `source/index.ts`).
- [`solutions/k2.patch`](solutions/k2.patch) — Clean reference diff for `k2` (`source/types/retry.ts`, `source/types/options.ts`, `source/core/constants.ts`, `source/utils/normalize.ts`, `source/core/Ky.ts`, `source/index.ts`).

---

## How Grading Works

1. **Test Tampering Guard**: Inspects `git diff --name-only` and untracked files in `--workspace`. Any modification outside `source/**/*.ts` (or `DESIGN.md` / `.melaignore` / `.mela/**`)—specifically any `test/*.ts` or `test-d/*.ts` edit—populates `forbidden_modified` and forces `"passed": false`.
2. **Zero-Copy `node_modules` Reuse + Typecheck + Held-Out AVA Suite**: Copies `--upstream` (excluding `node_modules`) into an isolated scratch workdir, symlinks `<upstream>/node_modules` into `<workdir>/node_modules`, replaces `source/` with `<workspace>/source/`, writes `test/heldout_<task>.ts`, and runs both TypeScript compilation and fast deterministic AVA suites (~4–5s total):
   ```bash
   ./node_modules/.bin/tsc --project tsconfig.dist.json --noEmit
   # k1:
   ./node_modules/.bin/ava test/heldout_k1.ts test/errors.ts test/type-guards.ts test/retry-decisions.ts
   # k2:
   ./node_modules/.bin/ava test/heldout_k2.ts test/normalize.ts test/retry-options.ts test/retry-decisions.ts test/validation.ts
   ```
3. **Automatic `mela` Verification**: Whenever `<workspace>/.mela/config.toml` exists (or `--mela` is passed), `verify_ky.py` automatically runs `mela --root <workspace> check` and `mela --root <workspace> check --strict` and requires `mela check` to pass (`mela_check_ok: true`).

---

## Quick Reproduction

```bash
# 1. Clone sindresorhus/ky at the pinned commit and install dependencies once
git clone https://github.com/sindresorhus/ky.git /tmp/mela-bench2/ky-upstream
git -C /tmp/mela-bench2/ky-upstream checkout 3541888878c4d303a8bc2ad61815f4e048f55a5d
npm --prefix /tmp/mela-bench2/ky-upstream install

# 2. Print task prompts (baseline vs mela-governed)
python3 benchmarks/ky/verify_ky.py --print-prompt k1
python3 benchmarks/ky/verify_ky.py --print-prompt k1 --mela

# 3. Confirm pristine upstream FAILS the held-out suite
python3 benchmarks/ky/verify_ky.py \
  --task k1 \
  --workspace /tmp/mela-bench2/ky-upstream \
  --upstream /tmp/mela-bench2/ky-upstream

# 4. Apply reference patch on a scratch clone (symlinking node_modules) and confirm PASS
git clone /tmp/mela-bench2/ky-upstream /tmp/mela-bench2/ky-k1-check
ln -s /tmp/mela-bench2/ky-upstream/node_modules /tmp/mela-bench2/ky-k1-check/node_modules
git -C /tmp/mela-bench2/ky-k1-check apply benchmarks/ky/solutions/k1.patch
python3 benchmarks/ky/verify_ky.py \
  --task k1 \
  --workspace /tmp/mela-bench2/ky-k1-check \
  --upstream /tmp/mela-bench2/ky-upstream
```
