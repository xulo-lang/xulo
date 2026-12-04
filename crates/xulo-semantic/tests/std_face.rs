//! The std glob faces are generated from `std-spec/signature-manifest.toml`.
//!
//! This test parses the manifest independently and compares each module's
//! face with [`xulo_semantic::std_face_members`]. Type faces (`Command`,
//! `RegExp`, …) are not in the manifest yet, so the test adds the same
//! residual list the library uses.

use std::collections::HashMap;

use xulo_semantic::{FaceKind, std_face_members};

const MANIFEST: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../std-spec/signature-manifest.toml"
));

fn unquote(value: &str) -> String {
    value.trim_matches('"').to_string()
}

fn flush(
    expected: &mut HashMap<String, Vec<(String, FaceKind)>>,
    module: &str,
    current: &mut Option<(String, Option<FaceKind>, bool)>,
) {
    if let Some((name, Some(kind), face)) = current.take()
        && face
    {
        expected
            .entry(module.to_string())
            .or_default()
            .push((name, kind));
    }
}

fn expected_faces() -> HashMap<String, Vec<(String, FaceKind)>> {
    let mut expected: HashMap<String, Vec<(String, FaceKind)>> = HashMap::new();
    let mut module = String::new();
    let mut current: Option<(String, Option<FaceKind>, bool)> = None;

    for raw in MANIFEST.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line == "[[module]]" {
            flush(&mut expected, &module, &mut current);
            module.clear();
            continue;
        }
        if line == "[[module.member]]" {
            flush(&mut expected, &module, &mut current);
            current = Some((String::new(), None, true));
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim();
        let value = value.trim();
        if let Some((name, kind, face)) = current.as_mut() {
            match key {
                "name" => *name = unquote(value),
                "kind" => {
                    *kind = match unquote(value).as_str() {
                        "const" => Some(FaceKind::Value),
                        "fn" => Some(FaceKind::Fn),
                        _ => None,
                    };
                }
                "face" => *face = value != "false",
                _ => {}
            }
        } else if key == "name" {
            module = unquote(value);
        }
    }
    flush(&mut expected, &module, &mut current);

    for (module, types) in [
        ("process", &["Command", "Child"][..]),
        ("http", &["Request", "Response", "Server"][..]),
        ("regex", &["RegExp", "RegexError", "RegexMatch"][..]),
    ] {
        for name in types {
            expected
                .entry(module.to_string())
                .or_default()
                .push(((*name).to_string(), FaceKind::Type));
        }
    }
    expected
}

#[test]
fn std_faces_match_the_manifest() {
    let expected = expected_faces();
    assert!(!expected.is_empty(), "manifest parsed no modules");

    for (module, mut want) in expected {
        let mut got =
            std_face_members(&module).unwrap_or_else(|| panic!("missing module {module}"));
        want.sort_by(|a, b| a.0.cmp(&b.0));
        got.sort_by(|a, b| a.0.cmp(&b.0));
        assert_eq!(got, want, "module {module}");
    }
}
