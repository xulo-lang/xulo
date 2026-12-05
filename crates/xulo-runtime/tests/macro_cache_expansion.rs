//! End-to-end macro-cache behaviour: a second identical expansion hits, while
//! context observations and `ast::call_*` keep an invocation uncacheable.

use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;

use xulo_core::ast::Program;
use xulo_parser::parse_program;
use xulo_runtime::macro_cache::{ExpansionWorld, MacroCache, ModuleProgram};
use xulo_runtime::macro_system::{ExpansionContext, MacroDef, collect_macros, expand_program_in};

fn expand(src: &str, cache: &Rc<RefCell<MacroCache>>) -> Program {
    let mut program = parse_program(src).expect("parse");
    let world = ExpansionWorld::new(vec![ModuleProgram {
        path: "test.xulo".to_string(),
        program: Rc::new(program.clone()),
    }]);
    let imports = Vec::new();
    let qualified = Vec::new();
    let private = HashSet::new();
    let ctx = ExpansionContext {
        module: "test.xulo",
        imports: &imports,
        qualified: &qualified,
        private_qualified: &private,
        world: &world,
        cache,
    };
    expand_program_in(&mut program, src, "test.xulo", &ctx).expect("expand");
    program
}

type Defs = (Rc<Program>, Vec<(String, MacroDef)>);

fn defs_module(src: &str) -> Defs {
    let program = Rc::new(parse_program(src).expect("parse defs"));
    let registry = collect_macros(&program).expect("collect macros");
    let imports = registry
        .defs
        .into_iter()
        .map(|(name, mut def)| {
            def.module = "defs".to_string();
            def.exec_base = Some(program.clone());
            (name, def)
        })
        .collect();
    (program, imports)
}

fn expand_in_world(
    src: &str,
    world: &ExpansionWorld,
    imports: &[(String, MacroDef)],
    cache: &Rc<RefCell<MacroCache>>,
) -> Program {
    let mut program = parse_program(src).expect("parse app");
    let qualified = Vec::new();
    let private = HashSet::new();
    let ctx = ExpansionContext {
        module: "app",
        imports,
        qualified: &qualified,
        private_qualified: &private,
        world,
        cache,
    };
    expand_program_in(&mut program, src, "app", &ctx).expect("expand app");
    program
}

const PLAIN: &str = r#"
#[macro]
fn answer(input: ast::FunctionInput): Result<ast::FunctionOutput, ast::MacroFailure> {
  return Result::Ok(ast::FunctionOutput(expr: (ast::quote! { 40 + 2 })[0]))
}
fn main() {
  print(answer!())
}
"#;

#[test]
fn a_second_identical_expansion_hits_and_matches() {
    let cache = Rc::new(RefCell::new(MacroCache::enabled()));
    let first = expand(PLAIN, &cache);
    assert_eq!(cache.borrow().stats().hits, 0);
    assert_eq!(cache.borrow().stats().misses, 1);

    let second = expand(PLAIN, &cache);
    assert_eq!(
        cache.borrow().stats().hits,
        1,
        "stats: {:?}",
        cache.borrow().stats()
    );
    assert_eq!(
        format!("{:?}", first.statements),
        format!("{:?}", second.statements)
    );
}

#[test]
fn a_context_query_is_replayed_on_a_hit() {
    let src = r#"
struct Gadget { id: int }
#[macro]
fn answer(input: ast::FunctionInput): Result<ast::FunctionOutput, ast::MacroFailure> {
  let _ = ast::lookup_type("Gadget")
  return Result::Ok(ast::FunctionOutput(expr: (ast::quote! { 1 })[0]))
}
fn main() {
  print(answer!())
}
"#;
    let cache = Rc::new(RefCell::new(MacroCache::enabled()));
    let first = expand(src, &cache);
    let second = expand(src, &cache);
    assert_eq!(cache.borrow().stats().hits, 1);
    assert_eq!(cache.borrow().stats().uncacheable, 0);
    assert_eq!(
        format!("{:?}", first.statements),
        format!("{:?}", second.statements)
    );
}

