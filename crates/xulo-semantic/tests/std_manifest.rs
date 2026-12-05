//! Batch 5: the checker's public std facts come from
//! `std-spec/signature-manifest.toml`, and the capability table does not
//! drift from it. The static-call wording that stays handwritten is listed in
//! `docs/std-signature-manifest.md` §3.3 (residual), not duplicated here.

use xulo_semantic::{FaceKind, std_face_members, std_member_capability, std_module_capabilities};

#[test]
fn every_manifest_module_has_a_face() {
    for module in [
        "math", "time", "io", "fs", "path", "os", "net", "http", "process", "json", "regex",
        "fmt", "hint",
    ] {
        let face = std_face_members(module).unwrap_or_else(|| panic!("no face for `{module}`"));
        assert!(!face.is_empty(), "`{module}` has an empty face");
    }
}

#[test]
fn faces_contain_functions_values_and_types() {
    let process = std_face_members("process").expect("process");
    let has = |name: &str, kind: FaceKind| {
        process
            .iter()
            .any(|(member, found)| member == name && *found == kind)
    };
    assert!(has("args", FaceKind::Fn), "`process::args` should be a fn");
    assert!(
        has("Command", FaceKind::Type),
        "`process::Command` should be a type face"
    );
    assert!(
        has("Child", FaceKind::Type),
        "`process::Child` should be a type face"
    );

    let math = std_face_members("math").expect("math");
    assert!(
        math.iter()
            .any(|(name, kind)| name == "PI" && *kind == FaceKind::Value),
        "`math::PI` should be a value"
    );
}

#[test]
fn capabilities_match_the_manifest_profiles() {
    let os = std_module_capabilities("os").expect("os");
    assert_eq!(os.required, ["os", "fs"]);
    let http = std_module_capabilities("http").expect("http");
    assert_eq!(http.required, ["net"]);
    assert_eq!(http.optional, ["clock"]);
    let math = std_module_capabilities("math").expect("math");
    assert!(math.required.is_empty() && math.optional.is_empty());

    assert_eq!(
        std_member_capability("math", "random").as_deref(),
        Some("entropy")
    );
    assert_eq!(
        std_member_capability("math", "random_int").as_deref(),
        Some("entropy")
    );
    assert_eq!(std_member_capability("math", "abs"), None);
    assert_eq!(std_member_capability("fs", "read"), None);
}

#[test]
fn unknown_modules_and_members_have_no_facts() {
    assert!(std_face_members("nope").is_none());
    assert!(std_module_capabilities("nope").is_none());
    assert!(std_member_capability("math", "nope").is_none());
}
