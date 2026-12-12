//! The I/O shell of `switchboard sync` (twin of the Node sync script, which stays the oracle): reads the two
//! Claude Code configurations under the home folder, rewrites the generated block of the Codex configuration,
//! writes the Antigravity configuration, copies the command files as skills, copies the rules file for the
//! other harnesses, then (when asked by `--then-node <script>`) runs a Node module's `main([])`.
//! Every decision lives in `switchboard-sync` (pure); every path and every printed line lives in
//! `sync-texts.json` at the repository root.
//! WARNING: the ORDER of the steps is part of the contract (the oracle writes the Codex file BEFORE it judges its
//! duplicate keys, and stops there with code 1): never reorder them. A file it cannot read or write is FATAL
//! (`Erreur fatale`, code 1), like the oracle; the two source configurations are the only reads that fail soft.
#![forbid(unsafe_code)]

use std::fs;
use std::io::{self, Write};
use std::path::Path;
use std::process::Command;
use switchboard_js::{Obj, Value, get, parse, stringify, to_string};
use switchboard_sync::{dirname, duplicate_keys, fill, generate_block, join_path, load_servers, place_block, render_antigravity, servers_of, skill_name};

/// The data file, beside `release/` (the binary's folder) at the repository root.
pub const DATA_FILE: &str = "sync-texts.json";

/// What one run printed and its exit code (the shell writes them; the tests read them).
#[derive(Debug, Default, PartialEq)]
pub struct Outcome {
    pub out: String,
    pub err: String,
    pub code: i32,
}

/// The data file read as text (`Err` = the message to print).
pub struct Data(Value);

impl Data {
    pub fn parse(text: &str) -> Result<Data, String> {
        match parse(text) {
            Ok(v @ Value::Object(_)) => Ok(Data(v)),
            _ => Err(format!("{DATA_FILE}: not a JSON object")),
        }
    }

    fn text(&self, key: &str) -> Result<String, String> {
        match get(&self.0, key) {
            Value::String(s) => Ok(s),
            _ => Err(format!("{DATA_FILE}: \"{key}\" is missing or not a string")),
        }
    }

    fn message(&self, key: &str) -> Result<String, String> {
        match get(&get(&self.0, "texts"), key) {
            Value::String(s) => Ok(s),
            _ => Err(format!("{DATA_FILE}: texts.\"{key}\" is missing or not a string")),
        }
    }

    fn list(&self, key: &str) -> Result<Vec<String>, String> {
        match get(&self.0, key) {
            Value::Array(items) if items.iter().all(|x| matches!(x, Value::String(_))) => Ok(items.iter().map(to_string).collect()),
            _ => Err(format!("{DATA_FILE}: \"{key}\" is missing or not a list of strings")),
        }
    }
}

/// Where the run happens: the home folder as the oracle computes it, the OS's path rules, the environment
/// (for `${VAR}` in Antigravity headers), whether the output is a terminal, and the Node runner.
pub struct World<'a> {
    pub home: String,
    pub windows: bool,
    pub env: &'a dyn Fn(&str) -> Option<String>,
    pub tty: bool,
    /// Runs `main([])` of a Node module, given what the run printed so far (the real runner prints it first,
    /// so the lines keep the oracle's order); `Err` = it could not even start (the message to print).
    pub node: &'a mut dyn FnMut(&str, &str, &Outcome) -> Result<i32, String>,
}

/// `process.env.USERPROFILE || process.env.HOME`, `"undefined"` when neither is set (the oracle then works in a
/// folder named `undefined`, relative to the current one: kept, never "fixed" silently).
pub fn home_of(env: &dyn Fn(&str) -> Option<String>) -> String {
    env("USERPROFILE").filter(|v| !v.is_empty()).or_else(|| env("HOME").filter(|v| !v.is_empty())).unwrap_or_else(|| "undefined".into())
}

/// Node's error text for a failed file call (`<CODE>: <description>, <syscall> '<path>'`), for the errors a
/// configuration can meet; another error keeps the OS's text (declared: never seen on the real files).
/// On Windows Node names the path NORMALIZED (`\\` separators, `.` and `..` resolved), measured by the
/// differential; elsewhere as given.
pub fn node_error(e: &io::Error, syscall: &str, path: &str) -> String {
    let normalized = if cfg!(windows) { join_path(&[path], true) } else { path.to_string() };
    let path = normalized.as_str();
    let what = match e.kind() {
        io::ErrorKind::NotFound => "ENOENT: no such file or directory",
        io::ErrorKind::PermissionDenied => "EPERM: operation not permitted",
        io::ErrorKind::AlreadyExists => "EEXIST: file already exists",
        io::ErrorKind::IsADirectory => "EISDIR: illegal operation on a directory",
        io::ErrorKind::NotADirectory => "ENOTDIR: not a directory",
        _ => return format!("{e}, {syscall} '{path}'"),
    };
    format!("{what}, {syscall} '{path}'")
}

