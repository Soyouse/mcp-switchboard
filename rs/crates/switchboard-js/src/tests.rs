//! Each rule is a byte of a real output file: every cell names the V8 behaviour it pins.

use super::*;

fn p(text: &str) -> Value {
    parse(text).expect("json")
}

#[test]
fn index_keys_come_first_ascending_then_insertion_order() {
    let v = p(r#"{"b":1,"2":2,"a":3,"1":4,"01":5,"4294967295":6,"4294967294":7}"#);
    let keys: Vec<String> = own_entries(&v).into_iter().map(|(k, _)| k).collect();
    assert_eq!(keys, ["1", "2", "4294967294", "b", "a", "01", "4294967295"]);
}

#[test]
fn a_duplicate_key_keeps_its_first_place_and_its_last_value() {
    assert_eq!(stringify(&p(r#"{"a":1,"b":2,"a":3}"#), 0).unwrap(), r#"{"a":3,"b":2}"#);
}

#[test]
fn parse_refuses_what_v8_refuses() {
    for bad in ["", " ", "\u{feff}{}", "{'a':1}", "[1,]", "01", "1.", "-", "\"\u{1}\"", "{\"a\"}", "nul", "[1] x", "\u{a0}1", "\"\\x\""] {
        assert!(parse(bad).is_err(), "{bad:?}");
    }
    for good in [" \t\r\n{} ", "-0", "1e400", "\"\\ud83d\\ude00\"", "[]", "\"\u{2028}\""] {
        assert!(parse(good).is_ok(), "{good:?}");
    }
    assert_eq!(p("\"\\ud83d\\ude00\""), Value::String("😀".into()));
    assert_eq!(p("\"\\ud800x\""), Value::String("\u{fffd}x".into()), "lone surrogate: declared divergence");
}

#[test]
fn stringify_indented_matches_json_stringify_null_2() {
    let v = p(r#"{"m":{"a":{"serverUrl":"u","headers":{"K":"v"}},"e":{},"l":[],"n":[1,[2]]}}"#);
    let expected = "{\n  \"m\": {\n    \"a\": {\n      \"serverUrl\": \"u\",\n      \"headers\": {\n        \"K\": \"v\"\n      }\n    },\n    \"e\": {},\n    \"l\": [],\n    \"n\": [\n      1,\n      [\n        2\n      ]\n    ]\n  }\n}";
    assert_eq!(stringify(&v, 2).unwrap(), expected);
}

#[test]
fn stringify_drops_undefined_members_and_nulls_them_in_arrays() {
    let v = object(vec![("a", Value::Undefined), ("b", Value::Array(vec![Value::Undefined, Value::Number(f64::NAN)]))]);
    assert_eq!(stringify(&v, 0).unwrap(), r#"{"b":[null,null]}"#);
    assert_eq!(stringify(&Value::Undefined, 2), None);
}

#[test]
fn quote_escapes_like_v8() {
    assert_eq!(quote("\"\\\u{8}\u{c}\n\r\t\u{1}\u{1b}\u{1f}\u{7f}\u{2028}é/"), "\"\\\"\\\\\\b\\f\\n\\r\\t\\u0001\\u001b\\u001f\u{7f}\u{2028}é/\"");
}

#[test]
fn numbers_print_like_number_prototype_to_string() {
    let cases: [(f64, &str); 14] = [
        (0.0, "0"),
        (-0.0, "0"),
        (1.0, "1"),
        (-1.5, "-1.5"),
        (123456789.0, "123456789"),
        (1e21, "1e+21"),
        (1e20, "100000000000000000000"),
        (0.000001, "0.000001"),
        (0.0000001, "1e-7"),
        (1.5e-7, "1.5e-7"),
        (0.1 + 0.2, "0.30000000000000004"),
        (f64::NAN, "NaN"),
        (f64::INFINITY, "Infinity"),
        (123.456e30, "1.23456e+32"),
    ];
    for (x, s) in cases {
        assert_eq!(number_to_string(x), s, "{x}");
    }
}

#[test]
fn string_of_any_value() {
    assert_eq!(to_string(&Value::Undefined), "undefined");
    assert_eq!(to_string(&p(r#"[1,null,[2,3],"a"]"#)), "1,,2,3,a");
    assert_eq!(to_string(&p("{}")), "[object Object]");
    assert_eq!(to_string(&Value::Bool(false)), "false");
}

#[test]
fn truthiness() {
    for (v, t) in [(p("0"), false), (p("\"\""), false), (p("null"), false), (p("[]"), true), (p("{}"), true), (p("\"0\""), true), (Value::Number(f64::NAN), false)] {
        assert_eq!(truthy(&v), t, "{v:?}");
    }
}

#[test]
fn member_reads_own_data_and_throws_on_null() {
    assert_eq!(member(&Value::Null, "url").unwrap_err(), "Cannot read properties of null (reading 'url')");
    assert_eq!(member(&Value::Undefined, "url").unwrap_err(), "Cannot read properties of undefined (reading 'url')");
    assert_eq!(member(&p("\"abc\""), "0").unwrap(), Value::String("a".into()));
    assert_eq!(member(&p("[\"x\"]"), "0").unwrap(), Value::String("x".into()));
    assert_eq!(member(&p("5"), "url").unwrap(), Value::Undefined);
    assert_eq!(member(&p("{\"url\":1}"), "url").unwrap(), Value::Number(1.0));
}

#[test]
fn entries_of_strings_and_arrays_are_their_indexes() {
    assert_eq!(own_entries(&p("\"ab\"")), vec![("0".into(), Value::String("a".into())), ("1".into(), Value::String("b".into()))]);
    assert_eq!(own_entries(&p("[true]")), vec![("0".into(), Value::Bool(true))]);
    assert!(own_entries(&p("7")).is_empty());
    assert_eq!(key_count(&p("\"abc\"")), 3);
}

#[test]
fn trim_end_uses_the_javascript_space_set() {
    assert_eq!(trim_end("a \t\n\r\u{b}\u{c}\u{a0}\u{feff}\u{2028}\u{3000}"), "a");
    assert_eq!(trim_end("a\u{85}"), "a\u{85}", "NEL is not JavaScript white space");
}

#[test]
fn replacement_patterns() {
    assert_eq!(substitution("[$$|$&|$`|$'|$1|$<x>|$]", "M", "B", "A"), "[$|M|B|A|$1|$<x>|$]");
}
