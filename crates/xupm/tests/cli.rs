use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU64, Ordering};

const BIN: &str = env!("CARGO_BIN_EXE_xupm");

fn temp_dir() -> PathBuf {
    // 同一进程内的并行测试线程可能在同一微秒调用 `SystemTime::now()`，
    // 仅靠 pid + 纳秒会撞名（macOS 上实测约 1/6 概率）。加进程内原子计数保证唯一。
    static NEXT_ID: AtomicU64 = AtomicU64::new(0);
    let unique = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "xupm_it_{}_{}_{}",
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

fn write_project(dir: &Path, manifest: &str, entry: &str) {
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(dir.join("xupm.toml"), manifest).unwrap();
    std::fs::write(dir.join("main.xulo"), entry).unwrap();
}

fn write_workspace(dir: &Path, member_names: &[&str]) {
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(
        dir.join("xupm.toml"),
        "[workspace]\nmembers = [\"packages/*\"]\n",
    )
    .unwrap();
    for name in member_names {
        write_project(
            &dir.join("packages").join(name),
            &format!("[package]\nname = \"{name}\"\nentry = \"main.xulo\"\n"),
            &format!("fn main() {{\n    print(\"{name}\")\n}}\n"),
        );
    }
}

fn write_package_test(root: &Path, name: &str, test_name: &str) {
    write_project(
        &root.join("packages").join(name),
        &format!("[package]\nname = \"{name}\"\nentry = \"main.xulo\"\n"),
        &format!(
            "#[test]\nfn {test_name}() {{\n    assert(1 + 1 == 2, \"math\")\n}}\n\nfn main() {{}}\n"
        ),
    );
}

fn run(args: &[&str], cwd: &Path) -> Output {
    Command::new(BIN)
        .args(args)
        .current_dir(cwd)
        .output()
        .unwrap()
}

#[test]
fn new_creates_a_manifest_and_entry() {
    let parent = temp_dir();
    let project = parent.join("demo");
    let out = run(&["new", project.to_str().unwrap()], &parent);
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let manifest = std::fs::read_to_string(project.join("xupm.toml")).unwrap();
    assert!(manifest.contains("name = \"demo\""));
    assert!(manifest.contains("entry = \"main.xulo\""));
    // No edition has been published yet, so `xupm new` must not invent one.
    // The field appears only once the first stable release names a year
    // (docs/toolchain-management.md).
    assert!(
        !manifest.contains("edition"),
        "a manifest must not declare an edition before the first one exists:\n{manifest}"
    );
    assert!(project.join("main.xulo").is_file());
}

#[test]
fn an_invalid_edition_is_reported_when_loading_the_manifest() {
    let dir = temp_dir();
    write_project(
        &dir,
        "[package]\nname = \"demo\"\nentry = \"main.xulo\"\nedition = \"26\"\n",
        "fn main() {}\n",
    );
    let out = run(&["check"], &dir);
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("four-digit year"), "{stderr}");
}

#[test]
fn new_refuses_an_existing_destination() {
    let parent = temp_dir();
    let project = parent.join("demo");
    std::fs::create_dir_all(&project).unwrap();
    let out = run(&["new", project.to_str().unwrap()], &parent);
    assert!(!out.status.success());
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("already exists"),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn build_failure_returns_nonzero() {
    let dir = temp_dir();
    write_project(
        &dir,
        "[package]\nname = \"demo\"\nentry = \"main.xulo\"\n",
        "fn main() { print( }\n",
    );
    let out = run(&["build"], &dir);
    assert!(
        !out.status.success(),
        "stdout: {}",
        String::from_utf8_lossy(&out.stdout)
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("error"), "stderr: {stderr}");
    assert!(
        !String::from_utf8_lossy(&out.stdout).contains("build successful"),
        "stdout: {}",
        String::from_utf8_lossy(&out.stdout)
    );
}

#[test]
fn dependency_path_name_std_is_rejected() {
    let dir = temp_dir();
    write_project(
        &dir,
        "[package]\nname = \"demo\"\nentry = \"main.xulo\"\n\n\
         [dependencies]\nstd = \"0.3\"\n",
        "fn main() {}\n",
    );
    let out = run(&["check"], &dir);
    assert!(
        !out.status.success(),
        "stdout: {}",
        String::from_utf8_lossy(&out.stdout)
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("reserved for the standard library"),
        "stderr: {stderr}"
    );
}

#[test]
fn std_dependency_with_alias_is_accepted() {
    let dir = temp_dir();
    write_project(
        &dir,
        "[package]\nname = \"demo\"\nentry = \"main.xulo\"\n\n\
         [dependencies]\nstd = { version = \"0.3\", alias = \"stdlib\" }\n",
        "fn main() {}\n",
    );
    let out = run(&["check"], &dir);
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn duplicate_dependency_path_name_is_rejected() {
    let dir = temp_dir();
    write_project(
        &dir,
        "[package]\nname = \"demo\"\nentry = \"main.xulo\"\n\n\
         [dependencies]\nfirst = { version = \"1\", alias = \"shared\" }\n\
         second = { version = \"1\", alias = \"shared\" }\n",
        "fn main() {}\n",
    );
    let out = run(&["check"], &dir);
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("both use the path name"),
        "stderr: {stderr}"
    );
}

#[test]
fn hostless_profile_rejects_a_host_module() {
    let dir = temp_dir();
    write_project(
        &dir,
        "[package]\nname = \"demo\"\nentry = \"main.xulo\"\n",
        "use std::fs;\nfn main() { }\n",
    );
    let out = run(&["check", "--profile", "hostless"], &dir);
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("capability-unavailable: std::fs requires the fs capability"),
        "stderr: {stderr}"
    );
    assert!(
        stderr.contains("does not provide the fs capability"),
        "stderr: {stderr}"
    );
    let host = run(&["check"], &dir);
    assert!(
        host.status.success(),
        "the host profile supplies fs: {}",
        String::from_utf8_lossy(&host.stderr)
    );
}

