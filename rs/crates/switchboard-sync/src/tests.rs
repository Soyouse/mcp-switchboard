//! The oracle's 16 cells, one Rust cell each (same names, same inputs; the first cell's path is a neutral one,
//! the oracle's carried a personal folder name), then the cells this twin adds for every quirk it keeps.

use super::*;
use switchboard_js::{parse, stringify};

const START: &str = "# MCP_SYNC_START — généré par sync-mcps.js, NE PAS ÉDITER";
const END: &str = "# MCP_SYNC_END";

fn j(text: &str) -> Value {
    parse(text).expect("json")
}

fn obj(text: &str) -> Obj {
    match j(text) {
        Value::Object(o) => o,
        other => panic!("not an object: {other:?}"),
    }
}

fn no_env(_: &str) -> Option<String> {
    None
}

fn load(mcp: &str, claude: &str) -> Loaded {
    load_servers(&servers_of(&j(mcp)).unwrap(), &servers_of(&j(claude)).unwrap()).unwrap()
}

fn keys(o: &Obj) -> Vec<&str> {
    o.iter().map(|(k, _)| k.as_str()).collect()
}

// 1. TOML escaping
#[test]
fn toml_escape_escapes_quotes_and_backslashes() {
    assert_eq!(toml_escape(r#"D:\dir\"q""#), r#"D:\\dir\\\"q\""#);
}

// 2. Codex tables for stdio servers
#[test]
fn render_server_stdio_with_command_and_args() {
    let toml = render_server("test-stdio", &j(r#"{"command":"node","args":["C:\\path\\to\\mcp.js","--flag"]}"#)).unwrap();
    assert!(toml.contains("[mcp_servers.test-stdio]"));
    assert!(toml.contains("command = \"node\""));
    assert!(toml.contains(r#"args = ["C:\\path\\to\\mcp.js", "--flag"]"#));
    assert!(toml.contains('\n'));
}

#[test]
fn render_server_stdio_with_env() {
    let toml = render_server("test-stdio-env", &j(r#"{"command":"python","env":{"DEBUG":"true","PORT":"8080"}}"#)).unwrap();
    assert!(toml.contains(r#"env = { DEBUG = "true", PORT = "8080" }"#), "{toml}");
}

// 3. Codex tables for HTTP servers
#[test]
fn render_server_http_with_url_and_headers() {
    let toml = render_server("test-http", &j(r#"{"type":"http","url":"https://mcp.domain.net/mcp","headers":{"Authorization":"Bearer my-secret-token","X-Custom":"value"}}"#)).unwrap();
    assert!(toml.contains("[mcp_servers.test-http]"));
    assert!(toml.contains("url = \"https://mcp.domain.net/mcp\""));
    assert!(toml.contains(r#"http_headers = { "Authorization" = "Bearer my-secret-token", "X-Custom" = "value" }"#), "{toml}");
    assert!(!toml.contains("command"));
}

// 4. Merge and deduplication
#[test]
fn load_servers_merges_both_files() {
    let out = load(r#"{"mcpServers":{"server1":{"command":"node","args":["s1.js"]}}}"#, r#"{"mcpServers":{"server2":{"command":"node","args":["s2.js"]}}}"#);
    assert!(out.servers.get("server1").is_some() && out.servers.get("server2").is_some());
}

#[test]
fn load_servers_prefers_mcp_json_on_a_name_conflict() {
    let out = load(r#"{"mcpServers":{"server1":{"command":"node","args":["s1-mcp.js"]}}}"#, r#"{"mcpServers":{"server1":{"command":"node","args":["s1-claude.js"]}}}"#);
    assert_eq!(stringify(out.servers.get("server1").unwrap(), 0).unwrap(), r#"{"command":"node","args":["s1-mcp.js"]}"#);
}

#[test]
fn load_servers_dedupes_same_command_and_first_arg() {
    let out = load(r#"{"mcpServers":{"media-engine":{"command":"node","args":["proxy.js"]}}}"#, r#"{"mcpServers":{"video-engine":{"command":"node","args":["proxy.js"]}}}"#);
    assert_eq!(keys(&out.servers), ["media-engine"]);
    assert_eq!(out.duplicates, [("video-engine".to_string(), "media-engine".to_string())]);
}

#[test]
fn load_servers_dedupes_same_http_url() {
    let out = load(r#"{"mcpServers":{"discord":{"type":"http","url":"https://mcp.domain/mcp"}}}"#, r#"{"mcpServers":{"discord-alias":{"type":"http","url":"https://mcp.domain/mcp"}}}"#);
    assert_eq!(keys(&out.servers), ["discord"]);
}

#[test]
fn generate_block_has_both_markers_and_empty_lines_between_tables() {
    let block = generate_block(&obj(r#"{"s1":{"command":"node","args":["s1.js"]},"s2":{"command":"node","args":["s2.js"]}}"#), START, END).unwrap();
    assert_eq!(block, format!("{START}\n\n[mcp_servers.s1]\ncommand = \"node\"\nargs = [\"s1.js\"]\n\n[mcp_servers.s2]\ncommand = \"node\"\nargs = [\"s2.js\"]\n\n{END}"));
}

/// The oracle's "stderr only without mcpJson" cell: the pure part reports every duplicate; the shell prints them
/// only when it read the files itself (that half is a cell of the shell crate).
#[test]
fn load_servers_reports_duplicates_for_the_caller_to_print() {
    let claude = r#"{"mcpServers":{"video-engine":{"command":"node","args":["proxy.js"]},"media-engine":{"command":"node","args":["proxy.js"]}}}"#;
    let out = load_servers(&Value::Object(Obj::new()), &servers_of(&j(claude)).unwrap()).unwrap();
    assert_eq!(out.duplicates, [("media-engine".to_string(), "video-engine".to_string())]);
}

#[test]
fn antigravity_http_becomes_server_url_and_headers() {
    let out = render_antigravity(&obj(r#"{"api":{"type":"http","url":"http://127.0.0.1:47800/mcp/api","headers":{"Authorization":"Bearer x"}}}"#), &no_env).unwrap();
    assert_eq!(stringify(&out, 0).unwrap(), r#"{"mcpServers":{"api":{"serverUrl":"http://127.0.0.1:47800/mcp/api","headers":{"Authorization":"Bearer x"}}}}"#);
}

#[test]
fn antigravity_http_without_headers_has_no_headers_field() {
    let out = render_antigravity(&obj(r#"{"api":{"type":"http","url":"https://x/mcp"}}"#), &no_env).unwrap();
    assert_eq!(stringify(&out, 0).unwrap(), r#"{"mcpServers":{"api":{"serverUrl":"https://x/mcp"}}}"#);
}

#[test]
fn render_server_bearer_variable_becomes_bearer_token_env_var() {
    let toml = render_server("sb", &j(r#"{"type":"http","url":"http://127.0.0.1:47800/mcp/sb","headers":{"Authorization":"Bearer ${MCP_SWITCHBOARD_TOKEN}"}}"#)).unwrap();
    assert!(toml.contains("bearer_token_env_var = \"MCP_SWITCHBOARD_TOKEN\""));
    assert!(!toml.contains("http_headers"), "{toml}");
}

#[test]
fn antigravity_expands_variables_from_the_environment_and_keeps_unset_ones() {
    let s = obj(r#"{"a":{"type":"http","url":"u","headers":{"Authorization":"Bearer ${TOK}"}}}"#);
    let set = |k: &str| (k == "TOK").then(|| "abc".to_string());
    assert_eq!(stringify(&render_antigravity(&s, &set).unwrap(), 0).unwrap(), r#"{"mcpServers":{"a":{"serverUrl":"u","headers":{"Authorization":"Bearer abc"}}}}"#);
    assert_eq!(stringify(&render_antigravity(&s, &no_env).unwrap(), 0).unwrap(), r#"{"mcpServers":{"a":{"serverUrl":"u","headers":{"Authorization":"Bearer ${TOK}"}}}}"#);
}

#[test]
fn load_servers_numbered_switchboard_address_is_an_alias_of_its_base() {
    let out = load(
        r#"{"mcpServers":{"browser":{"type":"http","url":"http://127.0.0.1:47800/mcp/browser"},"browser-3":{"type":"http","url":"http://127.0.0.1:47800/mcp/browser-3"},"solo":{"type":"http","url":"http://127.0.0.1:47800/mcp/solo-2"}}}"#,
        r#"{"mcpServers":{}}"#,
    );
    assert_eq!(keys(&out.servers), ["browser", "solo"]);
}

#[test]
fn antigravity_stdio_keeps_command_args_env_without_type() {
    let out = render_antigravity(&obj(r#"{"s":{"type":"stdio","command":"node","args":["a.js"],"env":{"K":"v"}},"nu":{"command":"python"}}"#), &no_env).unwrap();
    assert_eq!(stringify(&out, 0).unwrap(), r#"{"mcpServers":{"s":{"command":"node","args":["a.js"],"env":{"K":"v"}},"nu":{"command":"python"}}}"#);
}

// ---- Quirks kept from the oracle, each pinned ----

#[test]
fn a_null_server_throws_like_v8() {
    let err = load_servers(&j(r#"{"a":null}"#), &Value::Object(Obj::new())).unwrap_err();
    assert_eq!(err, "Cannot read properties of null (reading 'url')");
}

#[test]
fn prototype_names_from_claude_json_are_skipped_and_falsy_own_values_are_replaced() {
    let out = load_servers(&j(r#"{"x":0}"#), &j(r#"{"toString":{"command":"a"},"x":{"command":"b"},"y":{"command":"c"}}"#)).unwrap();
    assert_eq!(keys(&out.servers), ["x", "y"]);
    assert_eq!(stringify(out.servers.get("x").unwrap(), 0).unwrap(), r#"{"command":"b"}"#);
}

#[test]
fn servers_of_a_config_without_servers_is_empty_and_null_throws() {
    assert_eq!(servers_of(&j("{}")).unwrap(), Value::Object(Obj::new()));
    assert_eq!(servers_of(&j(r#"{"mcpServers":0}"#)).unwrap(), Value::Object(Obj::new()));
    assert!(servers_of(&Value::Null).is_err());
}

#[test]
fn the_stdio_key_uses_command_and_first_truthy_arg() {
    let out = load_servers(&j(r#"{"a":{"command":"n","args":[""]},"b":{"command":"n"},"c":{"args":["x"]},"d":{"args":["x"],"command":"undefined"}}"#), &Value::Object(Obj::new())).unwrap();
    assert_eq!(keys(&out.servers), ["a", "c"], "a≡b (`n|`), c≡d (`undefined|x`)");
}

#[test]
fn an_alias_is_dropped_only_when_its_base_is_declared() {
    assert_eq!(alias_base("http://h/mcp/browser-3"), Some("http://h/mcp/browser"));
    assert_eq!(alias_base("http://h/mcp/a-b-12"), Some("http://h/mcp/a-b"));
    for no in ["http://h/mcp/-3", "http://h/mcp/b-", "http://h/mcp/b-3x", "http://h/x/b-3", "http://h/mcp/b/c-3", "a\n/mcp/b-1", "http://h/mcp/b-٣"] {
        assert_eq!(alias_base(no), None, "{no:?}");
    }
    assert_eq!(alias_base("/mcp/b-1"), Some("/mcp/b"));
}

#[test]
fn bearer_variable_shapes() {
    assert_eq!(bearer_var("Bearer ${_A1}"), Some("_A1"));
    for no in ["Bearer ${1A}", "Bearer ${}", "Bearer ${A-B}", "bearer ${A}", "Bearer ${A} ", "Bearer $A"] {
        assert_eq!(bearer_var(no), None, "{no:?}");
    }
}

#[test]
fn render_server_layout_details() {
    let toml = render_server("n", &j(r#"{"url":"u\"\\","headers":{"Authorization":"Bearer ${T}","A\"":"b\\"}}"#)).unwrap();
    assert_eq!(toml, "[mcp_servers.n]\nurl = \"u\\\"\\\\\"\nbearer_token_env_var = \"T\"\nhttp_headers = { \"A\\\"\" = \"b\\\\\" }");
    let stdio = render_server("s", &j(r#"{"command":"","args":[],"env":{"K\"":1}}"#)).unwrap();
    assert_eq!(stdio, "[mcp_servers.s]\nenv = { K\" = \"1\" }", "an env KEY is never escaped (oracle quirk)");
    assert_eq!(render_server("e", &j(r#"{"args":"ab","env":{}}"#)).unwrap(), "[mcp_servers.e]");
}

#[test]
fn expand_scans_like_the_global_regular_expression() {
    let env = |k: &str| (k == "A").then(|| "$&".to_string());
    assert_eq!(expand("${A}${B}${}${1}$A${A", &env), "$&${B}${}${1}$A${A");
    assert_eq!(expand("x${A}y${A}", &env), "x$&y$&", "a value is inserted as is");
}

#[test]
fn antigravity_details() {
    let out = render_antigravity(&obj(r#"{"h":{"url":"u","headers":{}},"s":{"args":[],"env":{}},"n":{"command":null,"args":"x"}}"#), &no_env).unwrap();
    assert_eq!(stringify(&out, 0).unwrap(), r#"{"mcpServers":{"h":{"serverUrl":"u"},"s":{},"n":{"command":null}}}"#);
}

#[test]
fn place_block_replaces_the_first_marked_region_lazily() {
    let toml = format!("a\n{START}\nold\n{END}\nmid\n{END}\nz\n");
    assert_eq!(place_block(&toml, "NEW", START, END).unwrap(), format!("a\nNEW\nmid\n{END}\nz\n"));
}

#[test]
fn place_block_appends_after_trimmed_text_when_no_marker() {
    assert_eq!(place_block("a = 1\n\n \u{a0}", "B", START, END).unwrap(), "a = 1\n\nB\n");
    assert_eq!(place_block("", "B", START, END).unwrap(), "\n\nB\n");
}

#[test]
fn place_block_keeps_the_replacement_patterns_and_the_dot_wildcard() {
    let toml = format!("x{}{END}y", START.replace(',', ";"));
    assert_eq!(place_block(&toml, "[$&|$$|$`|$']", "a,b", END).unwrap_or_default(), format!("{}\n\n[$&|$$|$`|$']\n", trim_end(&toml)));
    let marked = format!("p{}{END}q", START.replace('.', ";"));
    assert_eq!(place_block(&marked, "<$`|$'|$$>", START, END).unwrap(), "p<p|q|$>q", "`.` of the marker matches `;`");
    assert!(place_block("", "", "a(b", END).is_err(), "an unmodelled marker is refused, never guessed");
}

#[test]
fn duplicate_keys_reads_table_headers_at_line_starts_only() {
    let toml = "[mcp_servers.a]\n[mcp_servers.b]\n x[mcp_servers.a]\r[mcp_servers.a]\u{2028}[mcp_servers.b]\n[mcp_servers.c.d]\n[mcp_servers.c]\n[mcp_servers.a]";
    assert_eq!(duplicate_keys(toml), ["[mcp_servers.a]", "[mcp_servers.b]"]);
    assert!(duplicate_keys("[mcp_servers.a]\n[mcp_servers.]").is_empty());
}

#[test]
fn skill_names() {
    assert_eq!(skill_name("a.md", true), Some("a"));
    assert_eq!(skill_name("a.md.md", true), Some("a.md"));
    assert_eq!(skill_name("a.md", false), None);
    assert_eq!(skill_name("a.sync-conflict-1.md", true), None);
    assert_eq!(skill_name("a.txt", true), None);
    assert_eq!(skill_name(".md", true), Some(""));
}

#[test]
fn join_path_like_node() {
    assert_eq!(join_path(&["C:/h", ".gemini", "config", "mcp_config.json"], true), "C:\\h\\.gemini\\config\\mcp_config.json");
    assert_eq!(join_path(&["/h", ".gemini", "config"], false), "/h/.gemini/config");
    assert_eq!(join_path(&["a/./b/../c", ""], false), "a/c");
    assert_eq!(join_path(&["undefined", ".gemini"], true), "undefined\\.gemini");
    assert_eq!(join_path(&["", ""], false), ".");
    assert_eq!(dirname("C:\\h\\.gemini\\config\\mcp_config.json", true), "C:\\h\\.gemini\\config");
    assert_eq!(dirname("/x", false), "/");
}

#[test]
fn fill_is_one_pass() {
    assert_eq!(fill("{a}-{b}-{c", &[("a", "{b}"), ("b", "2")]), "{b}-2-{c");
}
