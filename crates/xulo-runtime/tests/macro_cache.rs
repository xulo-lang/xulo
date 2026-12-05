//! Phase A key material and store: canonical encoding, the pre-expansion
//! world fingerprint, and the in-process lookup rules.

use std::rc::Rc;

use xulo_parser::parse_program;
use xulo_runtime::macro_cache::{
    CacheUsage, ExpansionWorld, MacroCache, ModuleProgram, QuotaBudget, encode_value, hash_bytes,
};
use xulo_runtime::value::{PtrValue, Value};

fn world(source: &str) -> ExpansionWorld {
    ExpansionWorld::new(vec![ModuleProgram {
        path: "app".to_string(),
        program: Rc::new(parse_program(source).expect("parse")),
    }])
}

fn budget(steps: Option<u64>, used: u64) -> QuotaBudget {
    QuotaBudget {
        step_limit: steps,
        step_used: used,
        mem_limit: None,
        mem_used: 0,
        depth_limit: None,
    }
}

#[test]
fn equal_values_encode_identically() {
    let a = Value::List(Rc::new(std::cell::RefCell::new(vec![
        Value::Int(1),
        Value::String("two".into()),
        Value::Boolean(true),
    ])));
    let b = Value::List(Rc::new(std::cell::RefCell::new(vec![
        Value::Int(1),
        Value::String("two".into()),
        Value::Boolean(true),
    ])));
    assert_eq!(encode_value(&a), encode_value(&b));
}

#[test]
fn different_values_differ() {
    let a = Value::Object(Rc::new(std::cell::RefCell::new(vec![(
        "x".to_string(),
        Value::Int(1),
    )])));
    let b = Value::Object(Rc::new(std::cell::RefCell::new(vec![(
        "x".to_string(),
        Value::Int(2),
    )])));
    assert_ne!(encode_value(&a), encode_value(&b));
}

#[test]
fn identity_values_are_uncacheable() {
    assert_eq!(encode_value(&Value::Ptr(PtrValue(1))), None);
}

#[test]
fn the_world_fingerprint_tracks_the_program_tree() {
    let one = world("fn main() { print(1) }\n");
    let same = world("fn main() { print(1) }\n");
    let changed = world("fn main() { print(2) }\n");
    assert_eq!(one.fingerprint(), same.fingerprint());
    assert_ne!(one.fingerprint(), changed.fingerprint());
}

#[test]
fn a_helper_change_in_another_module_changes_the_world() {
    let with_helper = ExpansionWorld::new(vec![
        ModuleProgram {
            path: "app".to_string(),
            program: Rc::new(parse_program("fn main() {}\n").unwrap()),
        },
        ModuleProgram {
            path: "helpers".to_string(),
            program: Rc::new(parse_program("pub fn seven(): int { 7 }\n").unwrap()),
        },
    ]);
    let changed_helper = ExpansionWorld::new(vec![
        ModuleProgram {
            path: "app".to_string(),
            program: Rc::new(parse_program("fn main() {}\n").unwrap()),
        },
        ModuleProgram {
            path: "helpers".to_string(),
            program: Rc::new(parse_program("pub fn seven(): int { 8 }\n").unwrap()),
        },
    ]);
    assert_ne!(with_helper.fingerprint(), changed_helper.fingerprint());
}

#[test]
fn the_hasher_is_deterministic() {
    assert_eq!(hash_bytes(b"macro"), hash_bytes(b"macro"));
    assert_ne!(hash_bytes(b"macro"), hash_bytes(b"macro "));
}

#[test]
fn a_hit_requires_the_same_key_and_input_bytes() {
    let mut cache = MacroCache::enabled();
    let world = world("fn main() {}\n").fingerprint();
    let input = encode_value(&Value::Int(1)).unwrap();
    let key = cache.key("app::answer", &input, world, [None; 3]);
    cache.store(
        key.clone(),
        input.clone(),
        Value::Int(7),
        CacheUsage {
            steps: 3,
            memory: 10,
            depth: 1,
        },
    );

    let hit = cache
        .lookup(&key, &input, budget(None, 0))
        .expect("same key and input hit");
    assert!(matches!(hit.output, Value::Int(7)));
    assert_eq!(hit.steps, 3);

    // A different input is a different key (and is compared separately).
    assert!(cache.lookup(&key, b"other", budget(None, 0)).is_none());
    // A different world or quota key is a different key.
    let other_world = cache.key("app::answer", &input, world ^ 1, [None; 3]);
    assert!(
        cache
            .lookup(&other_world, &input, budget(None, 0))
            .is_none()
    );
    let other_quota = cache.key("app::answer", &input, world, [Some(9), None, None]);
    assert!(
        cache
            .lookup(&other_quota, &input, budget(None, 0))
            .is_none()
    );
}

#[test]
fn a_lower_budget_misses_when_the_entry_would_not_fit() {
    let mut cache = MacroCache::enabled();
    let world = world("fn main() {}\n").fingerprint();
    let input = encode_value(&Value::Int(1)).unwrap();
    let key = cache.key("app::answer", &input, world, [None; 3]);
    cache.store(
        key.clone(),
        input.clone(),
        Value::Int(7),
        CacheUsage {
            steps: 10,
            memory: 100,
            depth: 4,
        },
    );

    assert!(cache.lookup(&key, &input, budget(Some(100), 0)).is_some());
    assert!(cache.lookup(&key, &input, budget(Some(5), 0)).is_none());
    // Consumption already charged against the budget counts too.
    assert!(cache.lookup(&key, &input, budget(Some(100), 95)).is_none());
}

#[test]
fn the_compile_date_is_part_of_the_key() {
    let mut early = MacroCache::enabled();
    early.set_compile_date("2026-01-01");
    let mut late = MacroCache::enabled();
    late.set_compile_date("2026-01-02");
    let input = encode_value(&Value::Null).unwrap();
    assert_ne!(
        early.key("app::answer", &input, 7, [None; 3]),
        late.key("app::answer", &input, 7, [None; 3])
    );
}

#[test]
fn a_disabled_cache_never_hits() {
    let mut cache = MacroCache::disabled();
    let input = encode_value(&Value::Null).unwrap();
    let key = cache.key("app::answer", &input, 7, [None; 3]);
    cache.store(
        key.clone(),
        input.clone(),
        Value::Null,
        CacheUsage {
            steps: 1,
            memory: 1,
            depth: 1,
        },
    );
    assert!(cache.lookup(&key, &input, budget(None, 0)).is_none());
}