#[test]
fn hostless_profile_rejects_entropy_members() {
    let dir = temp_dir();
    write_project(
        &dir,
        "[package]\nname = \"demo\"\nentry = \"main.xulo\"\n",
        "use std::math::random;\nfn main() { }\n",
    );
    let out = run(&["check", "--profile", "hostless"], &dir);
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr
            .contains("capability-unavailable: std::math::random requires the entropy capability"),
        "stderr: {stderr}"
    );
}

#[test]
fn hostless_profile_accepts_pure_modules() {
    let dir = temp_dir();
    write_project(
        &dir,
        "[package]\nname = \"demo\"\nentry = \"main.xulo\"\n",
        "use std::math;\nfn main() {\n    math::floor(1.5)\n}\n",
    );
    let out = run(&["check", "--profile", "hostless"], &dir);
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn hostless_profile_filters_the_math_glob_face() {
    let dir = temp_dir();
    write_project(
        &dir,
        "[package]\nname = \"demo\"\nentry = \"main.xulo\"\n",
        "use std::math::*;\nfn main() {\n    random()\n}\n",
    );
    let out = run(&["check", "--profile", "hostless"], &dir);
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("random"),
        "the unavailable member must not bind: {stderr}"
    );

    write_project(
        &dir,
        "[package]\nname = \"demo\"\nentry = \"main.xulo\"\n",
        "use std::math::*;\nfn main() {\n    floor(1.5)\n}\n",
    );
    let pure = run(&["check", "--profile", "hostless"], &dir);
    assert!(
        pure.status.success(),
        "the pure face members still bind: {}",
        String::from_utf8_lossy(&pure.stderr)
    );
}

#[test]
fn run_uses_the_manifest_entry() {
    let dir = temp_dir();
    write_project(
        &dir,
        "[package]\nname = \"demo\"\nentry = \"main.xulo\"\n",
        "fn main() {\n    print(\"hello from the project\")\n}\n",
    );
    let out = run(&["run"], &dir);
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&out.stdout).trim(),
        "hello from the project"
    );
}

#[test]
fn run_accepts_an_explicit_file() {
    let dir = temp_dir();
    write_project(
        &dir,
        "[package]\nname = \"demo\"\nentry = \"main.xulo\"\n",
        "fn main() {\n    print(\"from main\")\n}\n",
    );
    std::fs::write(
        dir.join("other.xulo"),
        "fn main() {\n    print(\"from other\")\n}\n",
    )
    .unwrap();
    let out = run(&["run", "other.xulo"], &dir);
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "from other");
}

#[test]
fn run_outside_a_project_reports_the_missing_manifest() {
    let dir = temp_dir();
    std::fs::write(dir.join("main.xulo"), "fn main() {}\n").unwrap();
    let out = run(&["run"], &dir);
    assert!(!out.status.success());
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("could not find `xupm.toml`"),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn test_runs_the_entry_modules_tests() {
    let dir = temp_dir();
    write_project(
        &dir,
        "[package]\nname = \"demo\"\nentry = \"main.xulo\"\n",
        "fn add(a: number, b: number): number { a + b }\n\n\
         #[test]\nfn addition() {\n    assert(add(2, 3) == 5, \"sum\")\n}\n\n\
         fn main() {}\n",
    );
    let out = run(&["test"], &dir);
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("test addition ... ok"), "stdout: {stdout}");
    assert!(stdout.contains("1 passed, 0 failed"), "stdout: {stdout}");
}

#[test]
fn run_in_a_virtual_workspace_requires_a_package() {
    let dir = temp_dir();
    write_workspace(&dir, &["alpha", "beta"]);
    let out = run(&["run"], &dir);
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("select one with `-p/--package"),
        "stderr: {stderr}"
    );
    assert!(stderr.contains("alpha"), "stderr: {stderr}");
    assert!(stderr.contains("beta"), "stderr: {stderr}");

    let out = run(&["run", "-p", "beta"], &dir);
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "beta");
}

