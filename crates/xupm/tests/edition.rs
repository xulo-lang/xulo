//! The language-edition field and its missing-edition warning
//! (docs/toolchain-management.md). The first edition's year is not fixed yet,
//! so the warning is exercised with an injected supported list.

use xupm::edition;
use xupm::manifest;

fn temp_dir() -> std::path::PathBuf {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT_ID: AtomicU64 = AtomicU64::new(0);
    let unique = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "xupm_edition_{}_{}_{}",
        std::process::id(),
        unique,
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn write_manifest(dir: &std::path::Path, body: &str) {
    std::fs::write(dir.join("xupm.toml"), body).unwrap();
}

#[test]
fn an_edition_is_parsed_from_the_manifest() {
    let dir = temp_dir();
    write_manifest(
        &dir,
        "[package]\nname = \"demo\"\nentry = \"main.xulo\"\nedition = \"2029\"\n",
    );
    let project = manifest::load(&dir).unwrap();
    assert_eq!(project.manifest.edition.as_deref(), Some("2029"));
}

#[test]
fn a_missing_edition_is_none_not_an_error() {
    let dir = temp_dir();
    write_manifest(&dir, "[package]\nname = \"demo\"\nentry = \"main.xulo\"\n");
    let project = manifest::load(&dir).unwrap();
    assert_eq!(project.manifest.edition, None);
}

#[test]
fn an_unquoted_edition_is_rejected_with_a_hint() {
    let dir = temp_dir();
    write_manifest(
        &dir,
        "[package]\nname = \"demo\"\nentry = \"main.xulo\"\nedition = 2029\n",
    );
    let Err(err) = manifest::load(&dir) else {
        panic!("an unquoted edition must be rejected");
    };
    assert!(err.contains("quoted four-digit year"), "{err}");
}

#[test]
fn an_edition_must_be_four_digits() {
    let dir = temp_dir();
    write_manifest(
        &dir,
        "[package]\nname = \"demo\"\nentry = \"main.xulo\"\nedition = \"29\"\n",
    );
    let Err(err) = manifest::load(&dir) else {
        panic!("a two-digit edition must be rejected");
    };
    assert!(err.contains("four-digit year"), "{err}");
}

#[test]
fn no_supported_edition_keeps_the_warning_silent() {
    let mut out = Vec::new();
    edition::warn_missing(&["demo"], edition::SUPPORTED, &mut out).unwrap();
    assert!(out.is_empty());
}

#[test]
fn a_missing_edition_names_the_assumed_year() {
    let mut out = Vec::new();
    edition::warn_missing(&["demo"], &["2027", "2029"], &mut out).unwrap();
    let text = String::from_utf8(out).unwrap();
    assert!(text.contains("does not declare `edition`"), "{text}");
    assert!(text.contains("assuming edition 2029"), "{text}");
    assert!(text.contains("add `edition = \"2029\"`"), "{text}");
}

#[test]
fn several_packages_are_listed_once() {
    let mut out = Vec::new();
    edition::warn_missing(&["app", "utils"], &["2029"], &mut out).unwrap();
    let text = String::from_utf8(out).unwrap();
    assert!(
        text.contains("2 packages do not declare `edition`"),
        "{text}"
    );
    assert!(text.contains("app, utils"), "{text}");
}

#[test]
fn an_empty_package_list_is_silent() {
    let mut out = Vec::new();
    edition::warn_missing(&[], &["2029"], &mut out).unwrap();
    assert!(out.is_empty());
}
