# vel

Open-source Synergy alternative in Rust. One keyboard and mouse controls multiple computers on a local network. Named after the divine spear (வேல்) of Murugan — precise, fast, purposeful.

---

## What this app does

- **Server mode**: the machine with the physical keyboard and mouse. Captures input, detects cursor leaving screen edge, forwards to the active client.
- **Client mode**: a machine being controlled. Receives input events and injects them as if they came from local hardware.
- **Shared clipboard**: syncs on every focus switch between machines.
- **Screen topology**: user defines which screen is left/right/top/bottom of which in the GUI.
- **mDNS discovery**: machines find each other on LAN automatically, no IP config.
- **All traffic encrypted** with TLS (rustls). No plaintext mode, ever.

---

## Workspace layout

```
vel/
├── crates/
│   ├── vel-core/            # shared: protocol messages, topology, error types
│   ├── vel-server/          # input capture + forwarding logic
│   ├── vel-client/          # input injection logic
│   └── vel-platform-macos/  # macOS-specific: CGEvent, NSPasteboard
├── apps/
│   └── vel-gui/             # Tauri v2 + React + shadcn/ui frontend
└── Cargo.toml               # workspace root
```

Each crate has a single responsibility. `vel-core` has zero platform code. Platform crates are only pulled in by `vel-server` and `vel-client` via feature flags or conditional deps.

---

## Development phases

| Phase | Scope |
|---|---|
| 1 | macOS only — full server+client loop, clipboard, mDNS, Tauri GUI |
| 2 | Linux — X11 first, then Wayland (libei) |
| 3 | Windows — SendInput, Raw Input API |

Do not add Linux or Windows code during Phase 1. Platform abstraction lives in `vel-platform-*` crates — add new ones per phase.

---

## Task runner — `just`

All common operations run through a `justfile` at the workspace root. Install once: `brew install just`.

| Command | What it does |
|---|---|
| `just test` | Run all Rust + frontend tests |
| `just coverage` | Run coverage — fails if either drops below 90% |
| `just coverage-report` | Open HTML coverage report in browser |
| `just build` | Build all Rust crates + frontend |
| `just lint` | `cargo clippy` + `tsc --noEmit` |
| `just fmt` | `cargo fmt` + `prettier` |

CI runs `just coverage`. Same command locally — no drift.

**Coverage tools:**
- Rust: `cargo-llvm-cov` + `cargo-nextest` — install via `cargo install cargo-llvm-cov cargo-nextest`
- Frontend: `@vitest/coverage-v8` — bundled in devDependencies

---

## Rules

### Dependencies
- Always use the **latest available version** of every crate and npm package.
- Lock `major.minor` only. Patch is always open. Example: `"1.52"` not `"1.52.0"`.
- Before adding a new dependency, fetch the current latest from crates.io or npmjs.org. Never guess.
- If pinning below latest, add a comment explaining exactly why.

### Testing
- Minimum **90% coverage** on every crate and on the GUI — enforced before any PR.
- Tests are written **after the feature is complete, before the PR is opened**.
- Rust: `cargo-llvm-cov` for coverage. Unit tests inline in `src/`, integration tests in `crates/*/tests/`.
- Frontend: Vitest for unit/component tests, Playwright for E2E.
- Every async function gets a `#[tokio::test]`. Every fallible public function gets both happy-path and error-path tests.

### Code style
- No comments explaining what code does. Only comment the non-obvious *why*.
- No dead code, no `#[allow(unused)]` without a documented reason.
- All errors go through `thiserror` types — no `.unwrap()` outside tests.
- Logging via `tracing` — no `println!` in library code.

### UI
- All UI components come from **shadcn/ui** first. Only build custom if shadcn has no equivalent.
- Tailwind utility classes only. No custom CSS files unless there is no other way.
- The Tauri GUI communicates with the Rust core via Tauri commands and events — no direct system calls from the frontend.

---

## Key design decisions

- **Mouse uses UDP**, everything else uses TCP. Mouse movement is high-frequency and latest-packet-wins — dropped packets are fine. Keyboard events and clipboard must never drop.
- **Cursor locking**: when server detects cursor at a screen edge with an active client on that side, it warps the cursor back to the edge and starts forwarding. Cursor is released when a "release" hotkey fires.
- **Clipboard sync on focus switch only** — not continuous polling. Avoids thrashing large clipboard contents.
- **Screen topology is a directed adjacency map**: each screen has optional `left`, `right`, `top`, `bottom` neighbours. Stored in `vel-core`.
- **macOS requires Accessibility permission** on both server and client. The GUI handles the permission request and shows clear status. The daemon refuses to start without it.

---

## What gets built first

Before any GUI work, the headless core must work:
1. `vel-core` message types and topology structs compile and serialize cleanly.
2. `vel-platform-macos` can tap CGEvents and log them to terminal.
3. TCP + UDP server/client can forward mouse and keyboard events end-to-end between two macOS machines.
4. Clipboard syncs on focus switch.

GUI is built on top of a working headless daemon — not alongside it.
