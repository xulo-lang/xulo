//! The shared manifest facts (`xulo-std-face`): modules, profiles, and the
//! capability that gates each host member.

use xulo_std_face::{
    Profile, STD_LINE, STD_VERSION, kernel_range, member_capability, module_info,
    resource_for_member,
};

#[test]
fn the_release_fixes_one_std_line() {
    assert!(STD_VERSION.starts_with(STD_LINE), "{STD_VERSION} not in {STD_LINE}");
    assert_eq!(STD_LINE.split('.').count(), 2);
}

#[test]
fn the_manifest_declares_the_kernel_range() {
    assert_eq!(kernel_range(), Some(">=0.1.0, <0.2.0"));
}

#[test]
fn host_modules_are_gated_as_a_whole() {
    for (module, resource) in [
        ("time", "wall-clock time"),
        ("io", "output and the process streams"),
        ("fs", "the filesystem"),
        ("os", "the environment"),
        ("net", "the network"),
        ("http", "the network"),
        ("process", "processes"),
    ] {
        assert_eq!(
            module_info(module).map(|info| info.profile),
            Some(Profile::Host),
            "`{module}` should be a host module"
        );
        assert_eq!(
            resource_for_member(module, "any_member"),
            Some(resource),
            "`{module}` should be gated as {resource}"
        );
    }
}

#[test]
fn pure_modules_are_not_gated() {
    for module in ["math", "json", "regex", "fmt", "path", "hint"] {
        assert_eq!(
            module_info(module).map(|info| info.profile),
            Some(Profile::Pure),
            "`{module}` should be a pure module"
        );
        assert_eq!(
            resource_for_member(module, "a_deterministic_member"),
            None,
            "`{module}` should not be gated"
        );
    }
}

#[test]
fn pure_members_with_a_capability_are_gated() {
    assert_eq!(member_capability("math", "random"), Some("entropy"));
    assert_eq!(member_capability("math", "random_int"), Some("entropy"));
    assert_eq!(member_capability("math", "abs"), None);
    assert_eq!(
        resource_for_member("math", "random"),
        Some("randomness")
    );
    assert_eq!(resource_for_member("math", "abs"), None);
}

#[test]
fn module_capability_sets_match_the_spec_profiles() {
    let os = module_info("os").expect("os module");
    assert_eq!(os.required, ["os", "fs"]);
    let http = module_info("http").expect("http module");
    assert_eq!(http.required, ["net"]);
    assert_eq!(http.optional, ["clock"]);
    let math = module_info("math").expect("math module");
    assert!(math.required.is_empty() && math.optional.is_empty());
}

#[test]
fn every_manifest_module_is_visible() {
    let names: Vec<&str> = xulo_std_face::modules()
        .iter()
        .map(|module| module.name.as_str())
        .collect();
    for module in [
        "math", "time", "io", "fs", "path", "os", "net", "http", "process", "json", "regex",
        "fmt", "hint",
    ] {
        assert!(names.contains(&module), "manifest is missing `{module}`");
    }
}
