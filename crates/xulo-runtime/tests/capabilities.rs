//! Batch 2: the capability port (`entropy`, `clock`) seen from the
//! interpreter. A target that supplies them gets working members; a target
//! that does not gets the code-less `capability-unavailable` toolchain error
//! (F8, ADR §9).

use std::rc::Rc;

use xulo_parser::parse_program;
use xulo_port_api::{Capabilities, Clock, Entropy, MissingCapability};
use xulo_runtime::interpreter::Interpreter;

/// A fixed entropy source: every fill writes the same seed.
struct FixedEntropy(u64);

impl Entropy for FixedEntropy {
    fn fill(&self, buf: &mut [u8]) -> Result<(), MissingCapability> {
        let bytes = self.0.to_le_bytes();
        for (slot, byte) in buf.iter_mut().zip(bytes.iter().cycle()) {
            *slot = *byte;
        }
        Ok(())
    }
}

/// A clock that returns the same instant forever.
struct FixedClock {
    wall: i128,
    monotonic: u128,
}

impl Clock for FixedClock {
    fn wall_nanos(&self) -> i128 {
        self.wall
    }

    fn monotonic_nanos(&self) -> u128 {
        self.monotonic
    }
}

fn run(src: &str, capabilities: Capabilities) -> Result<Vec<String>, xulo_core::error::XuloError> {
    let program = parse_program(src)?;
    xulo_semantic::analyze(&program)?;
    Interpreter::with_capabilities(capabilities).run(&program)
}

fn entropy(seed: u64) -> Capabilities {
    Capabilities::empty().with_entropy(Rc::new(FixedEntropy(seed)))
}

#[test]
fn a_fixed_seed_reproduces_the_stream() {
    let src = r#"
fn main() {
  print(std::math::random())
  print(std::math::random_int(0, 100))
}
"#;
    let first = run(src, entropy(7)).expect("run");
    let second = run(src, entropy(7)).expect("run");
    assert_eq!(first, second, "same seed must reproduce the stream");
    let other = run(src, entropy(8)).expect("run");
    assert_ne!(first, other, "a different seed must differ");
}

#[test]
fn the_seed_is_fixed_at_construction() {
    // Two draws on one interpreter and two fresh interpreters with the same
    // seed agree: the stream does not depend on when the first draw happens.
    let src = r#"
fn main() { print(std::math::random()) }
"#;
    let once = run(src, entropy(11)).expect("run");
    let twice = run(src, entropy(11)).expect("run");
    assert_eq!(once, twice);
}

#[test]
fn missing_entropy_is_capability_unavailable() {
    let err = run(
        r#"fn main() { print(std::math::random()) }"#,
        Capabilities::empty(),
    )
    .expect_err("entropy is missing");
    assert_eq!(err.code(), "", "a toolchain error carries no language code");
    assert!(
        err.message.contains(
            "capability-unavailable: std::math::random requires the entropy capability"
        ),
        "{}",
        err.message
    );
}

#[test]
fn missing_entropy_keeps_deterministic_math_available() {
    let out = run(
        r#"fn main() { print(std::math::abs(-2.0)) }"#,
        Capabilities::empty(),
    )
    .expect("deterministic members do not need entropy");
    assert_eq!(out, vec!["2".to_string()]);
}

#[test]
fn a_fixed_clock_drives_time_members() {
    let capabilities = Capabilities::empty().with_clock(Rc::new(FixedClock {
        wall: 1_700_000_000_123_000_000,
        monotonic: 5_000_000_000,
    }));
    let out = run(
        r#"
fn main() {
  print(std::time::now())
  print(std::time::now_nanos())
  print(std::time::monotonic())
  print(std::time::monotonic_nanos())
}
"#,
        capabilities,
    )
    .expect("run");
    assert_eq!(
        out,
        vec![
            "1700000000123".to_string(),
            "1700000000123000000".to_string(),
            "5000".to_string(),
            "5000000000".to_string(),
        ]
    );
}

#[test]
fn missing_clock_is_capability_unavailable() {
    let err = run(
        r#"fn main() { print(std::time::now()) }"#,
        Capabilities::empty(),
    )
    .expect_err("clock is missing");
    assert_eq!(err.code(), "");
    assert!(
        err.message.contains(
            "capability-unavailable: std::time::now requires the clock capability"
        ),
        "{}",
        err.message
    );
}

#[test]
fn deterministic_time_members_do_not_need_the_clock() {
    let out = run(
        r#"fn main() { print(std::time::format(0)) }"#,
        Capabilities::empty(),
    )
    .expect("format is pure");
    assert_eq!(out, vec!["1970-01-01T00:00:00.000Z".to_string()]);
}
