# mcp-switchboard: the local MCP switchboard

**The problem.** Every window of Claude Code (or Codex, or Antigravity) starts its own copy of every stdio MCP server, whether it uses it or not. 10 servers × 4 windows = 40 processes, most of them idle.

**What the switchboard does.** One small local service (`127.0.0.1`), always on. Windows connect to it by address instead of starting their servers:

- **A window that opens starts nothing.** The MCP handshake (`initialize`, tool lists) is served from the *memory* of what that same server already answered, word for word.
- **At the first real call, the window gets ITS OWN server**, started for it alone, with its original handshake replayed. Never shared with another window: state, connections and pending work stay each window's own, as with stdio.
- **The window closes, its server stops** (its whole process tree).
- **Stale memory** (server updated): the live list is compared at the first call; when it differs, the memory is rewritten and the client receives `list_changed`.

## Reliability (measured, see `tests/standard.test.js`)

| Case | Behaviour |
|---|---|
| Window closed cleanly (Codex: `DELETE`) | server stopped at once |
| Window gone without a word (Claude Code, Gemini/Antigravity) | the kernel sees the socket drop (`keepalive`); after 30 s without activity, server stopped |
| Server that crashes | the request gets a named error; the next one starts it again |
| Switchboard restarted | unknown session ⇒ `404` ⇒ the client starts its handshake again (MCP specification) |
| Command not found | named error at the call, never silence |

**Security (MCP specification 2025-06-18):** listens on `127.0.0.1` by default, or on a declared private address (`"hote"`: under Windows, a dedicated loopback card avoids the connections lost on 127/8 under load), never on 0.0.0.0 nor a public address; `Host` and `Origin` checked (against DNS rebinding), bearer token required on every request. The token is never written in clear in the clients' configuration: `Bearer ${MCP_SWITCHBOARD_TOKEN}`.

## Usage

```sh
node bin/mcp-switchboard.js installer          # the OS's own service (Windows, macOS, Linux) + token
node bin/mcp-switchboard.js basculer crm stats # these entries of ~/.mcp.json go through the switchboard
node bin/mcp-switchboard.js etat                # sessions and running servers
node bin/mcp-switchboard.js revenir crm         # back to stdio, word for word
```

Configuration: `%APPDATA%\mcp-switchboard\switchboard.json` (Windows) · `~/Library/Application Support/mcp-switchboard/` (macOS) · `~/.config/mcp-switchboard/` (Linux). Read again while running.

## Development

`npm run ci` (the whole suite, what the CI runs on the 3 systems) · `npm run ci:clean-clone` (the same suite on a fresh clone of `HEAD`, without GitHub) · `npm run test:pure` · mutation: `stryker run --mutate <file>` (7 pure modules, floor 100 %). The catalogue of files is `ARBORESCENCE.md`.

**The repository's own judges** (`tests/gates.test.js`, part of `npm run ci`): no personal data, the workflow only calls `npm run ci`, every code file is catalogued, no source was left instrumented by the mutation.

**Git hooks**, turned on by `npm install`: before each commit, `tools/fuite-gate.mjs` judges the files, then the message (e-mail, personal folder, Tailscale address or host name), and `stack`, when it is installed, runs further gates; before each push, the whole suite. Each contributor can add forbidden patterns of their own (their name, their machines) in a local file that is never tracked: `~/.config/mcp-switchboard/fuites.txt`, one entry per line, or another path through `MCP_SWITCHBOARD_FUITES`.
