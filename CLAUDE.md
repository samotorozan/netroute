# CLAUDE.md — NetRoute

Per-app network routing for Windows: pick which apps (games, Discord, ...) go out over the phone's mobile data; everything else uses home internet. Design: docs/ARCHITECTURE.md.

## Language
- Talk to the user in Turkish. Code, comments, commits, PR text in English.

## Rules
- Don't write a routing engine; use sing-box behind the Engine adapter.
- No injection, memory reading or file tampering with game processes (anti-cheat).
- Privileges only in the service; the UI runs unprivileged. IPC local + ACL; core API on 127.0.0.1 + secret.
- Every downloaded binary is SHA-256 verified and version-pinned.
- Store adapters by GUID/LUID, never by name.
- Load balancing, aria2 and bonding are out of scope unless the user asks.

## Match the model to the step

Owner's rule, 2026-12-28, for every project. Do each step with the cheapest model that does it well.

| Step | Model |
|---|---|
| Searching, listing, reading many files, mechanical edits | `haiku` |
| Code, tests and docs from a clear spec | `sonnet` |
| Planning, design, hard bugs, review; anything on security, money or legal text | `opus` |
| The hardest architecture or research, when `opus` is not enough | `fable`, after the owner's yes |

- This rule allows subagents for steps that are big enough to pay for their cold start. Set `model` on each one;
  without it, a subagent may run on the session's model. Do small steps inline.
- Claude cannot change its own session's model. If the whole task suits another one, say so in one line at the start
  (`/model ...`). Avoid switching mid-session: the new model reads the whole context again without the cache.
- Check a cheaper model's result before using it. If it fails, go one level up instead of retrying at the same level.
- A model set in an agent's file or a project's plan wins over this table.

## Layout
- `crates/core`: pure logic (settings, adapter choice, sing-box rendering, Valve list, usage, data files). Most tests live here.
- `crates/win`: IP Helper API (adapters, counters, routes, metrics), job object, admin check.
- `crates/engine`: `plan` (pure decisions) + the reconcile loop that runs sing-box, Valve routes, phone metric, usage; Clash API client.
- `crates/cli`: `netroute` binary (`adapters`, `list`, `set`, `remove`, `run`, `status`, ...).
- `crates/ipc`: control pipe protocol (`\\.\pipe\netroute`, JSON lines, DACL), server and client.
- `ui/`: React + TypeScript + Vite front end; `ui/src-tauri`: unprivileged Tauri 2 shell (pipe proxy, process list, tray, elevated start). Plain browser = mock service.
- `scripts/`: `fetch-singbox.ps1` (pinned download into `scripts/dl/`, not committed) and `netroute-run.cmd`.
- `docs/`: architecture.

## Commands
- Rust: `cargo build`, `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --all`
  (rustup is in `%USERPROFILE%\.cargo\bin`; add it to PATH in Git Bash).
- Try without touching ProgramData: set `NETROUTE_DIR` to a temp folder.
- UI: `cd ui; npm test` (wrapper fixes Vitest on lowercase `c:\`), `npm run build`; browser with mock: `npm run dev`; desktop app: `npx tauri dev`
- Service: `netroute service install|uninstall|stop` (admin); the app toggles it with "Windows açılışında başlat".
- Screenshots of the app: capture with PrintWindow (no focus change); never bring windows to front, the user may be busy.
- sing-box for tests and local runs: `scripts/fetch-singbox.ps1`
- Manual: `scripts/netroute-run.cmd` (admin); `netroute status`

## Git
- Public repository: no real names, network names, local paths or addresses in files, screenshots or commits.
- main protected; feat/<name>, fix/<name> branches + small PRs. No --no-verify, no force push.
