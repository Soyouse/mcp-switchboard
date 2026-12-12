//! The ONE binary of mcp-switchboard's Rust side; it only dispatches.
//! `switchboard sync [--verbose] [--then-node <script>]`: the MCP configuration of Claude Code copied to Codex
//! and Antigravity (see `switchboard-sync-io`).
//! WARNING: the data file (`sync-texts.json`) is read from the PARENT of this binary's folder: the binary MUST
//! stay in `<repository>/release/`. An unknown command is refused with code 1; a panic of our own code is told
//! on stderr and exits 1 (the oracle's own failures exit 1 too).
#![forbid(unsafe_code)]

use std::path::PathBuf;

fn repo_root() -> PathBuf {
    std::env::current_exe().ok().and_then(|exe| exe.parent().and_then(|d| d.parent()).map(PathBuf::from)).unwrap_or_else(|| PathBuf::from("."))
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let code = match args.first().map(String::as_str) {
        Some("sync") => {
            let rest = args[1..].to_vec();
            std::panic::catch_unwind(move || switchboard_sync_io::run(&rest, &repo_root())).unwrap_or_else(|_| {
                eprintln!("switchboard sync: internal error (see the panic above)");
                1
            })
        }
        _ => {
            eprintln!("usage: switchboard sync [--verbose] [--then-node <script>]");
            1
        }
    };
    std::process::exit(code);
}
