# File catalogue

One line per code file. `tests/gates.test.js` goes red when a file of `src/`, `bin/`, `tools/`, `tests/` or `.githooks/` is missing here, or when a line names a file that is gone.

## Service
- `src/main.js`: entry of the service. Reads the configuration (named refusal when invalid) and the token, listens, reads the configuration again while running, stops cleanly.
- `src/serveur.js`: Streamable HTTP (official SDK), host and token checks, end of a session by inactivity, routes `/sante`, `/relire`, `/arreter`.
- `src/session.js`: one window and its server. Memory of the handshake, queue while the server starts, replay, comparison with the live list.
- `src/session-pure.js`: pure decision, what to do with each message (server cold or warm).
- `src/enfant.js`: start and stop of the process tree, Windows executables found without a shell.
- `src/souvenir.js`: atomic write of the memory to disk.
- `src/souvenir-pure.js`: pure decision of the memory (key, cap).
- `src/config-pure.js`: check of the configuration, allowed addresses, `${VAR}` and `${VAR:-default}` expanded.
- `src/bascule-pure.js`: plan that moves a stdio entry to the switchboard, and its exact inverse.
- `src/service-pure.js`: service file of each OS (Windows task, macOS LaunchAgent, Linux systemd unit).
- `src/verification.js`: proof that the switchboard exposes the same tools as a direct start.
- `src/paths.js`: the only module that knows the locations proper to each OS.
- `src/journal.js`: bounded log.

## Commands
- `bin/mcp-switchboard.js`: `installer`, `basculer`, `revenir`, `etat`, `poser-aide`.
- `bin/entete-jeton.js`: Claude Code's `headersHelper`, the token read from the switchboard's own file (no variable).
- `bin/sans-fenetre.vbs`: Windows launcher without a window, passes the exit code on.

## Repository tools
- `tools/fuite-pure.js`: pure decision of the leak judge (generic patterns, allowed exceptions, personal list).
- `tools/fuite-gate.mjs`: leak judge over the tracked and staged files, and over a commit message (`--message`).
- `tools/ci-clean-clone.mjs`: replays `npm run ci` on a fresh clone (detached worktree, `npm ci` inside).
- `tools/build-linux.sh`: forge runner of the Linux binary (`forge --conf forge-linux.conf build --release -q`), target in memory, copied to `release/switchboard`.

## Git hooks (turned on by `npm install`, `prepare` script)
- `.githooks/pre-commit`: leak judge over the files, then further gates (`stack`, when installed).
- `.githooks/commit-msg`: leak judge over the message, then the message rules (`stack`, when installed).
- `.githooks/pre-push`: the whole suite.

## Tests
- `tests/standard.test.js`: end to end against real processes, the windows.
- `tests/standard-fin.test.js`: end to end, the endings (closed, gone, crashed, impossible to start).
- `tests/standard-porte.test.js`: end to end, the door (token, origin, variables, service commands, address).
- `tests/fixtures/banc-standard.js`: the bench shared by these three files, which vitest runs in parallel.
- `tests/fixtures/faux-serveur.js`: minimal stdio MCP server for the tests.
- `tests/session-pure.test.js`: decision of the sessions.
- `tests/bascule-pure.test.js`: plans to move an entry and to move it back.
- `tests/souvenir-config-pure.test.js`: memory, configuration, paths, service.
- `tests/fuite-pure.test.js`: decision of the leak judge.
- `tests/gates.test.js`: judges of the repository (leaks, CI = one local command, catalogue, hooks, sources not instrumented).

## Rust side (`rs/`, built by `forge`, binary `release/switchboard`)
`switchboard sync [--verbose] [--then-node <script>]`: Rust twin of the Node script that syncs the MCP configurations (Codex, Antigravity, skills, rules file), which stays the oracle. No external crate.
- `rs/crates/switchboard-js/`: the JavaScript semantics the sync needs, as V8 has them (JSON, key order, `String(v)`, `trimEnd`, `$` patterns).
- `rs/crates/switchboard-sync/`: pure decisions (merge and duplicates, Codex TOML block, Antigravity JSON, replacement of the block, duplicate keys).
- `rs/crates/switchboard-sync-io/`: input and output shell, steps in the oracle's order.
- `rs/crates/switchboard/`: the binary, which only dispatches; `rs/crates/switchboard/tests/sync_differential.rs` compares it with the oracle on the real configurations and on edge cases.
- `sync-texts.json`: paths and texts of the sync (data, never in the code).
- `forge.conf`, `forge-linux.conf`: build settings (Windows, Linux).

## Configuration
`package.json`, `vitest.config.js`, `vitest.pure.config.js` (pure suites for the mutation), `stryker.conf.json` (mutation of the pure modules, threshold 100), `.github/workflows/ci.yml` (calls `npm run ci` on Linux, Windows and macOS), `.gitattributes` (LF everywhere), `stack.conf` and `.assay-gates` (which gates apply, and their typed exceptions).
