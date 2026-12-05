//! Batch 3 boundary: the compiler reaches the runtime only through
//! `xulo-kernel`, and never depends on `xulo-runtime` directly (ADR §10
//! Phase 1). The `std` ABI stays an aggregation the compiler owns.

use std::path::{Path, PathBuf};

fn source_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).expect("read src directory") {
        let path = entry.expect("dir entry").path();
        if path.is_dir() {
            source_files(&path, out);
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            out.push(path);
        }
    }
}

#[test]
fn no_source_file_names_the_runtime_crate() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    source_files(&root, &mut files);
    for path in files {
        let text = std::fs::read_to_string(&path).expect("read source");
        for (line_no, line) in text.lines().enumerate() {
            let code = line.trim_start();
            if code.starts_with("//") {
                continue;
            }
            assert!(
                !line.contains("xulo_runtime::"),
                "{}:{} reaches `xulo_runtime` directly; use `xulo_kernel` instead",
                path.display(),
                line_no + 1
            );
        }
    }
}

#[test]
fn the_runtime_is_not_a_normal_dependency() {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
    let text = std::fs::read_to_string(manifest).expect("read Cargo.toml");
    let mut section = String::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            section = trimmed.to_string();
            continue;
        }
        if section == "[dependencies]" && trimmed.starts_with("xulo-runtime") {
            panic!("`xulo-runtime` must not be a normal dependency; use `xulo-kernel`");
        }
    }
}
