//! The std glob faces are generated from `std-spec/signature-manifest.toml`.
//!
//! This test parses the manifest independently and compares each module's
//! face with [`xulo_semantic::std_face_members`].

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
    let mut type_entry = false;
    let mut skip = false;

    for raw in MANIFEST.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line == "[[module]]" {
            flush(&mut expected, &module, &mut current);
            module.clear();
            type_entry = false;
            skip = false;
            continue;
        }
        if line == "[[module.member]]" {
            flush(&mut expected, &module, &mut current);
            type_entry = false;
            skip = false;
            current = Some((String::new(), None, true));
            continue;
        }
        if line == "[[module.type]]" {
            flush(&mut expected, &module, &mut current);
            type_entry = true;
            skip = false;
            continue;
        }
        if line.starts_with("[[module.type.") {
            type_entry = false;
            skip = true;
            continue;
        }
        if skip {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim();
        let value = value.trim();
        if type_entry {
            if key == "name" {
                expected
                    .entry(module.clone())
                    .or_default()
                    .push((unquote(value), FaceKind::Type));
            }
            continue;
        }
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
