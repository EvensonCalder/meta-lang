# Meta-lang Benchmark Suite — `go-chi/chi` (Go)

Reproducible A/B evaluation and held-out verification harness for **Meta-lang (`mela`)** on [`go-chi/chi`](https://github.com/go-chi/chi).

- **Upstream Repository**: `https://github.com/go-chi/chi.git`
- **Pinned Commit**: `c64ed7d6635f33a8b2feaff7dcfa55677023ac7d`
- **Scope Configuration**: Core Go router & middleware (`*.go`, `middleware/*.go`; `**/*_test.go` ignored via `.melaignore`)
- **Verifier**: [`verify_chi.py`](verify_chi.py)
- **Reference Solutions**: [`solutions/c1.patch`](solutions/c1.patch), [`solutions/c2.patch`](solutions/c2.patch)

---

## Tasks & Governed `@scope` Coverage

| Task | Category | Summary | Exercised `@scope` Units |
| :--- | :--- | :--- | :--- |
| **`c1`** | Internal Contract Propagation | Refactor `patNextSegment` in `tree.go` from returning 6 positional primitives `(nodeTyp, string, string, byte, int, int)` to returning `patSegment`, panic on empty `{}` parameter placeholders (`"chi: route pattern contains empty param key"`) while keeping anonymous regexps (`{:[0-9]+}`) valid, propagate across all callers, and fix `(*node).findPattern` to advance past nested `{m,n}` regex brace quantifiers via `patNextSegment(pattern).endIdx`. | `tree`, `tree.pat_next_segment`, `tree.insert_route`, `tree.add_child`, `tree.find_pattern`, `mux.mount` |
| **`c2`** | Cross-Cutting Feature Threading | Thread Named Routes across 4 files (`chi.go`, `mux.go`, `tree.go`, `context.go`): `Router.Named(name string) Router`, `Routes.RoutePatternByName(name string) (string, bool)`, `Context.RouteName` + `chi.RouteName(r *http.Request) string`, `endpoint.name` & `Route.Names`, inline `Mux.Named` composing cleanly with `Mux.With` in both orders without leaking onto sibling routes, and recursive sub-router pattern lookup via `replaceWildcards`. | `chi.router`, `mux`, `mux.with`, `mux.handle`, `tree`, `tree.insert_route`, `tree.find_route`, `context`, `context.reset`, `context.clone`, `context.route_pattern` |

---

## Layout

- [`verify_chi.py`](verify_chi.py) — Prompt generator (`--print-prompt <c1|c2> [--mela]`) and isolated verifier (`--task <c1|c2> --workspace <ws> --upstream <clean>`).
- [`solutions/c1.patch`](solutions/c1.patch) — Clean reference diff for `c1` (`tree.go`).
- [`solutions/c2.patch`](solutions/c2.patch) — Clean reference diff for `c2` (`chi.go`, `context.go`, `mux.go`, `tree.go`).

---

## How Grading Works

1. **Test Tampering Guard**: Inspects `git diff --name-only` and untracked files in `--workspace`. Any modification outside non-test `*.go` files (or `DESIGN.md` / `.melaignore` / `.mela/**`)—specifically any `*_test.go` edit—populates `forbidden_modified` and forces `"passed": false`.
2. **Clean Overlay & Held-Out Go Suite**: Copies `--upstream` into an isolated scratch workdir, replaces non-test `*.go` files with those from `--workspace` (so pristine upstream `*_test.go` files are always used), writes `heldout_<task>_test.go`, and runs:
   ```bash
   go test -count=1 -skip TestThrottle ./...
   ```
   *(Skipping `TestThrottle` avoids literal multi-second `time.Sleep` calls in `middleware/throttle_test.go`, keeping full `chi` + `chi/middleware` verification at ~4–6s per run.)*
3. **Automatic `mela` Verification**: Whenever `<workspace>/.mela/config.toml` exists (or `--mela` is passed), `verify_chi.py` automatically runs `mela --root <workspace> check` and `mela --root <workspace> check --strict` and requires `mela check` to pass (`mela_check_ok: true`).

---

## Quick Reproduction

```bash
# 1. Clone go-chi/chi at the pinned commit
git clone https://github.com/go-chi/chi.git /tmp/mela-bench2/chi-upstream
git -C /tmp/mela-bench2/chi-upstream checkout c64ed7d6635f33a8b2feaff7dcfa55677023ac7d

# 2. Print task prompts (baseline vs mela-governed)
python3 benchmarks/chi/verify_chi.py --print-prompt c1
python3 benchmarks/chi/verify_chi.py --print-prompt c1 --mela

# 3. Confirm pristine upstream FAILS the held-out suite
python3 benchmarks/chi/verify_chi.py \
  --task c1 \
  --workspace /tmp/mela-bench2/chi-upstream \
  --upstream /tmp/mela-bench2/chi-upstream

# 4. Apply reference patch on a scratch clone and confirm PASS
git clone /tmp/mela-bench2/chi-upstream /tmp/mela-bench2/chi-c1-check
git -C /tmp/mela-bench2/chi-c1-check apply benchmarks/chi/solutions/c1.patch
python3 benchmarks/chi/verify_chi.py \
  --task c1 \
  --workspace /tmp/mela-bench2/chi-c1-check \
  --upstream /tmp/mela-bench2/chi-upstream
```