fn read_text(path: &str) -> Result<String, String> {
    if Path::new(path).is_dir() {
        return Err("EISDIR: illegal operation on a directory, read".into());
    }
    fs::read(path).map(|b| String::from_utf8_lossy(&b).into_owned()).map_err(|e| node_error(&e, "open", path))
}

fn write_text(path: &str, text: &str) -> Result<(), String> {
    if Path::new(path).is_dir() {
        return Err(format!("EISDIR: illegal operation on a directory, open '{path}'"));
    }
    fs::write(path, text).map_err(|e| node_error(&e, "open", path))
}

fn mkdir_all(path: &str) -> Result<(), String> {
    fs::create_dir_all(path).map_err(|e| node_error(&e, "mkdir", path))
}

/// One source configuration's servers; ANY failure (absent, unreadable, not JSON, null) reads as none.
fn source_servers(path: &str) -> Value {
    fs::read(path)
        .ok()
        .and_then(|b| parse(&String::from_utf8_lossy(&b)).ok())
        .and_then(|v| servers_of(&v).ok())
        .unwrap_or_else(|| Value::Object(Obj::new()))
}

fn ok(outcome: &mut Outcome, world: &World, verbose: bool, line: String) {
    if world.tty || verbose {
        outcome.out.push_str(&line);
        outcome.out.push('\n');
    }
}

/// The steps, in the oracle's order; `Err` = the fatal message (`Erreur fatale`).
fn steps(data: &Data, world: &mut World, verbose: bool, then_node: Option<&str>, o: &mut Outcome) -> Result<(), String> {
    let home = world.home.clone();
    let at = |rel: &str| format!("{home}/{rel}");
    let joined = |key: &str| -> Result<String, String> {
        let mut parts = vec![home.clone()];
        parts.extend(data.list(key)?);
        Ok(join_path(&parts.iter().map(String::as_str).collect::<Vec<_>>(), world.windows))
    };
    let (mark_start, mark_end) = (data.text("mark_start")?, data.text("mark_end")?);

    // 1. Servers of both configurations, duplicates told as they are skipped.
    let sources = data.list("sources")?;
    let (first, second) = match sources.as_slice() {
        [a, b] => (source_servers(&at(a)), source_servers(&at(b))),
        _ => return Err(format!("{DATA_FILE}: \"sources\" must name two files")),
    };
    let loaded = load_servers(&first, &second)?;
    let duplicate = data.message("duplicate")?;
    for (name, alias) in &loaded.duplicates {
        o.err.push_str(&fill(&duplicate, &[("name", name), ("alias", alias)]));
    }
    let block = generate_block(&loaded.servers, &mark_start, &mark_end)?;
    let count = loaded.servers.len().to_string();

    // 2. The Codex block, written BEFORE its keys are judged.
    let codex = at(&data.text("codex_config")?);
    let toml = place_block(&read_text(&codex)?, &block, &mark_start, &mark_end)?;
    write_text(&codex, &toml)?;
    let dupes = duplicate_keys(&toml);
    if !dupes.is_empty() {
        o.err.push_str(&fill(&data.message("duplicate_keys")?, &[("file", &codex), ("keys", &dupes.join(", "))]));
        o.err.push('\n');
        o.code = 1;
        return Ok(());
    }
    let synced = data.message("servers_synced")?;
    ok(o, world, verbose, fill(&synced, &[("count", &count), ("file", &codex)]));

    // 3. Antigravity.
    let antigravity = joined("antigravity_config")?;
    mkdir_all(&dirname(&antigravity, world.windows))?;
    let rendered = render_antigravity(&loaded.servers, world.env)?;
    write_text(&antigravity, &stringify(&rendered, 2).unwrap_or_default())?;
    ok(o, world, verbose, fill(&synced, &[("count", &count), ("file", &antigravity)]));

    // 4. Skills: every command file, copied raw into `<root>/<name>/SKILL.md` for both harnesses.
    let commands = at(&data.text("commands")?);
    if Path::new(&commands).exists() {
        let roots = [at(&data.text("codex_skills")?), joined("antigravity_skills")?];
        let skill_file = data.text("skill_file")?;
        for root in &roots {
            mkdir_all(root)?;
        }
        let mut copied = 0usize;
        for entry in fs::read_dir(&commands).map_err(|e| node_error(&e, "scandir", &commands))? {
            let entry = entry.map_err(|e| node_error(&e, "scandir", &commands))?;
            let file_name = entry.file_name().to_string_lossy().into_owned();
            let is_file = entry.file_type().is_ok_and(|t| t.is_file());
            let Some(name) = skill_name(&file_name, is_file) else { continue };
            let src = join_path(&[&commands, &file_name], world.windows);
            for root in &roots {
                let dir = join_path(&[root, name], world.windows);
                mkdir_all(&dir)?;
                let dst = join_path(&[&dir, &skill_file], world.windows);
                fs::copy(&src, &dst).map_err(|e| format!("{} -> '{dst}'", node_error(&e, "copyfile", &src)))?;
            }
            copied += 1;
        }
        let line = data.message("skills_synced")?;
        for root in &roots {
            ok(o, world, verbose, fill(&line, &[("count", &copied.to_string()), ("dir", root)]));
        }
    }

    // 5. The rules file, its folder name rewritten for the other harnesses.
    let rules = at(&data.text("rules")?);
    if Path::new(&rules).exists() {
        let content = read_text(&rules)?.replace(&data.text("rules_from")?, &data.text("rules_to")?);
        for copy in data.list("rules_copies")? {
            write_text(&at(&copy), &content)?;
        }
        ok(o, world, verbose, data.message("rules_synced")?);
    }

    // 6. The Node module asked for (its failure is told, never fatal: the sync above stands).
    if let Some(script) = then_node {
        let prefix = data.message("then_failed")?;
        match (world.node)(script, &prefix, o) {
            Ok(code) => o.code = code,
            Err(message) => {
                o.err.push_str(&prefix);
                o.err.push_str(&message);
                o.err.push('\n');
            }
        }
    }
    Ok(())
}

