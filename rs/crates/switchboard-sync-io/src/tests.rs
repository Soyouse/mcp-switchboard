//! The shell on real files in a temporary home folder (never the user's): every step, its order, its texts.

use super::*;
use std::path::PathBuf;

const START: &str = "# MCP_SYNC_START — généré par sync-mcps.js, NE PAS ÉDITER";
const END: &str = "# MCP_SYNC_END";

fn data() -> String {
    fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..").join(DATA_FILE)).expect("data file at the repository root")
}

fn temp_home(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("switchboard-sync-io-{label}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join(".codex")).unwrap();
    dir
}

fn home_str(dir: &Path) -> String {
    dir.to_string_lossy().replace('\\', "/")
}

fn put(dir: &Path, rel: &str, text: &str) {
    let p = dir.join(rel);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, text).unwrap();
}

fn read(dir: &Path, rel: &str) -> String {
    fs::read_to_string(dir.join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

fn no_env(_: &str) -> Option<String> {
    None
}

fn sync(dir: &Path, tty: bool, args: &[&str], node: &mut dyn FnMut(&str, &str, &Outcome) -> Result<i32, String>) -> Outcome {
    let mut world = World { home: home_str(dir), windows: cfg!(windows), env: &no_env, tty, node };
    run_with(Ok(data()), &mut world, &args.iter().map(|s| s.to_string()).collect::<Vec<_>>())
}

fn never(_: &str, _: &str, _: &Outcome) -> Result<i32, String> {
    panic!("node must not run without --then-node")
}

#[test]
fn home_is_userprofile_then_home_then_undefined() {
    let both = |k: &str| match k {
        "USERPROFILE" => Some("U".to_string()),
        "HOME" => Some("H".to_string()),
        _ => None,
    };
    assert_eq!(home_of(&both), "U");
    let empty_profile = |k: &str| match k {
        "USERPROFILE" => Some(String::new()),
        "HOME" => Some("H".to_string()),
        _ => None,
    };
    assert_eq!(home_of(&empty_profile), "H");
    assert_eq!(home_of(&no_env), "undefined");
}

#[test]
fn a_full_run_writes_every_file_in_the_oracle_shape() {
    let dir = temp_home("full");
    put(&dir, ".mcp.json", r#"{"mcpServers":{"a":{"command":"node","args":["a.js"],"env":{"K":"v"}},"h":{"type":"http","url":"http://127.0.0.1:47800/mcp/h","headers":{"Authorization":"Bearer ${T}"}}}}"#);
    put(&dir, ".claude.json", r#"{"mcpServers":{"a2":{"command":"node","args":["a.js"]}}}"#);
    put(&dir, ".codex/config.toml", &format!("model = \"x\"\n\n{START}\nold\n{END}\n\n[other]\nk = 1\n"));
    put(&dir, ".claude/commands/one.md", "---\nname: one\n---\nbody");
    put(&dir, ".claude/commands/two.txt", "no");
    put(&dir, ".claude/commands/three.sync-conflict-x.md", "no");
    fs::create_dir_all(dir.join(".claude/commands/folder.md")).unwrap();
    put(&dir, ".claude/CLAUDE.md", "see .claude/x and .claude/y\n");
    let o = sync(&dir, false, &[], &mut never);
    assert_eq!(o, Outcome { out: String::new(), err: "[sync-mcps] doublon ignoré : a2 (alias de a)\n".into(), code: 0 });
    let block = format!("{START}\n\n[mcp_servers.a]\ncommand = \"node\"\nargs = [\"a.js\"]\nenv = {{ K = \"v\" }}\n\n[mcp_servers.h]\nurl = \"http://127.0.0.1:47800/mcp/h\"\nbearer_token_env_var = \"T\"\n\n{END}");
    assert_eq!(read(&dir, ".codex/config.toml"), format!("model = \"x\"\n\n{block}\n\n[other]\nk = 1\n"));
    assert_eq!(
        read(&dir, ".gemini/config/mcp_config.json"),
        "{\n  \"mcpServers\": {\n    \"a\": {\n      \"command\": \"node\",\n      \"args\": [\n        \"a.js\"\n      ],\n      \"env\": {\n        \"K\": \"v\"\n      }\n    },\n    \"h\": {\n      \"serverUrl\": \"http://127.0.0.1:47800/mcp/h\",\n      \"headers\": {\n        \"Authorization\": \"Bearer ${T}\"\n      }\n    }\n  }\n}"
    );
    assert_eq!(read(&dir, ".agents/skills/one/SKILL.md"), "---\nname: one\n---\nbody");
    assert_eq!(read(&dir, ".gemini/antigravity-cli/skills/one/SKILL.md"), "---\nname: one\n---\nbody");
    for absent in [".agents/skills/two.txt", ".agents/skills/three.sync-conflict-x", ".agents/skills/folder"] {
        assert!(!dir.join(absent).exists(), "{absent}");
    }
    assert_eq!(read(&dir, "AGENTS.md"), "see .Codex/x and .Codex/y\n");
    assert_eq!(read(&dir, ".codex/AGENTS.md"), "see .Codex/x and .Codex/y\n");
}

#[test]
fn ok_lines_print_on_a_terminal_or_with_verbose_only() {
    let dir = temp_home("ok");
    put(&dir, ".codex/config.toml", "");
    put(&dir, ".claude/commands/s.md", "x");
    put(&dir, ".claude/CLAUDE.md", "x");
    let home = home_str(&dir);
    let sep = if cfg!(windows) { "\\" } else { "/" };
    let gemini = |rest: &str| format!("{}{sep}.gemini{sep}{}", dir_join_base(&home), rest.replace('/', sep));
    let expected = format!(
        "OK — 0 MCP servers synchronisés vers {home}/.codex/config.toml\nOK — 0 MCP servers synchronisés vers {}\nOK — 1 skills synchronisés vers {home}/.agents/skills\nOK — 1 skills synchronisés vers {}\nOK — CLAUDE.md synchronisé vers AGENTS.md (et .codex/AGENTS.md)\n",
        gemini("config/mcp_config.json"),
        gemini("antigravity-cli/skills")
    );
    assert_eq!(sync(&dir, true, &[], &mut never).out, expected);
    assert_eq!(sync(&dir, false, &["--verbose"], &mut never).out, expected);
    assert_eq!(sync(&dir, false, &[], &mut never).out, "");
    assert_eq!(read(&dir, ".codex/config.toml"), format!("\n\n{START}\n\n{END}\n"));
}

/// `path.join` of the home as the oracle gives it (`/` turned into the OS separator).
fn dir_join_base(home: &str) -> String {
    join_path(&[home], cfg!(windows))
}

#[test]
fn duplicate_keys_stop_after_the_codex_write_with_code_1() {
    let dir = temp_home("dupes");
    put(&dir, ".mcp.json", r#"{"mcpServers":{"a":{"command":"x"}}}"#);
    put(&dir, ".codex/config.toml", "[mcp_servers.a]\ncommand = \"manual\"\n");
    put(&dir, ".claude/CLAUDE.md", "x");
    let o = sync(&dir, true, &[], &mut never);
    let codex = format!("{}/.codex/config.toml", home_str(&dir));
    assert_eq!(o.code, 1);
    assert_eq!(o.out, "");
    assert_eq!(o.err, format!("[sync-mcps] 🚨 CLÉS DUPLIQUÉES dans {codex} : [mcp_servers.a] — Codex REFUSERA de démarrer. Retirer l'entrée MANUELLE (le bloc sync est la source).\n"));
    assert!(read(&dir, ".codex/config.toml").contains(START), "written before judged");
    assert!(!dir.join(".gemini").exists() && !dir.join("AGENTS.md").exists(), "nothing after the stop");
}

#[test]
fn a_missing_codex_file_is_fatal_with_node_text() {
    let dir = temp_home("fatal");
    let o = sync(&dir, false, &[], &mut never);
    assert_eq!(o.code, 1);
    let shown = if cfg!(windows) { join_path(&[&format!("{}/.codex/config.toml", home_str(&dir))], true) } else { format!("{}/.codex/config.toml", home_str(&dir)) };
    assert_eq!(o.err, format!("[sync-mcps] Erreur fatale : ENOENT: no such file or directory, open '{shown}'\n"));
}

#[test]
fn a_null_server_is_fatal_with_the_v8_text() {
    let dir = temp_home("null");
    put(&dir, ".mcp.json", r#"{"mcpServers":{"a":null}}"#);
    put(&dir, ".codex/config.toml", "");
    let o = sync(&dir, false, &[], &mut never);
    assert_eq!((o.code, o.err.as_str()), (1, "[sync-mcps] Erreur fatale : Cannot read properties of null (reading 'url')\n"));
    assert_eq!(read(&dir, ".codex/config.toml"), "", "nothing written");
}

#[test]
fn unreadable_sources_read_as_no_servers() {
    let dir = temp_home("soft");
    put(&dir, ".mcp.json", "\u{feff}{\"mcpServers\":{\"a\":{\"command\":\"x\"}}}");
    fs::create_dir_all(dir.join(".claude.json")).unwrap();
    put(&dir, ".codex/config.toml", "x = 1");
    let o = sync(&dir, false, &[], &mut never);
    assert_eq!(o, Outcome::default());
    assert_eq!(read(&dir, ".codex/config.toml"), format!("x = 1\n\n{START}\n\n{END}\n"));
    assert_eq!(read(&dir, ".gemini/config/mcp_config.json"), "{\n  \"mcpServers\": {}\n}");
}

#[test]
fn then_node_runs_last_with_everything_printed_before_and_its_code_wins() {
    let dir = temp_home("node");
    put(&dir, ".codex/config.toml", "");
    put(&dir, ".mcp.json", r#"{"mcpServers":{"a":{"command":"x"},"b":{"command":"x"}}}"#);
    let mut calls = Vec::new();
    let mut node = |script: &str, prefix: &str, so_far: &Outcome| -> Result<i32, String> {
        calls.push((script.to_string(), prefix.to_string(), so_far.err.clone(), dir.join("AGENTS.md").exists() || dir.join(".gemini").exists()));
        Ok(3)
    };
    let o = sync(&dir, false, &["--then-node", "/x/build.js"], &mut node);
    assert_eq!(o.code, 3);
    assert_eq!(calls, [("/x/build.js".to_string(), "[sync-mcps] 🚨 doctrine des sous-agents NON régénérée : ".to_string(), "[sync-mcps] doublon ignoré : b (alias de a)\n".to_string(), true)]);
    let mut broken = |_: &str, _: &str, _: &Outcome| -> Result<i32, String> { Err("node: not found".to_string()) };
    let o = sync(&dir, false, &["--then-node", "/x/build.js"], &mut broken);
    assert_eq!(o.code, 0, "a Node that cannot start is told, never fatal");
    assert!(o.err.ends_with("[sync-mcps] 🚨 doctrine des sous-agents NON régénérée : node: not found\n"), "{}", o.err);
}

#[test]
fn a_bad_data_file_is_refused_by_name() {
    let mut world = World { home: "h".into(), windows: false, env: &no_env, tty: false, node: &mut never };
    let o = run_with(Err("sync-texts.json: missing".into()), &mut world, &[]);
    assert_eq!((o.code, o.err.as_str()), (1, "switchboard sync: sync-texts.json: missing\n"));
    let o = run_with(Ok("{}".into()), &mut world, &[]);
    assert_eq!(o.code, 1);
    assert!(o.err.contains("\"mark_start\" is missing"), "{}", o.err);
}

#[test]
fn node_error_texts() {
    let e = io::Error::from(io::ErrorKind::NotFound);
    let shown = if cfg!(windows) { "a\\b" } else { "a/b" };
    assert_eq!(node_error(&e, "open", "a/./b"), format!("ENOENT: no such file or directory, open '{}'", if cfg!(windows) { shown } else { "a/./b" }));
    let e = io::Error::from(io::ErrorKind::PermissionDenied);
    assert_eq!(node_error(&e, "mkdir", "d"), "EPERM: operation not permitted, mkdir 'd'");
}

#[test]
fn the_node_program_is_the_oracle_call() {
    assert!(NODE_MAIN.contains("require(p).main([])") && NODE_MAIN.contains("console.error(pre+e.message)"));
}