#[test]
fn test_in_a_virtual_workspace_runs_every_member() {
    let dir = temp_dir();
    write_workspace(&dir, &["alpha", "beta"]);
    write_package_test(&dir, "alpha", "alpha_test");
    write_package_test(&dir, "beta", "beta_test");
    let out = run(&["test"], &dir);
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("test alpha_test ... ok"),
        "stdout: {stdout}"
    );
    assert!(stdout.contains("test beta_test ... ok"), "stdout: {stdout}");
}

#[test]
fn package_flag_selects_one_workspace_member() {
    let dir = temp_dir();
    write_workspace(&dir, &["alpha", "beta"]);
    write_package_test(&dir, "alpha", "alpha_test");
    write_package_test(&dir, "beta", "beta_test");
    let out = run(&["test", "-p", "alpha"], &dir);
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("test alpha_test ... ok"),
        "stdout: {stdout}"
    );
    assert!(!stdout.contains("test beta_test"), "stdout: {stdout}");
}

#[test]
fn unknown_package_lists_available_members() {
    let dir = temp_dir();
    write_workspace(&dir, &["alpha", "beta"]);
    let out = run(&["run", "-p", "missing"], &dir);
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("no package named `missing`"),
        "stderr: {stderr}"
    );
    assert!(stderr.contains("alpha, beta"), "stderr: {stderr}");
}

#[test]
fn root_package_defaults_to_itself_and_workspace_includes_members() {
    let dir = temp_dir();
    std::fs::write(
        dir.join("xupm.toml"),
        "[package]\nname = \"root\"\nentry = \"main.xulo\"\n\n\
         [workspace]\nmembers = [\"packages/*\"]\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("main.xulo"),
        "fn main() {\n    print(\"root\")\n}\n",
    )
    .unwrap();
    write_project(
        &dir.join("packages").join("member"),
        "[package]\nname = \"member\"\nentry = \"main.xulo\"\n",
        "fn main() {\n    print(\"member\")\n}\n",
    );

    let out = run(&["run"], &dir);
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "root");

    let out = run(&["check"], &dir);
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert_eq!(stdout.matches("no errors").count(), 1, "stdout: {stdout}");

    let out = run(&["check", "--workspace"], &dir);
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert_eq!(stdout.matches("no errors").count(), 2, "stdout: {stdout}");
}

#[test]
fn explicit_file_cannot_be_combined_with_a_package() {
    let dir = temp_dir();
    write_workspace(&dir, &["alpha"]);
    let out = run(&["run", "main.xulo", "-p", "alpha"], &dir);
    assert!(!out.status.success());
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("cannot be combined"),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// WP5: the stage 1 compiler is an ordinary `xupm` package, so xupm discovers
/// its manifest and entry without a file argument. Without `xuloc/xupm.toml`
/// every stage 1 build silently fell back to single-file mode.
#[test]
fn xuloc_is_a_package_project() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("crates/xupm has a repository parent")
        .to_path_buf();
    let xuloc = root.join("xuloc");
    let manifest =
        std::fs::read_to_string(xuloc.join("xupm.toml")).expect("xuloc should have a manifest");
    assert!(
        manifest.contains("name = \"xuloc\""),
        "xuloc manifest should name the package:\n{manifest}"
    );
    assert!(
        manifest.contains("entry = \"src/main.xulo\""),
        "xuloc manifest should declare its entry module:\n{manifest}"
    );

    // The manifest, not a file argument, locates the entry.
    let out = run(&["check"], &xuloc);
    assert!(
        out.status.success(),
        "xupm check should use the xuloc package:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        String::from_utf8_lossy(&out.stdout).contains("no errors"),
        "xupm check should type-check the package entry:\n{}",
        String::from_utf8_lossy(&out.stdout)
    );
}

/// WP5/B6: `xupm test <file>` runs stage 1's own `#[test]` functions, not just
/// package manifests. This is the project-manager half of the stage 1 smoke
/// test; `crates/xulo-cli/tests/stage1.rs` covers the `xulo test` half.
#[test]
fn runs_stage1_test_file() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("crates/xupm has a repository parent")
        .to_path_buf();
    let out = run(&["test", "xuloc/src/tests.xulo"], &root);
    assert!(
        out.status.success(),
        "stdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("20 passed, 0 failed"),
        "stage 1 tests should run through xupm test:\n{stdout}"
    );
}

#[test]
fn version_reports_the_default_std_line() {
    let dir = temp_dir();
    let out = run(&["--version"], &dir);
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("xupm 0.1.0"), "stdout: {stdout}");
    assert!(stdout.contains("std 0.1"), "stdout: {stdout}");
}
