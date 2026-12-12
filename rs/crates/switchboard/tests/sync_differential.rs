//! Differential test: `switchboard sync` against the Node script it replaces (the ORACLE, never modified), on the
//! REAL configurations of the machine copied into two scratch home folders, then on edge cases. Both runs must
//! leave byte-identical file trees and print the same lines (the home folder's own path masked) with the same
//! exit code. The real files are only READ: both runs point USERPROFILE and HOME at their scratch copy.
//! The oracle is `$SYNC_ORACLE`, else `<home>/.codex/sync-mcps.js`; absent = the test says so and passes (a
//! machine without it has nothing to compare). The sub-agent builder the oracle requires is replaced in both
//! homes by a stub, so its own side effects never run here.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

struct Run {
    out: String,
    err: String,
    code: i32,
}

fn real_home() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE").filter(|v| !v.is_empty()).or_else(|| std::env::var_os("HOME")).map(PathBuf::from)
}

fn oracle() -> Option<PathBuf> {
    let p = std::env::var_os("SYNC_ORACLE").map(PathBuf::from).or_else(|| real_home().map(|h| h.join(".codex").join("sync-mcps.js")))?;
    p.is_file().then_some(p)
}

fn scratch(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("switchboard-diff-{label}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// The binary beside its data file, as the release layout has it.
fn install(root: &Path) -> PathBuf {
    let exe = PathBuf::from(env!("CARGO_BIN_EXE_switchboard"));
    fs::create_dir_all(root.join("release")).unwrap();
    let dst = root.join("release").join(exe.file_name().unwrap());
    fs::copy(&exe, &dst).unwrap();
    fs::copy(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../sync-texts.json"), root.join("sync-texts.json")).unwrap();
    dst
}

fn copy_tree(src: &Path, dst: &Path) {
    fs::create_dir_all(dst).unwrap();
    for e in fs::read_dir(src).unwrap() {
        let e = e.unwrap();
        let t = e.file_type().unwrap();
        if t.is_dir() {
            copy_tree(&e.path(), &dst.join(e.file_name()));
        } else if t.is_file() {
            fs::copy(e.path(), dst.join(e.file_name())).unwrap();
        }
    }
}

fn tree(root: &Path) -> Vec<(String, Vec<u8>)> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for e in fs::read_dir(&dir).unwrap() {
            let e = e.unwrap();
            let rel = e.path().strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/");
            if e.file_type().unwrap().is_dir() {
                out.push((format!("{rel}/"), Vec::new()));
                stack.push(e.path());
            } else {
                out.push((rel, fs::read(e.path()).unwrap()));
            }
        }
    }
    out.sort();
    out
}

/// The home folder's path masked; Node's `Require stack` lines cut (declared divergence: the oracle names its
/// own file, the Rust side's Node names `[eval]`).
fn mask(text: &str, home: &Path) -> String {
    let h = home.to_string_lossy().to_string();
    let masked = text.replace(&h, "<HOME>").replace(&h.replace('\\', "/"), "<HOME>");
    match masked.find("\nRequire stack:") {
        Some(at) => {
            let rest = &masked[at + 1..];
            let tail = rest.find("\n[").map_or("\n", |i| &rest[i..]);
            format!("{}{tail}", &masked[..at])
        }
        None => masked,
    }
}

fn spawn(mut cmd: Command, home: &Path, env: &[(&str, &str)]) -> Run {
    cmd.env("USERPROFILE", home).env("HOME", home).stdin(Stdio::null());
    for (k, v) in env {
        cmd.env(k, v);
    }
    let o = cmd.output().expect("spawn");
    Run { out: mask(&String::from_utf8_lossy(&o.stdout), home), err: mask(&String::from_utf8_lossy(&o.stderr), home), code: o.status.code().unwrap_or(-1) }
}

const STUB_OK: &str = "module.exports.main = (a) => { console.log('stub built ' + JSON.stringify(a)); };\n";
const STUB_THROWS: &str = "module.exports.main = () => { throw new Error('stub refused'); };\n";
const STUB_EXIT_CODE: &str = "module.exports.main = () => { console.error('stub sets 2'); process.exitCode = 2; };\n";

/// One case: the same starting home for both, then both runs, then every difference named.
fn compare(label: &str, oracle: &Path, exe: &Path, setup: &dyn Fn(&Path), env: &[(&str, &str)]) -> Option<String> {
    let base = scratch(label);
    let (a, b) = (base.join("node"), base.join("rust"));
    fs::create_dir_all(&a).unwrap();
    setup(&a);
    copy_tree(&a, &b);
    let mut n = Command::new("node");
    n.arg(oracle).arg("--verbose");
    let node = spawn(n, &a, env);
    let mut r = Command::new(exe);
    r.args(["sync", "--verbose", "--then-node"]).arg(b.join(".claude").join("subagents").join("build.js"));
    let rust = spawn(r, &b, env);
    let mut diffs = Vec::new();
    if node.code != rust.code {
        diffs.push(format!("code node={} rust={}", node.code, rust.code));
    }
    if node.out != rust.out {
        diffs.push(format!("stdout\n  node: {:?}\n  rust: {:?}", node.out, rust.out));
    }
    if node.err != rust.err {
        diffs.push(format!("stderr\n  node: {:?}\n  rust: {:?}", node.err, rust.err));
    }
    let (ta, tb) = (tree(&a), tree(&b));
    if ta != tb {
        let names = |t: &[(String, Vec<u8>)]| t.iter().map(|(n, _)| n.clone()).collect::<Vec<_>>();
        if names(&ta) != names(&tb) {
            diffs.push(format!("files\n  node: {:?}\n  rust: {:?}", names(&ta), names(&tb)));
        }
        for ((na, ca), (_, cb)) in ta.iter().zip(&tb) {
            if ca != cb {
                diffs.push(format!("content of {na}\n  node: {:?}\n  rust: {:?}", String::from_utf8_lossy(ca), String::from_utf8_lossy(cb)));
            }
        }
    }
    if diffs.is_empty() {
        let _ = fs::remove_dir_all(&base);
        None
    } else {
        Some(format!("[{label}] {}", diffs.join("\n")))
    }
}

fn put(home: &Path, rel: &str, text: &str) {
    let p = home.join(rel);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, text).unwrap();
}

