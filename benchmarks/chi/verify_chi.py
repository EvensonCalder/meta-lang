#!/usr/bin/env python3
# Licensed under the Apache License, Version 2.0
"""
Reproducible Evaluation & Verification Suite for Meta-lang on `go-chi/chi`.

Upstream Repository : https://github.com/go-chi/chi
Pinned Commit       : c64ed7d6635f33a8b2feaff7dcfa55677023ac7d
Scope Configuration : Core Go router & middleware (`*.go`, `middleware/*.go`; `**/*_test.go` ignored)

Tasks:
  - C1: Internal Contract Propagation (`patNextSegment` -> `patSegment` struct + empty-key guard + `findPattern` nested-brace fix across 4 callers)
  - C2: Cross-Cutting Feature Threading (Named routes `Router.Named`, `Routes.RoutePatternByName`, `Route.Names`, `Context.RouteName`, `chi.RouteName` across `chi.go`, `mux.go`, `tree.go`, `context.go`)
"""

from __future__ import annotations

import argparse
import json
import os
import shutil
import subprocess
import time
from pathlib import Path

UPSTREAM_REPO = "https://github.com/go-chi/chi.git"
PINNED_COMMIT = "c64ed7d6635f33a8b2feaff7dcfa55677023ac7d"

PROMPTS = {
    "c1": (
        "Refactor the internal segment-parsing contract `patNextSegment` in `tree.go` and propagate it across all callers:\n\n"
        "1. **Structured Return Contract (`patSegment`)**:\n"
        "   - Define an unexported struct `patSegment` in `tree.go` with exact field names and types:\n"
        "     ```go\n"
        "     type patSegment struct {\n"
        "         typ      nodeTyp\n"
        "         key      string\n"
        "         rexpat   string\n"
        "         tail     byte\n"
        "         startIdx int\n"
        "         endIdx   int\n"
        "     }\n"
        "     ```\n"
        "   - Change `patNextSegment`'s signature from `(nodeTyp, string, string, byte, int, int)` to:\n"
        "     `func patNextSegment(pattern string) patSegment`\n"
        "2. **Empty Parameter Name Validation**:\n"
        "   - In `patNextSegment`, when a `{...}` placeholder has no `:` regexp delimiter (`nt == ntParam`) and `key == \"\"` (e.g. `\"/users/{}/profile\"`), `panic(\"chi: route pattern contains empty param key\")`.\n"
        "   - Anonymous regexp placeholders such as `\"/{:[0-9]+}\"` (`nt == ntRegexp` with `key == \"\"`) must remain valid.\n"
        "3. **Propagate Across All Callers & Fix `findPattern` Nested Braces**:\n"
        "   - Update all existing callers (`(*node).InsertRoute`, `(*node).addChild`, and `patParamKeys` in `tree.go`) to consume `patSegment`.\n"
        "   - In `(*node).findPattern` (`case ntParam, ntRegexp:`), replace `idx = strings.IndexByte(pattern, '}') + 1` with `idx = patNextSegment(pattern).endIdx` so regexp patterns containing `{m,n}` brace quantifiers (e.g. `\"/users/{id:[0-9]{2}}\"`) advance past the outer closing brace accurately, including during `Mux.Mount` conflict checks.\n"
        "4. **Constraints**:\n"
        "   - Modify ONLY non-test Go source files (do NOT edit, add, or delete any `*_test.go` files). Verify with `go test -skip TestThrottle ./...`."
    ),
    "c2": (
        "Implement cross-cutting Named Routes support across `chi.go`, `mux.go`, `tree.go`, and `context.go`:\n\n"
        "1. **Public Interfaces (`chi.go`)**:\n"
        "   - Add `Named(name string) Router` to the `Router` interface.\n"
        "   - Add `RoutePatternByName(name string) (string, bool)` to the `Routes` interface.\n"
        "2. **Routing Context (`context.go`)**:\n"
        "   - Add exported field `RouteName string` on `Context`, reset it to `\"\"` in `(*Context).Reset()`, and ensure `(*Context).Clone()` preserves it.\n"
        "   - Add top-level helper `func RouteName(r *http.Request) string` returning `rctx.RouteName` when `r != nil` and `RouteContext(r.Context()) != nil`, or `\"\"` otherwise.\n"
        "3. **Radix Tree & Route Introspection (`tree.go`)**:\n"
        "   - Store `name string` on `endpoint` (keep `(*node).InsertRoute(method methodTyp, pattern string, handler http.Handler) *node`'s 3-argument signature intact for existing callers, e.g. via `insertRouteNamed` or a helper on `*node`/`*endpoint`).\n"
        "   - In `(*node).FindRoute`, when a matching leaf node `rn` is found (`rn.endpoints[method] != nil`), set `rctx.RouteName = rn.endpoints[method].name`.\n"
        "   - Add `Names map[string]string` to `Route` (mapping HTTP method keys like `\"GET\"`, `\"POST\"`, `\"*\"` to non-empty endpoint names, ignoring mount stubs just like `Handlers`), populated in `(*node).routes()`.\n"
        "4. **Mux Inline Views & Lookup (`mux.go`)**:\n"
        "   - Implement `func (mx *Mux) Named(name string) Router` returning an inline `*Mux` view (like `With`) with `routeName: name` while preserving existing inline middlewares; also preserve `mx.routeName` inside `(*Mux).With(...)` so both `r.Named(\"x\").With(mw).Get(...)` and `r.With(mw).Named(\"x\").Get(...)` attach `\"x\"` to routes registered on that inline view without leaking `\"x\"` onto the parent `Mux`.\n"
        "   - Implement `func (mx *Mux) RoutePatternByName(name string) (string, bool)`: return `(\"\", false)` if `name == \"\"` or no route has that name; otherwise recursively search `mx.Routes()` and mounted `SubRoutes`, returning `(replaceWildcards(parentPattern + route.Pattern), true)`.\n"
        "5. **Constraints**:\n"
        "   - Modify ONLY non-test Go source files (do NOT edit, add, or delete any `*_test.go` files). Verify with `go test -skip TestThrottle ./...`."
    ),
}

