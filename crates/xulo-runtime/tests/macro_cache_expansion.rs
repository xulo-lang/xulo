//! End-to-end macro-cache behaviour: a second identical expansion hits, while
//! context observations and `ast::call_*` keep an invocation uncacheable.

use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;

use xulo_core::ast::Program;
use xulo_parser::parse_program;
use xulo_runtime::macro_cache::{ExpansionWorld, MacroCache, ModuleProgram};
use xulo_runtime::macro_system::{ExpansionContext, expand_program_in};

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
