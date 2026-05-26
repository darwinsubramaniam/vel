default:
    @just --list

# ── Rust ──────────────────────────────────────────────────────────────────────

test-rust:
    cargo nextest run --workspace

coverage-rust:
    cargo llvm-cov nextest --workspace --summary-only --fail-under-lines 90

coverage-rust-report:
    cargo llvm-cov nextest --workspace --html
    open target/llvm-cov/html/index.html

build-rust:
    cargo build --workspace

lint-rust:
    cargo clippy --workspace -- -D warnings

fmt-rust:
    cargo fmt --workspace

# ── Frontend ──────────────────────────────────────────────────────────────────

test-ui:
    cd apps/vel-gui && pnpm test

coverage-ui:
    cd apps/vel-gui && pnpm test:coverage

build-ui:
    cd apps/vel-gui && pnpm build

lint-ui:
    cd apps/vel-gui && pnpm lint

fmt-ui:
    cd apps/vel-gui && pnpm format

e2e:
    cd apps/vel-gui && pnpm test:e2e

# ── Combined ──────────────────────────────────────────────────────────────────

test: test-rust test-ui

coverage: coverage-rust coverage-ui

build: build-rust build-ui

lint: lint-rust lint-ui

fmt: fmt-rust fmt-ui

# ── Dev ───────────────────────────────────────────────────────────────────────

dev:
    cd apps/vel-gui && pnpm tauri dev

# ── Setup (run once) ──────────────────────────────────────────────────────────

setup:
    cargo install --locked cargo-llvm-cov
    cargo install --locked cargo-nextest
    cd apps/vel-gui && pnpm install