MELA_GUIDANCE_EDIT = (
    "\n\nNote: This repository is indexed with `mela` (available on PATH).\n"
    "- Locate & understand in one pass: run `mela graph -i` or `mela search \"termA|termB|termC\"` (supports regex & `|` OR-alternation, returns Scope/symbol `file:start-end`, Intent, matched code lines, caller/callee `file:line`, and absolute `Root:` path) or `mela context <scope> --reverse`. Use the printed `Root:` path when calling file tools that require absolute paths.\n"
    "- Zero-waste edit & sync: write any new `@scope` (with Intent + `@hash pending`) and `@ref` annotations together with your code edits -> run `gofmt -w ...` and `go test -skip TestThrottle ./...` FIRST so code & formatting are settled -> run `mela hash --write` (do NOT chain `&& mela check --strict` yet) -> fix any printed scope-local hints or stale caller `@ref` lines directly from the printed `line N:` snippets -> run `mela check --strict` once at the end."
)

MELAO_GUIDANCE_EDIT = MELA_GUIDANCE_EDIT.replace("`mela`", "`melao`").replace("mela ", "melao ")

C1_TESTS = r'''package chi

import (
	"net/http"
	"net/http/httptest"
	"strings"
	"testing"
)

func TestHeldoutC1PatSegmentStructContract(t *testing.T) {
	seg := patNextSegment("/users/{id:[0-9]{2,4}}.json")
	if seg.typ != ntRegexp {
		t.Fatalf("expected ntRegexp, got %v", seg.typ)
	}
	if seg.key != "id" {
		t.Fatalf("expected key 'id', got %q", seg.key)
	}
	if seg.rexpat != "^[0-9]{2,4}$" {
		t.Fatalf("expected rexpat '^[0-9]{2,4}$', got %q", seg.rexpat)
	}
	if seg.tail != '.' {
		t.Fatalf("expected tail '.', got %q", seg.tail)
	}
	if seg.startIdx != 7 || seg.endIdx != 22 {
		t.Fatalf("expected span 7..22, got %d..%d", seg.startIdx, seg.endIdx)
	}

	staticSeg := patNextSegment("/healthz")
	if staticSeg.typ != ntStatic || staticSeg.endIdx != len("/healthz") {
		t.Fatalf("unexpected static segment: %+v", staticSeg)
	}
}

func TestHeldoutC1EmptyParamKeyPanicsButAnonRegexpAllowed(t *testing.T) {
	func() {
		defer func() {
			r := recover()
			if r == nil {
				t.Fatal("expected panic on empty param key '{}'")
			}
			msg, ok := r.(string)
			if !ok || !strings.Contains(msg, "empty param key") {
				t.Fatalf("unexpected panic value: %v", r)
			}
		}()
		mx := NewRouter()
		mx.Get("/users/{}/profile", func(w http.ResponseWriter, r *http.Request) {})
	}()

	// Anonymous regexp `{:[0-9]+}` must still work.
	mx := NewRouter()
	mx.Get("/items/{:[0-9]{2}}/detail", func(w http.ResponseWriter, r *http.Request) {
		w.WriteHeader(http.StatusOK)
		w.Write([]byte("ok"))
	})
	rec := httptest.NewRecorder()
	req := httptest.NewRequest(http.MethodGet, "/items/42/detail", nil)
	mx.ServeHTTP(rec, req)
	if rec.Code != http.StatusOK || rec.Body.String() != "ok" {
		t.Fatalf("expected 200 ok, got %d %q", rec.Code, rec.Body.String())
	}
}

func TestHeldoutC1FindPatternAndMountNestedQuantifierBraces(t *testing.T) {
	tr := &node{}
	tr.InsertRoute(mGET, "/users/{id:[0-9]{2}}/*", http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {}))
	if !tr.findPattern("/users/{id:[0-9]{2}}/*") {
		t.Fatal("expected findPattern to match nested quantifier braces '/users/{id:[0-9]{2}}/*'")
	}

	r := NewRouter()
	r.Get("/users/{id:[0-9]{2}}/profile", func(w http.ResponseWriter, r *http.Request) {})

	sub := NewRouter()
	sub.Get("/settings", func(w http.ResponseWriter, r *http.Request) {})

	// Mounting onto `/users/{id:[0-9]{2}}` when `/users/{id:[0-9]{2}}/*` exists must panic.
	r2 := NewRouter()
	r2.Get("/users/{id:[0-9]{2}}/*", func(w http.ResponseWriter, r *http.Request) {})
	defer func() {
		if recover() == nil {
			t.Fatal("expected Mount over existing nested-brace regexp wildcard path to panic")
		}
	}()
	r2.Mount("/users/{id:[0-9]{2}}", sub)
}
'''