/// One run: `args` after the subcommand (`--verbose`, `--then-node <script>`).
pub fn run_with(data_text: Result<String, String>, world: &mut World, args: &[String]) -> Outcome {
    let mut o = Outcome::default();
    let verbose = args.iter().any(|a| a == "--verbose");
    let then_node = args.iter().position(|a| a == "--then-node").and_then(|i| args.get(i + 1)).map(String::as_str);
    let data = match data_text.and_then(|t| Data::parse(&t)) {
        Ok(d) => d,
        Err(message) => {
            o.err = format!("switchboard sync: {message}\n");
            o.code = 1;
            return o;
        }
    };
    if let Err(message) = steps(&data, world, verbose, then_node, &mut o) {
        let fatal = data.message("fatal").unwrap_or_else(|_| "{message}".into());
        o.err.push_str(&fill(&fatal, &[("message", &message)]));
        o.err.push('\n');
        o.code = 1;
    }
    o
}

/// The Node program that loads a module and calls its `main([])`, printing `<prefix><message>` if it throws,
/// exactly as the oracle did in its own process.
pub const NODE_MAIN: &str = "const [p,pre]=process.argv.slice(1);try{require(p).main([])}catch(e){console.error(pre+e.message)}";

/// Runs [`NODE_MAIN`] with the streams inherited; its exit code is the run's.
pub fn run_node(script: &str, prefix: &str) -> Result<i32, String> {
    io::stdout().flush().ok();
    io::stderr().flush().ok();
    Command::new("node").args(["-e", NODE_MAIN, script, prefix]).status().map(|s| s.code().unwrap_or(1)).map_err(|e| format!("node: {e}"))
}

/// The real run: data from the repository root, the real environment, the real Node.
pub fn run(args: &[String], repo_root: &Path) -> i32 {
    use std::io::IsTerminal;
    let env = |k: &str| std::env::var(k).ok();
    let data_path = repo_root.join(DATA_FILE);
    let data = fs::read_to_string(&data_path).map_err(|e| format!("{}: {e}", data_path.display()));
    let printed = std::cell::Cell::new((0usize, 0usize));
    let mut node = |script: &str, prefix: &str, so_far: &Outcome| {
        print!("{}", so_far.out);
        eprint!("{}", so_far.err);
        printed.set((so_far.out.len(), so_far.err.len()));
        run_node(script, prefix)
    };
    let mut world = World { home: home_of(&env), windows: cfg!(windows), env: &env, tty: io::stdout().is_terminal(), node: &mut node };
    let o = run_with(data, &mut world, args);
    // What Node's run did not already print (everything, when it did not run), in the oracle's order.
    let (out_done, err_done) = printed.get();
    print!("{}", &o.out[out_done..]);
    eprint!("{}", &o.err[err_done..]);
    io::stdout().flush().ok();
    o.code
}

#[cfg(test)]
mod tests;