#[test]
fn an_ast_call_caches_the_child_but_not_the_parent() {
    let src = r#"
#[macro]
fn inner(input: ast::FunctionInput): Result<ast::FunctionOutput, ast::MacroFailure> {
  return Result::Ok(ast::FunctionOutput(expr: (ast::quote! { 2 })[0]))
}
#[macro]
fn outer(input: ast::FunctionInput): Result<ast::FunctionOutput, ast::MacroFailure> {
  return ast::call_function("inner", input)
}
fn main() {
  print(outer!())
}
"#;
    let cache = Rc::new(RefCell::new(MacroCache::enabled()));
    let first = expand(src, &cache);
    let second = expand(src, &cache);
    // The second expansion reuses `inner`; `outer` depends on the call result
    // and stays uncacheable.
    assert_eq!(cache.borrow().stats().hits, 1);
    assert_eq!(cache.borrow().stats().uncacheable, 2);
    assert_eq!(
        format!("{:?}", first.statements),
        format!("{:?}", second.statements)
    );
}

#[test]
fn a_disabled_cache_produces_the_same_ast() {
    let enabled = Rc::new(RefCell::new(MacroCache::enabled()));
    let first = expand(PLAIN, &enabled);
    let _ = expand(PLAIN, &enabled);
    assert_eq!(enabled.borrow().stats().hits, 1);

    let disabled = Rc::new(RefCell::new(MacroCache::disabled()));
    let again = expand(PLAIN, &disabled);
    let _ = expand(PLAIN, &disabled);
    assert_eq!(disabled.borrow().stats().hits, 0);
    assert_eq!(
        format!("{:?}", first.statements),
        format!("{:?}", again.statements)
    );
}

const DEFS: &str = r#"
#[macro]
pub fn answer(input: ast::FunctionInput): Result<ast::FunctionOutput, ast::MacroFailure> {
  return Result::Ok(ast::FunctionOutput(expr: (ast::quote! { 40 + 2 })[0]))
}
"#;

const APP: &str = r#"
fn main() { print(answer!()) }
"#;

fn app_world(defs: Rc<Program>, app: Rc<Program>, extra: &str) -> ExpansionWorld {
    ExpansionWorld::new(vec![
        ModuleProgram {
            path: "defs".to_string(),
            program: defs,
        },
        ModuleProgram {
            path: "app".to_string(),
            program: app,
        },
        ModuleProgram {
            path: "extra".to_string(),
            program: Rc::new(parse_program(extra).expect("parse extra")),
        },
    ])
}

#[test]
fn an_unrelated_module_does_not_invalidate_an_imported_macro() {
    let cache = Rc::new(RefCell::new(MacroCache::enabled()));
    let (defs, imports) = defs_module(DEFS);
    let app = Rc::new(parse_program(APP).expect("parse app"));

    let first_world = app_world(defs.clone(), app.clone(), "fn extra(): int { 1 }");
    let first = expand_in_world(APP, &first_world, &imports, &cache);
    let second_world = app_world(defs, app, "fn extra(): int { 2 }");
    let second = expand_in_world(APP, &second_world, &imports, &cache);

    assert_eq!(cache.borrow().stats().hits, 1);
    assert_eq!(
        format!("{:?}", first.statements),
        format!("{:?}", second.statements)
    );
}

#[test]
fn a_defining_module_change_invalidates_an_imported_macro() {
    let cache = Rc::new(RefCell::new(MacroCache::enabled()));
    let (defs, imports) = defs_module(DEFS);
    let app = Rc::new(parse_program(APP).expect("parse app"));
    let first_world = app_world(defs, app.clone(), "fn extra(): int { 1 }");
    let _ = expand_in_world(APP, &first_world, &imports, &cache);

    // The defining module's macro body changes: the key must change even
    // though the app module and the unrelated module are untouched.
    let changed = DEFS.replace("40 + 2", "40 + 3");
    let (changed_defs, changed_imports) = defs_module(&changed);
    let second_world = app_world(changed_defs, app, "fn extra(): int { 1 }");
    let expanded = expand_in_world(APP, &second_world, &changed_imports, &cache);

    assert_eq!(cache.borrow().stats().hits, 0);
    let dump = format!("{:?}", expanded.statements);
    assert!(
        dump.contains("Int(3)"),
        "changed macro output missing: {dump}"
    );
}