C2_TESTS = r'''package chi

import (
	"net/http"
	"net/http/httptest"
	"testing"
)

func TestHeldoutC2NamedRoutesDispatchAndComposition(t *testing.T) {
	r := NewRouter()

	mwHeader := func(tag string) func(http.Handler) http.Handler {
		return func(next http.Handler) http.Handler {
			return http.HandlerFunc(func(w http.ResponseWriter, req *http.Request) {
				w.Header().Add("X-MW", tag)
				next.ServeHTTP(w, req)
			})
		}
	}

	var clonedCtx *Context

	r.Named("health.check").Get("/health", func(w http.ResponseWriter, req *http.Request) {
		w.Write([]byte(RouteName(req)))
	})

	// Unnamed sibling route on root router must not inherit previous name.
	r.Get("/unnamed", func(w http.ResponseWriter, req *http.Request) {
		w.Write([]byte("name=" + RouteName(req)))
	})

	// Both Named().With() and With().Named() must preserve middleware + name.
	r.Named("items.get").With(mwHeader("A")).Get("/items/{id}", func(w http.ResponseWriter, req *http.Request) {
		clonedCtx = RouteContext(req.Context()).Clone()
		w.Write([]byte(RouteName(req) + ":" + URLParam(req, "id")))
	})
	r.With(mwHeader("B")).Named("items.delete").Delete("/items/{id}", func(w http.ResponseWriter, req *http.Request) {
		w.Write([]byte(RouteName(req) + ":" + URLParam(req, "id")))
	})

	// Nested sub-router via Route / Mount.
	r.Route("/api/v1", func(api Router) {
		api.Named("users.detail").Get("/users/{userID}", func(w http.ResponseWriter, req *http.Request) {
			w.Write([]byte(RouteName(req) + ":" + URLParam(req, "userID")))
		})
	})

	// 1. Check Named().With() request + Context.Clone() + pool Reset() isolation.
	rec1 := httptest.NewRecorder()
	r.ServeHTTP(rec1, httptest.NewRequest(http.MethodGet, "/items/99", nil))
	if rec1.Body.String() != "items.get:99" || rec1.Header().Get("X-MW") != "A" {
		t.Fatalf("unexpected items.get response: body=%q mw=%q", rec1.Body.String(), rec1.Header().Get("X-MW"))
	}
	if clonedCtx == nil || clonedCtx.RouteName != "items.get" {
		t.Fatalf("expected cloned Context.RouteName == 'items.get', got %+v", clonedCtx)
	}

	// 2. Check unnamed route resets pooled Context.RouteName to "".
	rec2 := httptest.NewRecorder()
	r.ServeHTTP(rec2, httptest.NewRequest(http.MethodGet, "/unnamed", nil))
	if rec2.Body.String() != "name=" {
		t.Fatalf("expected empty RouteName on unnamed route, got %q", rec2.Body.String())
	}
	if clonedCtx.RouteName != "items.get" {
		t.Fatalf("Clone() did not isolate RouteName across pooled Reset: got %q", clonedCtx.RouteName)
	}

	// 3. Check With().Named() on same pattern with different HTTP method.
	rec3 := httptest.NewRecorder()
	r.ServeHTTP(rec3, httptest.NewRequest(http.MethodDelete, "/items/99", nil))
	if rec3.Body.String() != "items.delete:99" || rec3.Header().Get("X-MW") != "B" {
		t.Fatalf("unexpected items.delete response: body=%q mw=%q", rec3.Body.String(), rec3.Header().Get("X-MW"))
	}

	// 4. Check nested sub-router dispatch.
	rec4 := httptest.NewRecorder()
	r.ServeHTTP(rec4, httptest.NewRequest(http.MethodGet, "/api/v1/users/alice", nil))
	if rec4.Body.String() != "users.detail:alice" {
		t.Fatalf("unexpected subrouter response: %q", rec4.Body.String())
	}

	// 5. Check RoutePatternByName across root, shared-pattern methods, and mounted sub-routers.
	for name, want := range map[string]string{
		"health.check": "/health",
		"items.get":    "/items/{id}",
		"items.delete": "/items/{id}",
		"users.detail": "/api/v1/users/{userID}",
	} {
		got, ok := r.RoutePatternByName(name)
		if !ok || got != want {
			t.Fatalf("RoutePatternByName(%q) = (%q, %v), want (%q, true)", name, got, ok, want)
		}
	}

	if pat, ok := r.RoutePatternByName("missing.route"); ok || pat != "" {
		t.Fatalf("expected missing route lookup to return ('', false), got (%q, %v)", pat, ok)
	}
	if pat, ok := r.RoutePatternByName(""); ok || pat != "" {
		t.Fatalf("expected empty route name lookup to return ('', false), got (%q, %v)", pat, ok)
	}

	// 6. Check Route.Names map populated on Routes() and dry-run Find() sets rctx.RouteName.
	foundItemsNames := false
	for _, rt := range r.Routes() {
		if rt.Pattern == "/items/{id}" {
			foundItemsNames = true
			if rt.Names["GET"] != "items.get" || rt.Names["DELETE"] != "items.delete" {
				t.Fatalf("unexpected Route.Names on /items/{id}: %+v", rt.Names)
			}
		}
	}
	if !foundItemsNames {
		t.Fatal("did not find /items/{id} in r.Routes()")
	}

	dryCtx := NewRouteContext()
	if pat := r.Find(dryCtx, http.MethodGet, "/api/v1/users/bob"); pat != "/api/v1/users/{userID}" || dryCtx.RouteName != "users.detail" {
		t.Fatalf("Find() got pattern=%q RouteName=%q", pat, dryCtx.RouteName)
	}

	// 7. RouteName helper outside chi context returns "".
	plainReq := httptest.NewRequest(http.MethodGet, "/plain", nil)
	if got := RouteName(plainReq); got != "" {
		t.Fatalf("expected empty RouteName outside chi context, got %q", got)
	}
}
'''


