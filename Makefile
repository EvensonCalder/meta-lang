.PHONY: check fmt clippy test mela-check docs-check build hooks atlas

# Run the full CI-equivalent verification gate locally
check: fmt clippy test mela-check docs-check

fmt:
	cargo fmt --all -- --check

clippy:
	cargo clippy --all-targets -- -D warnings
	cargo clippy --no-default-features --bin melao -- -D warnings

test:
	cargo test --all-targets

mela-check:
	cargo run --quiet --bin mela -- check --strict
	cargo run --quiet --bin melao -- check --strict
	cargo run --quiet --bin mela -- --root examples/auth_service check --strict
	cargo run --quiet --bin melao -- --root examples/auth_service check --strict

# Fail if generated benchmark tables in docs/BENCHMARKS.md drift from benchmarks/results/*.json
docs-check:
	python3 benchmarks/render_tables.py --check

build:
	cargo build --release

# Enable version-controlled Git hooks (.githooks/pre-commit & pre-push)
hooks:
	chmod +x .githooks/pre-commit .githooks/pre-push
	git config core.hooksPath .githooks
	@echo "Enabled Git hooks (.githooks/pre-commit, .githooks/pre-push)."

atlas:
	cargo run --quiet --bin mela -- graph -o ARCHITECTURE.md