fn stub(home: &Path, text: &str) {
    put(home, ".claude/subagents/build.js", text);
}

#[test]
fn the_real_configuration_gives_identical_files_and_lines() {
    let (Some(oracle), Some(real)) = (oracle(), real_home()) else {
        eprintln!("SKIPPED: no oracle sync script on this machine");
        return;
    };
    let root = scratch("bin-real");
    let exe = install(&root);
    let setup = |home: &Path| {
        for rel in [".mcp.json", ".claude.json", ".codex/config.toml", ".claude/CLAUDE.md"] {
            if real.join(rel).is_file() {
                fs::create_dir_all(home.join(rel).parent().unwrap()).unwrap();
                fs::copy(real.join(rel), home.join(rel)).unwrap();
            }
        }
        if real.join(".claude/commands").is_dir() {
            copy_tree(&real.join(".claude/commands"), &home.join(".claude/commands"));
        }
        stub(home, STUB_OK);
    };
    let failures: Vec<String> = compare("real", &oracle, &exe, &setup, &[]).into_iter().collect();
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

#[test]
fn edge_cases_give_identical_files_and_lines() {
    let Some(oracle) = oracle() else {
        eprintln!("SKIPPED: no oracle sync script on this machine");
        return;
    };
    let root = scratch("bin-edge");
    let exe = install(&root);
    let start = "# MCP_SYNC_START — généré par sync-mcps.js, NE PAS ÉDITER";
    let end = "# MCP_SYNC_END";
    let marked = format!("model = \"m\"\n\n{start}\nold\n{end}\n\n[after]\nk = 1\n\n{end}\n");
    type Setup = Box<dyn Fn(&Path)>;
    let cases: Vec<(&str, Setup, Vec<(&str, &str)>)> = vec![
        ("empty-home", Box::new(|h: &Path| stub(h, STUB_OK)), vec![]),
        ("no-codex-file", Box::new(|h: &Path| {
            put(h, ".mcp.json", r#"{"mcpServers":{"a":{"command":"x"}}}"#);
            stub(h, STUB_OK);
        }), vec![]),
        ("codex-file-is-a-folder", Box::new(|h: &Path| {
            fs::create_dir_all(h.join(".codex/config.toml")).unwrap();
            stub(h, STUB_OK);
        }), vec![]),
        ("marked-block-and-quirks", Box::new({
            let marked = marked.clone();
            move |h: &Path| {
                put(h, ".codex/config.toml", &marked);
                put(h, ".mcp.json", r#"{"mcpServers":{"x$&y":{"command":"c:\\a\"b","args":["1",null,2],"env":{"K\"":"v\\","Z":3}},"h":{"type":"http","url":"http://127.0.0.1:47800/mcp/h","headers":{"Authorization":"Bearer ${TOK}","X-K":"${TOK}-${NOPE}"}},"h-2":{"url":"http://127.0.0.1:47800/mcp/h-2"},"solo":{"url":"http://127.0.0.1:47800/mcp/solo-3"},"10":{"command":"ten"},"2":{"command":"two"},"é":{"command":"accent","args":[]}}}"#);
                put(h, ".claude.json", r#"{"projects":{},"mcpServers":{"toString":{"command":"proto"},"h":{"command":"never"},"z":{"command":"x$&y-dup","args":["a"]},"z2":{"command":"x$&y-dup","args":["a","b"]}}}"#);
                put(h, ".claude/commands/one.md", "---\nname: one\n---\n");
                put(h, ".claude/commands/two.MD", "upper");
                put(h, ".claude/commands/x.sync-conflict-1.md", "c");
                put(h, ".claude/commands/sub.md/inner.md", "dir");
                put(h, ".claude/CLAUDE.md", "\u{feff}use .claude/a and .Claude/b and .claude/\n");
                stub(h, STUB_THROWS);
            }
        }), vec![("TOK", "secret-$&")]),
        ("manual-duplicate-key", Box::new(|h: &Path| {
            put(h, ".codex/config.toml", "[mcp_servers.a]\ncommand = \"manual\"\n[mcp_servers.b]\n[mcp_servers.b]\n");
            put(h, ".mcp.json", r#"{"mcpServers":{"a":{"command":"x"}}}"#);
            stub(h, STUB_OK);
        }), vec![]),
        ("null-server", Box::new(|h: &Path| {
            put(h, ".codex/config.toml", "");
            put(h, ".mcp.json", r#"{"mcpServers":{"a":null}}"#);
            stub(h, STUB_OK);
        }), vec![]),
        ("bom-and-broken-sources", Box::new(|h: &Path| {
            put(h, ".codex/config.toml", "a = 1 \n\n\t");
            put(h, ".mcp.json", "\u{feff}{\"mcpServers\":{\"a\":{\"command\":\"x\"}}}");
            put(h, ".claude.json", "{\"mcpServers\":");
            stub(h, STUB_EXIT_CODE);
        }), vec![]),
        ("sources-without-servers", Box::new(move |h: &Path| {
            put(h, ".codex/config.toml", &format!("{start}{end}"));
            put(h, ".mcp.json", "null");
            put(h, ".claude.json", r#"{"mcpServers":["arr"]}"#);
            stub(h, STUB_OK);
        }), vec![]),
        ("missing-builder", Box::new(|h: &Path| {
            put(h, ".codex/config.toml", "");
        }), vec![]),
    ];
    let mut failures = Vec::new();
    for (label, setup, env) in &cases {
        if let Some(f) = compare(label, &oracle, &exe, setup.as_ref(), env) {
            failures.push(f);
        }
    }
    assert!(failures.is_empty(), "{} of {} cases differ:\n{}", failures.len(), cases.len(), failures.join("\n\n"));
}