import filecmp


def _forbidden_paths(ws: Path, upstream_repo: Path) -> list[str]:
    bad: set[str] = set()
    skip_dirs = {".git", ".mela", ".deja", ".codex", ".claude", ".cursor", ".gemini"}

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
        if _is_allowed_chi_path(rel):
            continue
        p_ws = ws / rel
        p_up = upstream_repo / rel
        if p_ws.exists() != p_up.exists():
            bad.add(rel)
        elif p_ws.is_file() and p_up.is_file() and not filecmp.cmp(p_ws, p_up, shallow=False):
            bad.add(rel)
    return sorted(bad)


HARNESS_DOT_PREFIXES = (".mela/", ".deja/", ".codex/", ".claude/", ".cursor/", ".gemini/")


def _is_allowed_chi_path(rel_path: str) -> bool:
    if rel_path.startswith(HARNESS_DOT_PREFIXES) or rel_path in {".melaignore", "DESIGN.md"}:
        return True
    if rel_path.endswith("_test.go"):
        return False
    if "/" not in rel_path and rel_path.endswith(".go"):
        return True
    if rel_path.startswith("middleware/") and rel_path.count("/") == 1 and rel_path.endswith(".go"):
        return True
    return False


def _sync_non_test_go(src_dir: Path, dst_dir: Path) -> None:
    for existing in dst_dir.glob("*.go"):
        if not existing.name.endswith("_test.go"):
            existing.unlink()
    for candidate in src_dir.glob("*.go"):
        if not candidate.name.endswith("_test.go"):
            shutil.copy2(candidate, dst_dir / candidate.name)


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

    _sync_non_test_go(ws, work_dir)
    if (ws / "middleware").is_dir():
        _sync_non_test_go(ws / "middleware", work_dir / "middleware")

    heldout_file = work_dir / f"heldout_{tid}_test.go"
    if tid == "c1":
        heldout_file.write_text(C1_TESTS)
    elif tid == "c2":
        heldout_file.write_text(C2_TESTS)
    else:
        raise ValueError(f"Unknown task id: {tid}")

    res = subprocess.run(
        ["go", "test", "-count=1", "-skip", "TestThrottle", "./..."],
        cwd=work_dir,
        capture_output=True,
        text=True,
    )
    test_ok = res.returncode == 0
    combined = (res.stdout + "\n" + res.stderr).strip()
    summary_lines = [ln for ln in combined.splitlines() if ln.strip()]
    elapsed_s = round(time.monotonic() - t0, 3)

    return {
        "passed": test_ok and len(forbidden) == 0 and (mela_ok is not False),
        "go_test_ok": test_ok,
        "go_test_summary": "\n".join(summary_lines[-6:]) if summary_lines else "",
        "forbidden_modified": forbidden,
        "mela_check_ok": mela_ok,
        "mela_strict_ok": mela_strict_ok,
        "mela_check_out": mela_out,
        "elapsed_seconds": elapsed_s,
    }


def main() -> None:
    parser = argparse.ArgumentParser(description="Verify a go-chi/chi benchmark workspace or print prompts.")
    parser.add_argument("--print-prompt", choices=["c1", "c2"], help="Print task prompt and exit")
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
    parser.add_argument("--task", choices=["c1", "c2"], help="Task ID to grade")
    parser.add_argument("--workspace", type=Path, help="Agent workspace directory")
    parser.add_argument("--upstream", type=Path, help="Clean go-chi/chi checkout at PINNED_COMMIT")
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
    work_dir = Path("/tmp/mela-bench2/verify-chi") / ws_slug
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
