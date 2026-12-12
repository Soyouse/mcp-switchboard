//! The sync's PURE decisions (Rust twin of the Node script it replaces, which stays the oracle): which servers
//! the two Claude Code configurations declare once merged and deduplicated, how each one reads as a Codex TOML
//! table and as an Antigravity JSON entry, where the generated block goes in the Codex file, and which table keys
//! appear twice (Codex refuses to start on a duplicate key, silently for the user).
//! WARNING: every output is compared BYTE FOR BYTE with the oracle's on real configurations: never reorder a key,
//! never change a separator, never "fix" a quirk here without the oracle changing first. The quirks kept on
//! purpose are named where they live.
#![forbid(unsafe_code)]

use switchboard_js::{OBJECT_PROTO, Obj, Value, is_line_terminator, key_count, member, object, own_entries, substitution, to_string, trim_end, truthy};

/// `{key}` holes of a data text filled in ONE pass (an inserted value is never re-read); an unknown hole stays.
pub fn fill(template: &str, values: &[(&str, &str)]) -> String {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        match after.find('}').and_then(|close| values.iter().find(|(k, _)| *k == &after[..close]).map(|(_, v)| (close, v))) {
            Some((close, v)) => {
                out.push_str(v);
                rest = &after[close + 1..];
            }
            None => {
                out.push('{');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// `config.mcpServers || {}` (a null config throws: the shell turns any failure into `{}`).
pub fn servers_of(config: &Value) -> Result<Value, String> {
    let s = member(config, "mcpServers")?;
    Ok(if truthy(&s) { s } else { Value::Object(Obj::new()) })
}

/// The merged, deduplicated servers and the duplicates skipped (`(name, first name with the same key)`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Loaded {
    pub servers: Obj,
    pub duplicates: Vec<(String, String)>,
}

/// `/^(.*\/mcp\/[^/]+)-\d+$/.exec(url)[1]`: the address of the switchboard entry `<base>/mcp/<name>` that
/// `<base>/mcp/<name>-N` is an alias of. `.` never crosses a line terminator; `\d` is ASCII.
pub fn alias_base(url: &str) -> Option<&str> {
    let slash = url.rfind('/')?;
    let head = &url[..=slash];
    let x = head.strip_suffix("/mcp/")?;
    if x.chars().any(is_line_terminator) {
        return None;
    }
    let tail = &url[slash + 1..];
    let dash = tail.rfind('-')?;
    let digits = &tail[dash + 1..];
    if dash == 0 || digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    Some(&url[..slash + 1 + dash])
}

/// `loadServers(mcpJson, claudeJson)` on the two `mcpServers` values: `.mcp.json` first (it wins a name), then
/// `.claude.json` for the names still free; one server per key (`http|<url or alias base>` or
/// `<command>|<args[0]>`). `Err` is the TypeError V8 throws on a null server.
/// Kept from the oracle: a name `.claude.json` brings is skipped when `merged[name]` is truthy, which includes
/// every `Object.prototype` name (`toString`, `constructor`...). A server named `__proto__` is dropped (declared:
/// V8 would set the prototype of the merged object instead of adding a server).
pub fn load_servers(mcp_servers: &Value, claude_servers: &Value) -> Result<Loaded, String> {
    let mut merged = Obj::new();
    for (k, v) in own_entries(mcp_servers) {
        if k != "__proto__" {
            merged.insert(k, v);
        }
    }
    for (k, v) in own_entries(claude_servers) {
        let taken = match merged.get(&k) {
            Some(own) => truthy(own),
            None => OBJECT_PROTO.contains(&k.as_str()),
        };
        if !taken {
            merged.insert(k, v);
        }
    }
    let mut urls = Vec::new();
    for (_, c) in merged.iter() {
        let u = member(c, "url")?;
        if truthy(&u) {
            urls.push(u);
        }
    }
    let mut seen: Vec<(String, String)> = Vec::new();
    let mut out = Loaded::default();
    for (name, cfg) in merged.iter() {
        let url = member(cfg, "url")?;
        let key = if truthy(&url) {
            let text = to_string(&url);
            let base = alias_base(&text).filter(|b| urls.iter().any(|u| matches!(u, Value::String(s) if s == b)));
            format!("http|{}", base.unwrap_or(&text))
        } else {
            let args = member(cfg, "args")?;
            let list = if truthy(&args) { args } else { Value::Array(Vec::new()) };
            let first = member(&list, "0")?;
            let first = if truthy(&first) { to_string(&first) } else { String::new() };
            format!("{}|{}", to_string(&member(cfg, "command")?), first)
        };
        if let Some((_, first)) = seen.iter().find(|(k, _)| *k == key) {
            out.duplicates.push((name.clone(), first.clone()));
            continue;
        }
        seen.push((key, name.clone()));
        out.servers.insert(name.clone(), cfg.clone());
    }
    Ok(out)
}

/// `tomlEscape(s)`: `\` then `"` escaped, nothing else (kept from the oracle: a newline stays raw).
pub fn toml_escape(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

/// `/^Bearer \$\{([A-Za-z_][A-Za-z0-9_]*)\}$/.exec(text)[1]`.
pub fn bearer_var(text: &str) -> Option<&str> {
    let name = text.strip_prefix("Bearer ${")?.strip_suffix('}')?;
    let mut chars = name.chars();
    let first = chars.next()?;
    (first.is_ascii_alphabetic() || first == '_').then_some(())?;
    chars.all(|c| c.is_ascii_alphanumeric() || c == '_').then_some(name)
}

/// `{ ...v }` as an object.
fn spread(v: &Value) -> Obj {
    let mut o = Obj::new();
    for (k, x) in own_entries(v) {
        o.insert(k, x);
    }
    o
}

/// `renderServer(name, cfg)`: one Codex table. An `Authorization: Bearer ${VAR}` header becomes
/// `bearer_token_env_var = "VAR"` (Codex expands no header; it reads that variable when it connects).
pub fn render_server(name: &str, cfg: &Value) -> Result<String, String> {
    let mut lines = vec![format!("[mcp_servers.{name}]")];
    let url = member(cfg, "url")?;
    if truthy(&url) {
        lines.push(format!("url = \"{}\"", toml_escape(&to_string(&url))));
        let given = member(cfg, "headers")?;
        let mut headers = if truthy(&given) { spread(&given) } else { Obj::new() };
        let auth = headers.get("Authorization").cloned().unwrap_or(Value::Undefined);
        let auth = if truthy(&auth) { to_string(&auth) } else { String::new() };
        if let Some(var) = bearer_var(&auth) {
            lines.push(format!("bearer_token_env_var = \"{var}\""));
            headers.remove("Authorization");
        }
        if !headers.is_empty() {
            let pairs: Vec<String> = headers.iter().map(|(k, v)| format!("\"{}\" = \"{}\"", toml_escape(k), toml_escape(&to_string(v)))).collect();
            lines.push(format!("http_headers = {{ {} }}", pairs.join(", ")));
        }
    } else {
        let command = member(cfg, "command")?;
        if truthy(&command) {
            lines.push(format!("command = \"{}\"", toml_escape(&to_string(&command))));
        }
        if let Value::Array(args) = member(cfg, "args")? {
            if !args.is_empty() {
                let items: Vec<String> = args.iter().map(|a| format!("\"{}\"", toml_escape(&to_string(a)))).collect();
                lines.push(format!("args = [{}]", items.join(", ")));
            }
        }
        let env = member(cfg, "env")?;
        if truthy(&env) && key_count(&env) > 0 {
            let pairs: Vec<String> = own_entries(&env).iter().map(|(k, v)| format!("{k} = \"{}\"", toml_escape(&to_string(v)))).collect();
            lines.push(format!("env = {{ {} }}", pairs.join(", ")));
        }
    }
    Ok(lines.join("\n"))
}

/// `generateBlock(servers)`: the markers and every table, separated by an empty line.
pub fn generate_block(servers: &Obj, mark_start: &str, mark_end: &str) -> Result<String, String> {
    let mut parts = vec![mark_start.to_string()];
    for (name, cfg) in servers.iter() {
        parts.push(render_server(name, cfg)?);
    }
    parts.push(mark_end.to_string());
    Ok(parts.join("\n\n"))
}

/// `String(v).replace(/\$\{([A-Za-z_][A-Za-z0-9_]*)\}/g, ...)`: each `${VAR}` set in `env` is replaced by its
/// value, an unset one stays as written (the server will then refuse, by name).
pub fn expand(text: &str, env: &dyn Fn(&str) -> Option<String>) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find("${") {
        out.push_str(&rest[..at]);
        let after = &rest[at + 2..];
        let ident_len = after.char_indices().find(|(i, c)| !(c.is_ascii_alphanumeric() || *c == '_') || (*i == 0 && c.is_ascii_digit())).map_or(after.len(), |(i, _)| i);
        let ident = &after[..ident_len];
        if !ident.is_empty() && after[ident_len..].starts_with('}') {
            match env(ident) {
                Some(v) => out.push_str(&v),
                None => out.push_str(&rest[at..at + 2 + ident_len + 1]),
            }
            rest = &after[ident_len + 1..];
        } else {
            out.push('$');
            rest = &rest[at + 1..];
        }
    }
    out.push_str(rest);
    out
}

/// `renderAntigravity(servers, env)`: remote = `{serverUrl, headers}` (Antigravity supports neither `url` nor
/// `type`), headers' `${VAR}` expanded HERE (Antigravity does not); local = `{command, args, env}`.
pub fn render_antigravity(servers: &Obj, env: &dyn Fn(&str) -> Option<String>) -> Result<Value, String> {
    let mut out = Obj::new();
    for (name, cfg) in servers.iter() {
        let url = member(cfg, "url")?;
        let mut entry = Obj::new();
        if truthy(&url) {
            entry.insert("serverUrl".into(), url);
            let headers = member(cfg, "headers")?;
            if truthy(&headers) && key_count(&headers) > 0 {
                let mut h = Obj::new();
                for (k, v) in own_entries(&headers) {
                    h.insert(k, Value::String(expand(&to_string(&v), env)));
                }
                entry.insert("headers".into(), Value::Object(h));
            }
        } else {
            entry.insert("command".into(), member(cfg, "command")?);
            let args = member(cfg, "args")?;
            if matches!(&args, Value::Array(items) if !items.is_empty()) {
                entry.insert("args".into(), args);
            }
            let env_v = member(cfg, "env")?;
            if truthy(&env_v) && key_count(&env_v) > 0 {
                entry.insert("env".into(), Value::Object(spread(&env_v)));
            }
        }
        out.insert(name.clone(), Value::Object(entry));
    }
    Ok(object(vec![("mcpServers", Value::Object(out))]))
}

/// One element of a marker used as a REGULAR EXPRESSION by the oracle (`new RegExp(MARK_START + ...)`): a literal
/// character, or `.` (any UTF-16 unit but a line terminator).
#[derive(Clone, Copy, Debug, PartialEq)]
enum Atom {
    Lit(char),
    Any,
}

/// The marker as the oracle's regular expression reads it. `Err` names a metacharacter this twin does not model:
/// the markers are data, and a marker that would need a real regular expression engine is refused, never guessed.
fn atoms(marker: &str) -> Result<Vec<Atom>, String> {
    marker
        .chars()
        .map(|c| match c {
            '.' => Ok(Atom::Any),
            '\\' | '^' | '$' | '*' | '+' | '?' | '(' | ')' | '[' | ']' | '{' | '}' | '|' => Err(format!("marker {marker:?}: the regular-expression character {c:?} is not supported")),
            c => Ok(Atom::Lit(c)),
        })
        .collect()
}

fn matches_at(text: &[char], at: usize, pattern: &[Atom]) -> bool {
    text.len() >= at + pattern.len()
        && pattern.iter().zip(&text[at..]).all(|(a, c)| match a {
            Atom::Lit(l) => l == c,
            Atom::Any => !is_line_terminator(*c) && c.len_utf16() == 1,
        })
}

/// `toml.replace(/<start>[\s\S]*?<end>/m, block)` or, without a match, `toml.trimEnd() + '\n\n' + block + '\n'`.
/// Kept from the oracle: `block` is a REPLACEMENT string, so its `$$`, `$&`, `` $` `` and `$'` are patterns.
pub fn place_block(toml: &str, block: &str, mark_start: &str, mark_end: &str) -> Result<String, String> {
    let (start, end) = (atoms(mark_start)?, atoms(mark_end)?);
    let text: Vec<char> = toml.chars().collect();
    let found = (0..text.len()).find(|&s| matches_at(&text, s, &start)).and_then(|s| (s + start.len()..text.len()).find(|&e| matches_at(&text, e, &end)).map(|e| (s, e + end.len())));
    Ok(match found {
        Some((s, e)) => {
            let before: String = text[..s].iter().collect();
            let matched: String = text[s..e].iter().collect();
            let after: String = text[e..].iter().collect();
            format!("{before}{}{after}", substitution(block, &matched, &before, &after))
        }
        None => format!("{}\n\n{block}\n", trim_end(toml)),
    })
}

/// The table headers `/^\[mcp_servers\.([A-Za-z0-9_-]+)\]/gm` finds more than once, each once, in the order of
/// their second appearance (`[...new Set(dupes)]`).
pub fn duplicate_keys(toml: &str) -> Vec<String> {
    let mut keys: Vec<&str> = Vec::new();
    let mut line_start = true;
    for (i, c) in toml.char_indices() {
        if line_start {
            if let Some(rest) = toml[i..].strip_prefix("[mcp_servers.") {
                let n = rest.bytes().take_while(|b| b.is_ascii_alphanumeric() || *b == b'_' || *b == b'-').count();
                if n > 0 && rest[n..].starts_with(']') {
                    keys.push(&toml[i..i + "[mcp_servers.".len() + n + 1]);
                }
            }
        }
        line_start = is_line_terminator(c);
    }
    let mut dupes: Vec<String> = Vec::new();
    for (i, k) in keys.iter().enumerate() {
        if keys[..i].contains(k) && !dupes.iter().any(|d| d == k) {
            dupes.push((*k).to_string());
        }
    }
    dupes
}

/// A skill copied from the commands folder: a regular `.md` file whose name does not carry `sync-conflict`;
/// returns the skill's name (the file name without its final `.md`).
pub fn skill_name(file_name: &str, is_file: bool) -> Option<&str> {
    if !is_file || file_name.contains("sync-conflict") {
        return None;
    }
    file_name.strip_suffix(".md")
}

/// Node's `path.join(...)` for the OS: separators unified, empty and `.` segments dropped, `..` resolved.
pub fn join_path(parts: &[&str], windows: bool) -> String {
    let sep = if windows { '\\' } else { '/' };
    let joined = parts.iter().filter(|p| !p.is_empty()).copied().collect::<Vec<_>>().join(if windows { "\\" } else { "/" });
    if joined.is_empty() {
        return ".".into();
    }
    let unified: String = if windows { joined.replace('/', "\\") } else { joined };
    let is_sep = |c: char| c == sep;
    let (prefix, body) = if windows {
        let b = unified.as_bytes();
        if b.len() >= 2 && b[1] == b':' && b[0].is_ascii_alphabetic() {
            let rooted = unified[2..].starts_with('\\');
            (format!("{}{}", &unified[..2], if rooted { "\\" } else { "" }), unified[2..].trim_start_matches('\\').to_string())
        } else if unified.starts_with("\\\\") {
            ("\\\\".to_string(), unified.trim_start_matches('\\').to_string())
        } else if unified.starts_with('\\') {
            ("\\".to_string(), unified.trim_start_matches('\\').to_string())
        } else {
            (String::new(), unified)
        }
    } else if unified.starts_with('/') {
        ("/".to_string(), unified.trim_start_matches('/').to_string())
    } else {
        (String::new(), unified)
    };
    let rooted = prefix.ends_with(sep);
    let mut segs: Vec<&str> = Vec::new();
    for s in body.split(is_sep) {
        match s {
            "" | "." => {}
            ".." => {
                if segs.last().is_some_and(|l| *l != "..") {
                    segs.pop();
                } else if !rooted {
                    segs.push("..");
                }
            }
            s => segs.push(s),
        }
    }
    let trailing = body.ends_with(sep) && !segs.is_empty();
    let mut out = format!("{prefix}{}", segs.join(&sep.to_string()));
    if out.is_empty() {
        out.push('.');
    }
    if trailing {
        out.push(sep);
    }
    out
}

/// `path.dirname(p)` for a path `join_path` produced.
pub fn dirname(p: &str, windows: bool) -> String {
    let sep = if windows { '\\' } else { '/' };
    match p.rfind(sep) {
        Some(0) => sep.to_string(),
        Some(i) if windows && i == 2 && p.as_bytes().get(1) == Some(&b':') => p[..3].to_string(),
        Some(i) => p[..i].to_string(),
        None => ".".into(),
    }
}

#[cfg(test)]
mod tests;
