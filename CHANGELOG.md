# Changelog

All notable changes to Xulo are documented here. The format is based on
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project
adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

Aligned with `spec@cfe348f` (specification 0.2.0), which removes the component
layer from the language and clarifies the macro expansion cache key.

### Removed

- The component/UI language layer: `View`, `@State`, `@Store`, `@Effect`,
  `@Environment`, component declarations and blocks, `$` binding arguments, and
  the `@` token.
- `main` must now return `unit`; `fn main(): View` is rejected.
- Diagnostic codes `E0701`–`E0799` (reserved and never reused).
- The UI crates (`xulo-framework`, `xulo-ui`, `xulo-ui-wasm`,
  `xulo-render-core`, `xulo-renderer-terminal`, `xulo-renderer-skia`,
  `xulo-renderer-webview`) and the CLI `--render`, `webview`, and `skia`
  options/features.

UI construction remains possible with ordinary `struct`, `enum`, and `fn`
values, and is left to a future standard-library `std/ui` module.

### Changed

- The stage 1 CLI gained `check-batch`/`parse-batch` modes (`XULO_STAGE1_FILES`
  names a file list, one process reports every file) and the CLI test suite
  drives the corpus through them instead of one `xulo run` per file, so the
  suite no longer re-parses all of `xuloc/src` for each case.
- Stage 1's checker no longer rejects a valid `impl` signature: a trait method
  without a receiver counts its parameters correctly (the `E0803` arity used to
  be off by one, e.g. "trait declares -1"), and an inherent `impl` method may
  name a type outside the model — stage 0 keeps such a name opaque, so
  `impl S { fn f(x: Nope) }` is accepted instead of `E0003`.
  `check/impl_method_types.xulo` and
  `reject/trait_arity_no_receiver.xulo` pin both.
- Stage 1's checker reports an undeclared type in an `impl Trait for Type`
  method signature the way stage 0 does: as the `E0803` signature mismatch
  (`parameter `by` must be `number`, found `Nope``, `must return `number`,
  found `Nope``) instead of `E0003`. The message keeps the written spelling in
  tuple, union, optional, and `List` positions (`List<Nope>`,
  `(Nope, number)`) and prints a named application as its bare head
  (`Map<Nope, number>` prints `Map`), matching stage 0's `Type::name()`.
  A trait declaration's own unknown type stays `E0003`.
  `reject/{trait_impl_unknown_param,trait_impl_unknown_return}.xulo` pin it.
- Stage 1's checker now gives an inherent `impl` method's unknown written type
  the opaque name stage 0 sees instead of erasing it to `unknown`. The body
  therefore rejects returning that parameter where `number`/`string` is
  expected, and a value of another type from an opaque return (`Nope`, `Nope?`,
  `(Nope, number)`), with `E0203` like stage 0. An explicit `return` mismatch
  also carries stage 0's `return type mismatch:` prefix.
  `reject/{impl_unknown_param_return,impl_unknown_return,
  impl_unknown_optional_return,impl_unknown_tuple_return}.xulo` pin it.
- Stage 1's checker now uses stage 0's operand rules for unary and binary
  operators and conditions. An optional cascades to its inner type (`T?` fits
  `T`), so `let y: number = x` for `x: number?`, `n - 1`, `n < 2`,
  `b and true`, `!b`, `if b`, and `for i in n..<3` are accepted. Ordering
  accepts any mutually assignable pair (strings, bools, lists) like stage 0.
  Failures use stage 0's codes and wording: `E0003 cannot apply` for
  arithmetic, logic, range, and unary operands, `E0003 cannot compare` for
  ordering, and `E0211 cannot compare` for equality, with `Type::name()`-style
  operands (`number | string`, `(number, string)`).
  `check/optional_operators.xulo` and `reject/operator_*.xulo` pin it.
- Stage 1's checker now uses stage 0's wording and codes for call, field,
  payload, and `assert` diagnostics. A free-function argument is `E0202` with
  ``argument to `f` must be ...`` (no index), a struct field names its owner
  (``field `value` of `S```), an enum payload is `E0003` with
  ``argument to `E::A```, and `assert`/`Array::filled` report stage 0's
  messages. A builtin container method keeps the indexed `E0202`
  ``argument 1 to `push` must be ...`` form. `assert` also takes a loosely
  optional `bool?` condition, like stage 0.
  `reject/{arg_call_mismatch,enum_payload_mismatch,assert_condition,
  assert_message,static_call_argument,builtin_argument_mismatch}.xulo` pin it.
- Stage 1's checker now formats `let`/`const` and assignment mismatches the way
  stage 0 does. A binding is `E0201` with
  ``cannot bind a value of type ... to `let x: T```, using the written
  annotation (an alias stays `Id`, unions/tuples/function types keep their
  spelling, and a named application prints its bare head). A typed assignment
  is `E0003` with ``cannot assign a value of type ... to `x: T```, using the
  written binding annotation, `xs[...]` for an index target, and `t.0` for a
  tuple member. An `Array<T, N>` literal reports `E0202 array element must be
  ...` after its length is validated.
  `reject/{let_union_mismatch,assign_type_mismatch,assign_alias_mismatch,
  assign_index_mismatch,array_element_mismatch}.xulo` pin it.
- Stage 1's checker now reproduces stage 0's remaining corpus diagnostics.
  Undefined names are `undefined variable` / `unknown function` (and
  ``undefined variable `x` cannot be assigned`` for an undeclared target);
  callability is `` `x` is not a function`` or ``expression of type `T` is not
  callable``; a bad `for` iterable and destructuring use stage 0's wording.
  Free-function arity is ``function `f` expects A argument(s), but N were
  provided`` (or `A to B` with defaults), while builtins use
  `` `f()` expects N..=N arguments`` / `exactly 1 argument` / `exactly two
  arguments` forms. Argument messages keep the written parameter annotation
  (alias, fixed width, and `int`/`float` normalized to `number`), and return,
  `await`, and `print` diagnostics use `Type::name()` formatting (`print`
  names the first unprintable contained type). The `#[test]` option list and
  the duplicate macro-attribute message also match stage 0.
  `crates/xulo-cli/tests/stage1.rs` now compares each reject file's full first
  semantic message, not only its code.
  `reject/{arity_defaults,assert_arity,undefined_assign,builtin_arity}.xulo`
  pin the new cases.
- Stage 1's checker now checks each `Array<T, N>` literal element individually,
  so a mixed list (`["a", 2]`) or `null` in a non-optional element list is
  `E0202` like stage 0 even when the joined list type would be assignable. A
  spread in an `Array<T, N>` literal is `E0818` (the length cannot be checked
  statically) before the element type.
  `reject/{array_mixed_element,array_null_element,array_spread_length}.xulo`
  pin it.
- Stage 1's builtin collection surface now matches stage 0. `len` on a
  `List`/string and `size` on a `Map`/`Set` are read-only properties, so
  calling them is `E0402`. The inherent member set is closed: an unknown name
  (`size` on `List`, `len` on `Map`, `contains`, `append`, `first`, `isEmpty`,
  string `starts_with`, …) is `E0102 no member` (the message prints the bare
  `Map`/`Set` head). Known but unmodeled spec members stay partial instead of
  being rejected. `keys`/`values`/`entries`/`split`/`pop` enforce their
  `N..=N` arity. `reject/{property_call,builtin_missing_member,
  builtin_property_missing,builtin_method_arity,builtin_unknown_member,
  string_unknown_member}.xulo` pin it.
- Stage 1's width model now knows the prelude clock readers
  (`std::time::{now,now_nanos,monotonic,monotonic_nanos}`) return `u64`, so
  mixing one with a `number` in arithmetic or a comparison is `E0201` like
  stage 0, while a literal operand still adapts. It also models the
  `std::time` call signatures: arity (`expected N argument(s), found M`),
  `u64`/`int` parameter widths (`from_parts` fields are `int`), and
  `from_parts` returning `u64`. External `use` paths are recorded, so the
  signatures also apply to a bare imported name (`use std::time::weekday`),
  a glob (`use std::time::*`), and a module alias (`use std::time as t`).
  A bare `format` is only taken as the time form when the time glob is the
  sole external glob, since `std::fmt` also has `format`.
  `reject/{std_time_width,std_time_argument,std_time_arity,
  std_time_from_parts_width,std_time_from_parts_return,std_time_import,
  std_time_glob,std_time_alias,std_time_import_return}.xulo` pin it.
- Stage 1's checker now models the `std::os` call signatures: zero-argument
  readers (`pid`, `platform`, `arch`, `cwd`, `tmp_dir`, `home_dir`,
  `host_name`, `user_name`, `exec_path`, `cpu_count`), one-`string` calls
  (`getenv`, `unsetenv`, `chdir`), and `setenv(name, value)`. The same
  direct/imported/glob/alias resolution used for `std::time` applies, and an
  aliased member keeps its original member name.
  `reject/{std_os_argument,std_os_arity,std_os_import_alias,std_os_glob}.xulo`
  pin it.
- Stage 1's checker now models the `std::math` call signatures: arity and
  `number`/`float`/`int`/`u64` parameters for the arithmetic, rounding,
  trigonometry, logarithm, wrapping, rotation, `to_fixed`, and random members.
  Fixed-width arguments are rejected where stage 0 expects the loose numeric
  layer, `rotate_*` requires `u64`, and direct/imported/glob/alias calls share
  the same resolution. `reject/{std_math_argument,std_math_arity,
  std_math_width,std_math_rotate,std_math_import}.xulo` pin it.
- Stage 1's checker now models the `std::path` call signatures: one-`string`
  members (`is_absolute`, `dirname`, `basename`, `split`, `ext`, `stem`,
  `normalize`) and two-`string` members (`join`, `with_ext`, `relative`), with
  the same direct/imported/glob/alias resolution.
  `reject/{std_path_argument,std_path_arity,std_path_import,std_path_glob}.xulo`
  pin it.
- Stage 1's checker now models `std::json` and `std::fmt`: `parse`/`valid` take
  a `string`, `stringify` takes one value plus an optional `number` indent, and
  `fmt::format` takes a `string` plus an optional `List<any>`. Arity,
  parameters, and imported/aliased/glob calls follow stage 0.
  `reject/{std_json_argument,std_json_arity,std_json_indent,std_fmt_argument,
  std_fmt_arity}.xulo` pin it.
- Stage 1's checker now validates every `type` alias target in the declaration
  pass, not only when a body uses the alias: an unknown target type is
  `E0003`, a wrong generic-argument count `E0230` (e.g. an unused
  `type Pair = List<number, number>`). An unknown type name now uses stage 0's
  `E0003` instead of `E0101` in every annotation position.
  `reject/{unknown_type,alias_unknown_type,alias_arity}.xulo` pin it.
- Stage 1's checker now names the fixed `std` path for a capitalized built-in
  module head used without its prefix (`Math::PI`, `Fmt::format`,
  `Time::now`, …): `E0607` with stage 0's `` `Math` lives under `std`: use
  `std::math::PI` or import it with `use std::math::*` `` wording. Local
  modules/types/imports of the same name still win.
  `reject/std_alias_path.xulo` pins it.
- Stage 1's checker now keeps a function value's written return width in its
  type (`let g = f` for `fn f(): i8` is `fn()->i8`): the call result flows into
  `i8` bindings, arithmetic, arguments, and comparisons, while binding it to
  `number`/another width, passing it to a `number` parameter, or comparing it
  with `number` is `E0201`/`E0202` like stage 0. `await` uses the task
  payload's width (direct `async fn` calls, async function values, and
  task-typed bindings). `check/fn_value_returns.xulo` and
  `reject/{fn_value_return_number,fn_value_return_i16,
  fn_value_return_argument,fn_value_return_compare}.xulo` pin it.
- Stage 1's parser now enforces the spec path shape: only the head may be
  `self`/`super` (or a package/identifier); a keyword later in a path is a
  syntax error (`Path = PathHead { "::" Identifier }`, with `copy` allowed as
  an expression path member). This rejects `super::super::…` and
  `use super::super::…` with `E0002` like stage 0, in expressions, types,
  patterns, and `use` paths; the parser tests cover both forms.
- Stage 1's checker now carries fixed numeric widths in function-value types:
  `let g = f` keeps `fn(i8)->number`, and calling `g` checks each argument's
  width (`E0003`, a loose `number` parameter rejects a fixed width, literals
  adapt); type mismatches use stage 0's `argument to function value` wording,
  and only too many arguments are `E0207` (stage 0 accepts fewer).
  `check/fn_value_calls.xulo` and
  `reject/{fn_value_width,fn_value_loose_width,fn_value_param_type}.xulo`
  pin it.
- Stage 1's checker now tracks module visibility: a nested inline module must
  be `pub` when a path reaches it from outside its parent (`E0602`), and
  `mod`/`use` headers must precede every other declaration in every module
  body (`E0605`, checked before `use` resolution to win over import errors).
  `reject/{private_nested_module,mod_after_declaration,
  use_after_declaration}.xulo` pin it.
- Stage 1's checker now models trait dispatch calls (`Trait::method(recv, …)`):
  the receiver must be non-optional and of a named type with
  `impl Trait for Type` (`E0003`, including stage 0's `does not implement` vs
  `cannot dispatch on type` wording), arity uses stage 0's
  `requires a receiver argument` / `expects N argument(s)` messages, and
  argument mismatches are `E0003 argument to …` rather than `E0202`. Qualified
  value paths are diagnosed too: a missing/private module member is
  `E0601`/`E0602`, a missing enum member or a known struct/`Error`/`Format`
  head is `E0003`, and an unmodeled `Map`/`Set`/`Array`/`List` static path is
  `E0003 unknown enum`.
  `reject/{trait_dispatch_wrong_receiver,trait_dispatch_optional,
  trait_dispatch_arity,trait_dispatch_argument,struct_associated_call,
  enum_missing_member,module_missing_export,module_missing_constant,
  map_static_missing}.xulo` pin it.
- Stage 1's checker now follows stage 0's `??` typing: a non-optional left
  operand keeps its own type (`1 ?? 2` is a `number`, `true ?? false` a
  `bool`), an optional one drops its `?`, and the fallback is not unified
  with the payload (so `n ?? null` stays `T` and `n ?? "x"` is still the
  payload type). The old `??` needs an optional or null left operand` and
  unification diagnostics are gone. `check/nullish_fallback.xulo` pins it.
- Stage 1's checker closes the fixed-width convergence gaps: a fixed width
  (`i8`, `f32`, …) can no longer flow into a `number`-typed parameter
  (`E0202`), struct field (`E0202`), enum payload (`E0003`), or a
  `List<number>` binding (`E0201`), and a `number` function's tail expression
  is checked like `return` (`E0003`) using the tail's width captured while the
  body scope is still live. A function value's parameter widths remain
  unmodeled.
  `reject/{arg_number_from_i8,arg_number_from_f32,field_number_from_i8,
  payload_number_from_i8,list_number_from_i8,list_number_from_f32,
  tail_number_from_i8}.xulo` pin it.
- Stage 1's checker now carries `f32`/`f64` as fixed numeric widths: numeric
  literals adapt to the written width, and a fixed width does not interchange
  with `number` or the other float width (binding `E0201`, assignment `E0003`,
  argument `E0202`, return `E0203`); arithmetic and comparisons keep the
  width, `i8 + 1.5` is `E0201`, and unary `-` rejects a float width (`E0003`).
  The loose `number`/`int`/`float` layer likewise rejects a fixed width on
  `let`, `const`, assignment, and return, and a `List<f32>` literal is
  `List<number>` like the integer case. `check/float_widths.xulo` and
  `reject/{f32_from_f64,number_from_f32,f32_plus_number,f32_unary_minus,
  f32_assign_number,f32_arg_mismatch,f32_return_mismatch,f32_list_literal,
  f32_compare_number,i8_float_lit}.xulo` pin it.
- Stage 1's checker now checks trait-impl conformance: every declared method
  must be implemented (`E0802`), only declared methods may appear (`E0804`),
  and the receiver, async-ness, arity, parameter types, and return type must
  match the trait (`E0803`). The prelude `Display`/`Debug` contracts are
  included (`display`/`debug(self, format: Format): string`), and `Format` is
  now a built-in type with `precision: number?` and `alternate: bool`. The
  trait-method parser keeps its `async` marker so async-ness is comparable.
  `check/display_impl.xulo` and
  `reject/{display_missing,display_arity,display_return,display_no_self,
  display_async,display_extra,display_param_wrong,trait_self_mismatch,
  trait_async_mismatch}.xulo` pin it.
- Stage 1's checker validates `impl` headers after `use` resolution: the
  trait position must name a declared trait (`Display`/`Debug` are prelude;
  a non-trait is ``X` is not a trait``), the receiver must be a declared
  struct/enum/alias, and a trait receiver is rejected
  (``T` is a trait and cannot be the receiver type of …`); an unknown
  trait/type or a builtin receiver is `E0003`, matching stage 0's wording.
  `check/impl_headers.xulo` and
  `reject/{impl_unknown_trait,impl_unknown_type,impl_builtin_type,
  impl_owner_is_trait,impl_trait_for_trait,impl_not_a_trait}.xulo` pin it.
- Stage 1's checker now treats a member read that names an existing method as
  an opaque value (stage 0 accepts `print(s.m)` and a call through the result
  is `E0204`); a missing struct/enum method call or struct field read is
  `E0102 no member …` like stage 0, and an unknown string member is `E0003`.
  `check/method_values.xulo` and
  `reject/{method_value_call,struct_call_missing,struct_read_missing,
  string_member_missing}.xulo` pin it.
- Stage 1's checker now models the prelude `Task<T>` type annotation: it must
  write exactly one generic argument (`E0230`), `await` yields `T`, a task is
  assignable to another task regardless of payload (stage 0 does not check
  variance), and a task is printable; `Task` is only the prelude type when no
  user `struct`/`enum Task` shadows it. An optional `Task<T>?` is not
  awaitable, and binding a task to a plain type is `E0201`.
  `check/task_types.xulo` and
  `reject/{task_bare,task_two_arguments,task_optional_await,
  task_payload_binding}.xulo` pin it.
- Stage 1's checker now types an `async fn` (and `async` method or nested
  `fn`) call as `Async<T>`: `await` unwraps it and an `async` function value's
  return carries the marker too, so `await job` after `let job = slow(1)`
  keeps working. Every other modeled type is rejected as
  `cannot await a non-promise value of type …` (`E0003`) — literals, a plain
  binding, a synchronous function/method/nested-`fn` call, `str`, and a
  member read — while an unmodeled (`unknown`) value stays partial. A `spawn`
  expression is now an opaque task handle rather than its body's type.
  `reject/{await_sync_fn,await_sync_method,await_sync_nested_fn,
  await_value_name,await_sync_str,await_async_payload_type}.xulo` pin it.
- Stage 1's checker now models a `fn` declared inside a body: the name is
  scoped like a local (a sibling scope may reuse it, a use before the
  declaration is `E0101`, a same-scope duplicate or a shadowed `let` is
  `E0003`), calls recurse and infer generics exactly like a module function
  (default parameters, written type/const arguments, `E0216` for a value use
  with const parameters), and the body captures enclosing locals while
  starting a fresh loop/`async` context. A nested declaration may carry
  `pub`/`async`. Stage 0 now also resets its loop context for a nested `fn`
  body, so a `break`/`continue` inside one must target a loop in that body.
  Assigning to a constant or function binding is `E0003` like stage 0.
  `check/nested_functions.xulo` (check-only: the bootstrap backend does not
  lower nested declarations yet) and
  `reject/{nested_fn_duplicate,nested_fn_break,nested_fn_continue,
  nested_fn_await_outside_async,nested_fn_call_before_decl,nested_fn_assign,
  nested_fn_break_inside_loop,nested_fn_shadow_local,const_assign}.xulo` pin
  it.
- Stage 1's checker now tracks the loop and `async` context of the body it is
  checking: `break`/`continue` outside an enclosing `for`/`while` loop is
  `E0003`, and so is `await` outside an `async fn` (a method, macro body, or
  closure starts a fresh context). An operand that is definitely a plain value
  (`await 1`, `await a + b`, `await [1]`) is `E0003`
  (`cannot await a non-promise value of type …`), while a name or call stays
  partial because the checker has no `Task<T>` model. The parser also keeps the
  `pub`/`async` markers on `impl` methods, so an `async` method's body may
  `await`. `accept/loop_and_async_context.xulo` and
  `reject/{break_outside_loop,continue_outside_loop,break_after_loop,
  break_in_method,await_outside_async,await_non_promise}.xulo` pin it.
- Stage 1's checker requires a `const` initializer to be a constant
  expression (`E0210`): a call, member read, index, `if`/`match`, closure,
  qualified module/enum path, or a reference to a `let`/parameter is
  rejected, while literals, another `const`, constant arithmetic, tuples,
  ternaries, `is`, template strings, lists, objects, and typed maps stay
  accepted. It also applies the written-width rule to `const`: an arithmetic
  initializer stays `number` (`const X: i8 = 127 + 1` is `E0201`), a
  fixed-width value cannot be bound to `number`/`int`, and an untyped
  constant does not satisfy a fixed-width annotation.
  `reject/const_{call,member,index,if,match,let_ref,module_path,enum_variant,
  call_in_list,call_in_object,width_*}.xulo` and
  `accept/const_expressions.xulo` pin it.
- Stage 1's checker keeps a `use type m::x` binding out of value positions,
  matching stage 0: a function or constant used as a value is `E0606` (`… is a
  type-only binding and is not a value`), a struct constructor or a struct name
  is `E0101`, an alias is `E0101`, and an enum type used as a value is `E0003`
  (`… is an enum type with no value binding`). Type annotations, struct
  patterns, and `E::Variant` paths still work. `reject/type_only_*.xulo` and
  `reject/enum_value.xulo` pin it.
- Stage 1's checker rejects a relative `self::…`/`super::…` path in
  expression position (`E0003`, `unknown enum`), matching stage 0; `use
  self::…`/`use super::…` remains the supported form. `reject/relative_*_path.xulo`
  pin it.
- Stage 1's checker rejects a repeated binding in the same lexical scope
  (`E0003`): a second `let`/`const` with the same name, a `let` against a
  `const`, a destructuring name that repeats or collides with an existing
  binding, and a duplicate module-level `let`. An inner block, `if`/`for`
  body, closure, or match arm may still shadow an outer name. Lexical scopes
  now reuse their slots instead of appending forever, so a previous function's
  scope is no longer treated as active. `reject/duplicate_let*.xulo` and
  `reject/duplicate_module_let.xulo` pin the diagnostics.
- Stage 1's checker propagates written integer widths through arithmetic and
  comparison: `u8 + 1` stays `u8`, `number + u8` and `u8 + u16` are `E0201`
  (`cannot apply`), `u8 == number` is `E0201` (`cannot compare`), and unary
  `-`/`~` on a width is `E0003`. A binding whose width cannot be inferred
  (a match payload, loop variable, or destructuring result) stays unknown, so
  it is not mistaken for a plain `number`. `1 + 1` is `number`
  (`E0202` as a `u8` argument). `reject/width_*mixed*.xulo` and
  `reject/width_unary_neg.xulo` / `reject/width_arg_literal_sum.xulo` pin it.
- Stage 1's checker follows a user function's written return width through a
  simple call: `let b: u8 = g()` accepts `g(): u8` and rejects `g(): number`
  (`E0201`), and a `u8` call result satisfies a `u8` argument. Method calls and
  general expressions stay with the partial model.
  `reject/width_call_return_number.xulo` pins it.
- Stage 1's checker enforces member privacy on a qualified path: `m::f()`,
  `m::K`, and `m::S(…)` from outside `m` are `E0602` when the member is not
  `pub`; access from `m` itself and a `pub` member stay accepted. Paths into
  an opaque module, an external package, or a nested `self`/`super` form stay
  unchecked. `reject/private_qualified_*.xulo` and
  `reject/private_sibling_function.xulo` pin the diagnostics.
- Stage 1's checker now checks a macro implementation body: its one parameter
  is bound as `unknown`, so locals, calls, assignments, and returns are
  checked (an undefined local is `E0101`, a bad binding `E0201`, a call arity
  `E0207`) while every `ast::…` value and `ast::quote!` stays opaque. A member
  shape on an `ast::` value is still unchecked. `reject/macro_body_*.xulo` pin
  the diagnostics.
- Stage 1's checker follows written integer widths through simple values: a
  `number` binding/parameter cannot be bound to `u8` (`E0201`), passed to a
  `u8` free-function parameter (`E0202`), stored in a `u8` struct field
  (`E0202`), or returned from a `u8` function (`E0203`); a binding that is
  itself `u8` is accepted. A non-empty `List<u8>` literal is `List<number>`
  (`E0201`) unless its elements are `u8` bindings, an `Array<u8, N>` element
  rejects a `number` binding (`E0202`) but accepts a literal, an enum payload
  rejects a `number` or an out-of-range literal (`E0003`), and a `const`
  binding carries its width. Method parameters, field assignment, and
  expressions stay with the partial `number` model. `reject/width_*.xulo` pin
  the diagnostics.
- Stage 1's checker rejects a free function named `main` that requires
  arguments (`E0003`, listing the required parameters): both runtimes call
  `main` with none, while defaulted parameters are allowed. A method named
  `main` is unaffected. `reject/main_requires_arguments.xulo` pins it.
- Stage 1's checker checks integer literals against a written width (`E0209`):
  `let`/`const` annotations, call arguments, `return`, and simple assignments
  reject a literal outside `u8`/`u16`/`u32`/`u64`/`usize` or
  `i8`/`i16`/`i32`/`i64`/`isize`; decimal and hex literals are compared as
  decimal text, and `int`/`number` stay unbounded. A non-literal value and a
  `List<u8>` element still use the checker's `number` model.
  `reject/literal_range_*.xulo` pin the diagnostics.
- Stage 1's checker models `move` (`E0403`): it transfers a whole owned
  binding only as a `let` initializer, a call argument, or a `return`; a
  parameter/receiver is a borrow, a field or computed value is not movable,
  and any later use of the moved binding is rejected. `copy` stays a plain
  read. `reject/move_not_place.xulo`, `reject/move_parameter.xulo`,
  `reject/move_use_after.xulo`, `reject/move_disallowed_position.xulo`, and
  `reject/move_double.xulo` pin the diagnostics.
- Stage 1's checker validates constant integer arithmetic (`E0210`): a
  division or remainder by zero and a shift outside `0..=63` in a `const`
  initializer are rejected, including folded sub-expressions such as
  `1 / (2 - 2)`; float operands and references to other consts stay
  unchecked. `reject/const_div_zero.xulo`,
  `reject/const_remainder_zero.xulo`, and
  `reject/const_shift_out_of_range.xulo` pin the diagnostics.
- Stage 1's checker validates module imports: a module's bound names are
  unique (`E0104`: two imports, an import against a declaration or child
  module, or a glob member against an existing name), and `use m::x` from an
  inline module names an export (`E0601`) that is `pub` (`E0602`). An opaque
  file-backed module or external package stays unchecked. `reject/import_duplicate.xulo`,
  `reject/import_local_collision.xulo`, `reject/import_glob_overlap.xulo`,
  `reject/module_function_collision.xulo`, `reject/import_missing_export.xulo`,
  and `reject/import_private_member.xulo` pin the diagnostics.
- Stage 1's checker models shared state: `lock` requires a shared binding
  (`E0407`), a `shared` parameter takes a shared binding (`E0407`), writing a
  shared cell or reading its field/element requires that binding's own `lock`
  (`E0406`), and `await` inside a `lock` is `E0410`. `let x = shared …` and
  `x: shared T` bind shared cells, and `let mut x = shared …` may be assigned
  inside its lock. `reject/lock_not_shared.xulo`,
  `reject/shared_param_not_shared.xulo`, `reject/await_in_lock.xulo`, and
  `reject/shared_write_outside_lock.xulo` pin the diagnostics.
- Stage 1's checker validates generic declaration metadata and FFI tags: a
  free function's or impl's bound must name a trait (`E0806`; `Display`/`Debug`
  are prelude traits, and `#[derive(Debug)]` counts), a const parameter must
  be `int`/`number` (`E0812`), and an `extern` ABI tag must be `"C"` or
  `"system"` (`E0902`). Calling a `Display`/`Debug` bound with a type that has
  no impl is `E0801`. The parser now keeps the ABI tag on the `Extern` node.
  `reject/bound_unknown_trait.xulo`, `reject/bound_not_trait.xulo`,
  `reject/bound_missing_display.xulo`, `reject/const_param_type.xulo`, and
  `reject/abi_unregistered.xulo` pin the diagnostics.
- Stage 1's checker rejects sandbox-forbidden operations in a macro body
  (`E1007`): `spawn`/`lock` (concurrency), `std::fs` (filesystem),
  `std::net`/`std::http` (network), `std::os` (environment), `std::process`
  (processes), `std::time`/`Time::`/`Task::` (wall-clock time or concurrency),
  and `Math::random`/`Math::random_int` (randomness). `reject/macro_forbidden_*.xulo`
  pin the diagnostics.
- Stage 1's checker validates a compile-time macro definition's shape
  (`E1010`): exactly one of `#[macro]`/`#[macro_attr]`/`#[macro_derive(Target)]`,
  a legal non-built-in name (a derive target may not be `Debug`/`Display`/
  `ToString`), no `async`, no generics/bounds, exactly one plain (non-`mut`,
  non-default) parameter, and the fixed
  `ast::*Input -> Result<ast::*Output, ast::MacroFailure>` signature. A macro
  body may not carry a user attribute macro or a direct `name!` invocation
  other than `ast::quote!`, and a `#[test]` on a macro is `E0110`. Named quota
  keys (`max_steps`/`max_memory`/`max_depth`) stay valid.
- Stage 1's checker validates written attributes: an unknown name is `E0108`
  (unless an attribute macro declared in the buffer supplies it), an unknown
  `#[derive(…)]` target is `E1005`, `Display`/`ToString` are `E0111`, an empty
  derive list is `E0110`, and a `let` binding rejects every built-in attribute
  (`E0109`). Attribute and derive macro names are collected from
  `#[macro_attr]`/`#[macro_derive(Target)]` declarations, and a file-backed
  module or external `use` keeps an unresolved name partial instead of a false
  error. `reject/unknown_attribute.xulo`, `reject/unknown_derive.xulo`,
  `reject/derive_display_target.xulo`, and `reject/derive_empty.xulo` pin the
  behaviour; `checker_accepts_attribute_and_derive_macros` pins that a
  `#[macro_attr]`/`#[macro_derive(Target)]` declaration keeps its uses valid.
- Stage 1's checker validates written call-site type arguments: a non-generic
  callee rejects a list (`E0807`), the count must match (`E0808`), a type
  argument cannot be a numeric literal and a const argument must be an integer
  or a declared const parameter (`E0813`), and a generic function with a
  `const N: int` parameter requires the list to be written (`E0816`).
  `xuloc/corpus/accept/call_type_args.xulo` plus four `reject/` files pin the
  behavior; `Array::filled<T, N>` also requires its list. A written list after
  a method member (`recv.method<T>(…)`) now parses and is rejected the same way
  (`E0807`), instead of failing as an unrelated syntax/field error.
- Stage 1's parser keeps `where T: Trait, U: Other` clauses and the checker
  records them alongside inline bounds, so a generic call validates every
  declared bound (`E0801`). `reject/where_bound_mismatch.xulo` pins the
  diagnostic; `xuloc/corpus/accept/generic_bounds.xulo` covers a `where`
  bound end to end.
- Stage 1's checker now checks inline generic trait bounds: after inferring a
  call's type arguments, each `T: Trait` is verified against the program's
  `impl Trait for Type` set (`E0801` when the type does not implement the
  trait). Imported/opaque traits stay lenient.
  `xuloc/corpus/accept/generic_bounds.xulo` and
  `reject/generic_bound_mismatch.xulo` pin the behavior.
- A generic function used as a value now carries its first type parameter's
  type (`T`), so a concrete `fn(…)` binding, argument, or return position is
  `E0201`/`E0202`/`E0003` exactly as in stage 0 instead of staying `unknown`.
- A `mut` parameter's call site is now checked (`E0404`): the argument must be
  a mutable place (`let mut` binding, mutable field/element, `mut` parameter, or
  `mut self`); a literal/expression is "not a place" and an immutable binding
  is "cannot borrow `x` as mutable". `reject/mut_arg_not_place.xulo` and
  `reject/mut_arg_immutable.xulo` pin the diagnostics.
- Stage 1's checker now refuses `Map` subscripting (`E0215`, maps are keyed
  through `get`/`set`) for both read and write, and accepts a string index on
  the left of a read (stage 0 leaves the element untyped); assigning to a
  string index is `E0003`. `reject/map_subscript_read.xulo` and
  `reject/map_subscript_write.xulo` pin the diagnostics.
- Stage 1's checker now tracks local mutability (`E0401`): a `let` binding needs
  `mut` to be assigned (including `s.x`/`xs[...]`), a parameter needs a `mut`
  marker (`x: mut T`), a closure parameter is immutable unless written `mut`,
  and a `for` loop variable is implicitly mutable. A `self` method cannot
  assign to `self`, while `mut self` can; a trait may declare `self` where the
  impl writes `mut self`. Method parameter mutability and a prefix
  `fn f(mut x: T)` stay outside the pass.
  `reject/self_mutation_without_mut.xulo`, `reject/let_immutable_assign.xulo`,
  `reject/param_immutable_assign.xulo`,
  `reject/field_immutable_assign.xulo`, and
  `reject/closure_param_immutable.xulo` pin the diagnostics.
- Stage 1's checker now checks a macro definition's shape (`E1010`): a
  `#[macro]`/`#[macro_attr]`/`#[macro_derive]` implementation takes exactly one
  plain parameter (no default) and declares no generic parameters or bounds.
  The input/output `ast::…` types are not compared (stage 1 leaves them
  opaque), so `examples/macros/macros.xulo` stays accepted.
  `reject/macro_no_param.xulo`, `reject/macro_two_params.xulo`, and
  `reject/macro_generic.xulo` pin the diagnostics.
- Stage 1's checker now checks a `#[test]`'s shape (`E0110`): a test takes
  no parameters, return type, generics, or `pub`; a method cannot be a test;
  and only `should_fail`, `should_panic`, `skip`, and `timeout` are accepted as
  options (at most one expectation and one timeout, `skip` alone).
  `reject/test_with_parameter.xulo` and `reject/test_bad_option.xulo` pin the
  diagnostics. A `timeout` value is not inspected (the parser drops it).
- Stage 1's checker now checks `#[derive(…)]`: a second `#[derive(Debug)]`
  on one type is `E0805`, deriving on a function/impl/trait/type alias/const is
  `E0109`, and deriving on a generic struct/enum is `E0112`. The function-only
  attributes `#[macro]`, `#[macro_attr]`, `#[macro_derive]`, and `#[test]` are
  also `E0109` on a struct/enum/impl/trait/alias/const. An unknown attribute
  name (`E0108`), an unknown derive macro (`E1005`), and a `#[test]`/`#[macro]`
  shape error (`E0110`/`E1010`) stay lenient.
  `reject/derive_duplicate.xulo`, `reject/derive_on_function.xulo`,
  `reject/derive_generic_type.xulo`, `reject/macro_on_struct.xulo`, and
  `reject/test_on_struct.xulo` pin the diagnostics.
- Stage 1's checker now rejects duplicate declarations (`E0003`): a struct
  field name, an enum member name, a function name, a `const` name (including a
  function/const collision), and a free function's parameter name. Methods may
  repeat a parameter name, and duplicate generic parameters remain accepted,
  matching stage 0. `reject/duplicate_*.xulo` pin the diagnostics.
- Stage 1's checker now models `unit` as a bottom-like "no value": it can
  stand in any value position (`let n: number = print(1)` is accepted), while a
  real value cannot satisfy a `unit` expectation. A `match`'s first arm fixes
  its type, a later `unit` arm is ignored, and two value arms must unify
  (`E0211`), so a tail `match` is now checked against the return type too.
  `reject/return_tail_match_mismatch.xulo` and
  `reject/unit_return_tail_match.xulo` pin the diagnostics.
- Stage 1's checker now checks a function/method body's tail expression
  against the declared return type (`E0003`). A statement-ending body (`unit`
  tail), `main`, and an unmodeled tail stay lenient.
  `reject/return_tail_mismatch.xulo` and
  `reject/method_return_tail_mismatch.xulo` pin the diagnostics.
- Stage 1's checker now models a function's value form: a function with a
  `const` parameter has none (`E0216`), and a generic function's value carries
  its type parameter, so a call through it is `E0204` (`not a function`).
  Binding a plain function and calling it still works.
  `reject/const_fn_as_value.xulo` and `reject/generic_fn_as_value.xulo` pin the
  diagnostics.
- Stage 1's checker now checks object destructuring: `let { … }` needs an
  object literal, a struct, or a map (`E0003` otherwise), and a repeated field
  name is `E0003` (`duplicate field name`). A map binds its value type.
  `reject/destructure_object_non_object.xulo` and
  `reject/destructure_object_duplicate.xulo` pin the diagnostics.
- Stage 1's checker now checks a tuple `let` pattern's arity: it needs a
  tuple of exactly its element count (`E0219`), and a non-tuple initializer is
  `E0003`. `reject/destructure_arity.xulo` and
  `reject/destructure_not_tuple.xulo` pin the diagnostics.
- Stage 1's checker now checks what `print`/`println` can render (`E0212`).
  A base/prelude type renders; a user struct/enum needs `Display` or `Debug`
  (a `#[derive(Debug)]` is read from the declaration); otherwise an enum's
  output-table row renders when every payload renders; lists, maps, sets,
  optionals, tuples, unions, and anonymous objects are scanned structurally.
  `reject/print_struct_no_form.xulo` and `reject/print_nested_struct.xulo` pin
  the diagnostics.
- Stage 1's checker now checks `str(x)` and a template's `${x}` string form
  (`E0212`): base types, tuples, unions, function values, and generic
  parameters render; `null`, optionals, `List`/`Map`/`Set`/`Array`, and a local
  struct/enum without an `impl Display` do not. A strict `has_display_impl`
  lookup answers only for a declared impl (the prelude `Display` contract is
  not assumed). `reject/str_no_display.xulo`,
  `reject/str_optional.xulo`, and `reject/template_no_display.xulo` pin the
  diagnostics.
- Stage 1's checker now validates the right side of `is` / `is not`: a type
  with no runtime tag (a list/map/set/array instance, tuple, function type, or
  generic instance) is `E0222` "is not testable", and the tested type must fit
  the subject (`number` does not fit `string`), with stage 0's permissive
  optional cascade (`number?` still fits `number`).
  `reject/is_not_testable.xulo` and `reject/is_does_not_fit.xulo` pin the
  diagnostics.
- Stage 1's checker now checks an `Array<T, N>` literal's length in a `let`
  annotation: a literal `N` must match the written elements (`E0815`), and an
  `N` that is a const parameter cannot be checked statically (`E0818`). A
  non-literal initializer keeps the partial model.
  `reject/array_literal_length.xulo` and
  `reject/array_literal_const_length.xulo` pin the diagnostics.
- Stage 1's checker now rejects a struct whose field stores it back inline
  (`struct A { a: A }`, a mutual pair, a tuple element, or a union member) as
  `E0113` (`type A has a cyclic field definition`). `T?`, `List`/`Map`/`Set`/
  `Array`, function types, and enums are indirections and stay legal.
  `reject/cyclic_field.xulo` pins the diagnostic.
- Stage 1's checker now rejects an `impl<const N: int>` whose const parameter
  does not occur in the implemented type (`E0817`), and binds the impl's and
  method's const parameters as `number` values inside the method body, so
  `impl<const N: int> Arr<N> { fn size(self): number { N } }` checks.
  `reject/impl_unused_const_param.xulo` pins the diagnostic.
- Stage 1's checker now checks a type application's arity: `List<T>`,
  `Map<K, V>`, `Set<T>`, `Array<T, N>`, the prelude `Result<T, E>`, and user
  structs/enums/aliases must write exactly their declared number of generic
  arguments (`E0230`); a type parameter takes none. A user `enum Result<…>`
  keeps its own declared arity. `reject/type_arity_builtin.xulo`,
  `reject/type_arity_struct.xulo`, and `reject/type_param_args.xulo` pin the
  diagnostics.
- Stage 1's checker now rejects a duplicate type name: `struct`, `enum`,
  `type`, and `trait` share one namespace per module, so a repeated name is
  `E0003` (`type X is already defined`); different modules may reuse a name.
  `reject/duplicate_type_names.xulo` pins the diagnostic.
- Stage 1's checker now validates trait declaration and implementation
  consistency: a `trait` may not declare generic parameters (`E0810`), and the
  same `(trait, type, method)` cannot be implemented twice (`E0805`).
  `reject/trait_generic_params.xulo` and
  `reject/duplicate_trait_method.xulo` pin the diagnostics. Inherent methods
  may still be redeclared, matching stage 0.
- Stage 1's checker now validates trait implementation conformance: every
  `impl Trait for Type` must provide all of the trait's methods (`E0802`), it
  may not define a method the trait does not declare (`E0804`), and each
  method's arity, parameter types, and return type must match the declaration
  (`E0803`). `reject/trait_signature_mismatch.xulo`,
  `reject/trait_missing_method.xulo`, and `reject/trait_extra_method.xulo`
  pin the diagnostics.
- Stage 1's checker now registers `impl Trait for Type` methods on `Type`
  (matching the backend's dispatch), so their bodies are checked with `self`
  bound to the implementing type and `recv.method()` resolves alongside
  `Trait::method(recv)`. Method lookup during the body check is owner-aware,
  so two types may share a method name. `xuloc/corpus/accept/traits.xulo`
  covers both call forms.
- Stage 1's checker now registers trait method signatures: `Area::area(recv)`
  returns the trait's declared type (and takes the receiver as its first
  argument), so `let n: number = Area::area(rect)` is checked. Trait impl
  bodies and dispatch verification stay outside the pass.
  `xuloc/corpus/accept/traits.xulo` covers two traits;
  `reject/trait_return_mismatch.xulo` pins the mismatch.
- Stage 1's parser keeps an `impl<T, …>` parameter list, and the checker now
  instantiates `impl<T> Type<T>` methods: the receiver type supplies `T` for
  the method's parameter and return templates (`Box<int>.get()` returns
  `number`), and method-level parameters infer from the call arguments.
  `xuloc/corpus/accept/generic_methods.xulo` pins the behavior.
- Stage 1's checker now instantiates user-defined generic structs:
  `Palette<int>` substitutes field types (`items: List<int>`) on reads and in
  constructor arguments, constructor calls infer the struct's type parameters,
  generic inherent methods remain callable, and assignability compares the
  arguments structurally. `xuloc/corpus/accept/generic_structs.xulo` covers
  construction, fields, and an `impl<T>` method.
- Stage 1's checker now instantiates user-defined generic enums:
  `Option<int>` keeps its payload types through `Option::Some(1)`,
  `Option::None`, and `match` bindings; constructor arguments infer the enum's
  type parameters, and assignability compares generic arguments structurally.
  `xuloc/corpus/accept/generic_enums.xulo` covers inference and binding.
- Stage 1's checker now infers type arguments for generic function calls from
  the actual arguments (`first([1, 2])` returns `number`,
  `twice("x")` returns `List<string>`), while an unresolved parameter stays
  `unknown`. Signature templates keep `$T$` placeholders and substitution is
  applied to the return type. `xuloc/corpus/accept/generics.xulo` covers
  typed generic calls; `reject/generic_call_mismatch.xulo` pins the mismatch.
- Stage 1's checker now carries `Result<T, E>` payload types instead of
  treating every `Result` as opaque: `type_of`, `assignable`, `Result::Ok` /
  `Result::Err` constructors, and `match` bindings use the instantiated
  ok/error types, and postfix `?` yields the ok type (`E0217` when the operand
  is neither `T?` nor a `Result`). Tuple types are assignable element-wise.
  `xuloc/corpus/accept/results.xulo` covers typed `?` and payloads;
  `reject/try_non_result.xulo` pins the diagnostic.
- The stage 1 checker is now modular: `xuloc/src/checker.xulo` keeps the result
  and signature records, the `Checker` state, and the `check` entry point,
  while the passes live in `xuloc/src/checker/` (`ck_util`, `ck_diag`,
  `ck_module`, `ck_types`, `ck_decls`, `ck_stmt`, `ck_expr`). Each pass is a
  free function taking the checker state, matching the backend's procedural
  split, because Xulo methods cannot cross module boundaries. Behavior is
  unchanged; the self-parse test now walks `xuloc/src/` recursively.
- The conformance triage now classifies the 13 examples that write statements at
  module scope as **fragments that assume a function body**, not as a
  module-scope-statement parser gap: `spec/grammar.md` defines `Program` as
  `{ HeaderItem } { Declaration } [ Entry ]`, so module scope holds
  declarations only. The fix is a self-contained corpus that wraps the snippet,
  tracked on the `crates/xulo-cli/tests/` side.
- The AOT differential now accepts `@aot-failure-shape <platform>:` (T13 option
  c). Examples that declare it must fail on both paths with the same normalized
  runtime message; stdout and diagnostic decoration are not compared, so the
  interpreter keeps its `error[E0006]` + source snippet and the native binary
  keeps `panic: …`. `errors/division_by_zero.xulo` and
  `errors/runtime_failure.xulo` use the directive instead of `@no-aot`.
  Regression:
  `crates/xupm/tests/aot_differential.rs::failure_shape_normalizes_both_renderings`.
- The `README` and `learn/book` guide now describe the UI-less 0.2.0 language:
  `mod` / `use` / `pub use` instead of `import ... from`, `Result<T, E>` and `?`
  instead of `try` / `catch` / `throw`, the specification's 61-keyword and
  reserved-word tables, `int`/`float`/`number` distinctions, and the current
  stage 1 self-hosting status.
- The formatter/editor token layer now classifies exactly the specification's
  closed keyword set and reserved list (spec `lexical-structure.md`):
  `print`/`println` are ordinary prelude names, `try`/`catch`/`throw`/
  `import`/`from` lex as identifiers, and `defer`/`move`/`self`/`spawn`/
  `super` are keywords rather than reserved words.

### Added

- Stage 1's checker now honors default parameters: a call may omit trailing
  defaulted arguments, so `examples/functions/params.xulo` reports
  `no errors`.
- Stage 1's checker now treats bare names bound by an external `use` path
  (`use std::http::{Request, Response}`, `use std::os::exec_path`) as opaque,
  and a named function used as a value gets its `fn(...)->...` type.
  `examples/std/http.xulo` reports `no errors`; the example check baseline
  drops from 2 to 1 (only the intentional `errors/type_error.xulo` remains).
  `xuloc/corpus/accept/imports.xulo` pins external group imports and function
  values.
- Stage 1's checker now skips macro definition bodies (`#[macro]`,
  `#[macro_attr]`, `#[macro_derive]`), treats a macro invocation as `unknown`,
  and keeps unresolved names opaque when a macro is declared (a macro may
  generate functions, types, or members). `examples/macros/macros.xulo`
  reports `no errors`; the example check baseline drops from 3 to 2.
- Stage 1's checker now treats generic type/const parameters (`T`, `const N:
  int`) as `unknown` instead of unknown types, binds const parameters in the
  body, and accepts `trait` declarations with trait dispatch left opaque.
  `examples/functions/generics`, `types/generics_impl`, and
  `types/trait_shapes` report `no errors`; the example check baseline drops
  from 6 to 3. `xuloc/corpus/accept/generics.xulo` pins the behavior.
- Stage 1's checker now models `extern "C"` declarations: the `as` alias is
  the local binding, a declaration without a return type is `unit`, `Ptr` is
  an opaque address type, and an optional `Ptr?` parameter may be omitted.
  `examples/ffi/ffi.xulo` reports `no errors`; the example check baseline
  drops from 7 to 6. `xuloc/corpus/accept/extern.xulo` and
  `reject/extern_argument.xulo` pin the behavior.
- Stage 1's checker now models `async`/`await`, `spawn` (default, thread,
  process, and `on(target)`), `lock`, `shared`, and the service `reply`
  intrinsic. `examples/concurrency/async_tasks`, `spawn_lock`, and
  `testing/test_functions` now report `no errors`; the example check baseline
  drops from 10 to 7. `xuloc/corpus/accept/concurrency.xulo` pins the behavior.
- Stage 1's checker now models union types (`A | B`), `is`/`is not` tests and
  branch narrowing, heterogeneous literals as `List<unknown>`, and external
  glob imports (`use std::fmt::*`) as opaque. A statement-position `match` may
  mix arm types. `examples/types/aliases`, `std/fmt`, `std/json`, and
  `std/io_extra` now report `no errors`; the example check baseline drops from
  14 to 10. `xuloc/corpus/accept/unions.xulo` and
  `reject/union_mismatch.xulo` pin the behavior.
- Stage 1's checker now models function types (`fn(A, B)->R`), function
  literals, and arrow closures: parameters and the declared return type are
  checked, captures see the enclosing scope, and values can be called through
  any expression (`fs[0]()`, `make()(1)`). `examples/functions/closures_hof`
  and `examples/std/regex` now report `no errors`; the example check baseline
  drops from 16 to 14. `xuloc/corpus/accept/closures.xulo` pins the behavior.
- Stage 1's checker now models `Map<K, V>`, `Set<T>`, and `Array<T, N>`:
  annotation and literal types, the `Map`/`Set` members (`size`, `get`, `set`,
  `has`, `remove`, `keys`, `values`, `entries`, `insert`), `Set::from_list` and
  `Array::filled<T, N>`, key/value indexing, iteration over map keys and set
  elements, and list/object spread. `examples/collections/*` and the new
  `xuloc/corpus/accept/collections.xulo` pin the behavior end to end; the
  example check baseline drops from 20 to 16 failures.
- Stage 1's checker now treats `Result`/`Error` as prelude types and models
  `try`, `await`, block and assignment expressions, ranges (`a..<b`, `a..=b`),
  optional chaining (`?.`), and `!= null` / `== null` narrowing. `unknown`
  operands are accepted instead of flagged. This moves `for`, optional
  chaining, propagation, and several `std` examples to `no errors`;
  `xuloc/corpus/accept/results.xulo` pins builtin `Result`/`Error` end to end.
- Stage 1's C backend now lowers tuple positional members (`p.0` reads and
  writes, plus `p?.0` through `xr_index_opt`). `examples/types/tuples.xulo`
  builds and runs with stage 1 and is pinned in `stage1_build`.
- Stage 1's C backend now applies defaults and named arguments for direct user
  function calls, so `examples/functions/params.xulo` builds and runs
  (`2 / 20 / hi! / hey? / shared`) and is pinned in `stage1_build`.
- Stage 1's checker now models inherent `impl Type` methods: `self` is bound
  to the owner type, method bodies are checked, and method calls validate
  arity and arguments (including chains). Optional struct fields may be
  omitted, typed object literals are checked against their struct, and struct
  patterns bind their fields. `examples/types/structs.xulo` now reports
  `no errors`; `xuloc/corpus/accept/methods.xulo` is pinned end to end.
- Stage 1's checker now expands simple `type` aliases (including module
  aliases imported through `use type`/`use`), with on-demand expansion and a
  cycle guard. `xuloc/corpus/accept/aliases.xulo` is checked by both compilers
  and built/run by stage 1; `xuloc/corpus/reject/alias_mismatch.xulo` pins the
  `E0201` mismatch.
- Stage 1's checker now models tuples: `(T1,T2)` types, tuple literals,
  positional reads (`p.0`), tuple member assignment, and tuple destructuring.
  `examples/basics/bindings.xulo`, `examples/patterns/destructuring.xulo`, and
  `examples/types/tuples.xulo` now report `no errors`.
- Stage 1's checker now models untyped object literals with an anonymous
  shape, so `${user.name}` and `user.age` are checked instead of rejected;
  object destructuring binds fields from that shape, while tuple destructuring
  binds `unknown`. `examples/basics/templates.xulo` now reports `no errors`,
  a spread or other form that needs an expected type stays `complete = false`,
  and `examples/basics/bindings.xulo` still builds through stage 1.
- Stage 1's checker now checks template expressions (every `${…}` is
  type-checked, the template is a `string`) and binds generic-enum payload
  names to `unknown` so the arm body still checks. This lets
  `examples/types/enums_match.xulo` report `no errors` while staying
  `complete = false`, and `xuloc/corpus/accept/enums.xulo` now builds and runs
  a template interpolation end to end.
- Stage 1's checker now models non-generic enums and `match`: payload-free
  variant values, payload variant constructors, payload bindings, literal,
  type, binder, wildcard, and guard patterns, and arm result unification.
  `xuloc/corpus/accept/enums.xulo` is checked by both compilers and built/run
  by stage 1; generic enums stay `unknown`/incomplete rather than becoming
  false errors.
- Stage 1's checker now models simple structs: field types, constructors with
  named or positional fields, and member reads. Struct names resolve through
  the module tree, signatures and field types are resolved after `use`
  statements, and `use type` from an opaque/file-backed module becomes a
  foreign type whose operations stay unchecked (`complete = false`) rather
  than becoming false errors. `xuloc check examples/modules/visibility/main.xulo`
  and `examples/modules/imports/main.xulo` now report `no errors`. Regressions:
  `xuloc/corpus/accept/modules.xulo` (a module struct) and
  `xuloc/corpus/reject/struct_field_mismatch.xulo`.
- Stage 1's checker now models inline modules: it collects a module namespace,
  resolves `use` aliases/groups/globs, `pub use` re-exports, and `super`/`self`
  paths, and checks module bodies. `xuloc check examples/modules/inline/main.xulo`
  reports `no errors`, a module-body type error is reported with its stage 0
  code (`E0203`), and a file-backed module stays opaque (`complete = false`)
  instead of becoming a false "not found". Regression corpus:
  `xuloc/corpus/accept/modules.xulo` and
  `xuloc/corpus/reject/module_return_mismatch.xulo`.
- Stage 1's C backend now keeps module namespaces instead of flattening them.
  Every file-backed or inline `mod` gets a scope, its functions and constants
  get module-mangled C symbols (`f_5inner6detail_quadruple`), and path/name
  resolution walks the module tree through `self`, `super`, `use` aliases,
  groups, globs, and `pub use` re-exports. Nested inline modules no longer
  collide in the generated C (`examples/modules/inline/main.xulo` is pinned in
  `crates/xupm/tests/stage1_build.rs`), and stage 1 still self-hosts.
- Stage 1's C backend now lowers `std::http` over a new `runtime_http.inc`:
  `listen`/`serve` with a function-value handler, `fetch`/`request` clients,
  and the `Server`/`Request`/`Response` field tables with case-insensitive
  header lookup, exact query/form lookup, percent decoding, and the
  `Response.text`/`Response.json` shorthands. The backend also lowers named
  functions used as values (`logging(route)`) as forwarding closures and
  static dot calls (`Response.text`). `examples/std/http.xulo` now compiles
  and matches the interpreter byte for byte, including its self-launched
  server, three client exchanges, and the captured server log. Stage 1 build
  coverage reaches 61 of 66 example files.
- Stage 1's C backend now lowers the full `std::process` surface: `run`,
  `exec`, and `launch` with optional input and timeout; the `Command`
  `shell`/`direct` constructors and pure `input`/`cwd`/`env`/`timeout`
  setters; and `Child::wait`/`kill`/`pid`. Both streams are captured
  separately and decoded lossily, a budget kills an overrun child, and a
  spent handle refuses a second `wait`/`kill`. POSIX uses fork/exec with a
  non-blocking drain; Windows uses `CreateProcess` and `WaitForSingleObject`.
  Windows stdout/stderr now run in binary mode so captured CRLF text and the
  program's own lines match stage 0 byte for byte.
  `examples/std/process.xulo` builds (and runs on Unix); a cross-platform
  regression covers shell `run`, `Command::shell().run()`, `launch`/`wait`,
  and a spent handle. Stage 1 build coverage reaches 60 of 66 example files.
- Stage 1's C backend now lowers `extern "C"` imports and exported
  `pub extern "C" fn` bodies. The parser records import signatures, and calls
  convert arguments by the declared ABI type (integers, `usize`/`isize`,
  `f32`/`f64`, `bool`, `unit`, and opaque `Ptr`/`Ptr?` values), match named
  arguments by parameter name, and convert the return value back to a tagged
  value. `examples/ffi/ffi.xulo` now compiles and matches the interpreter;
  stage 1 build coverage reaches 59 of 66 example files.
- Stage 1's C backend now lowers `std::net` over a new `runtime_net.inc`:
  opaque handles with listener/stream kinds, TCP listen/connect/accept,
  read/write with optional millisecond timeouts, shutdown/shutdown_write,
  close, and local/peer addresses over IPv4/IPv6 and DNS names. Windows
  builds link `ws2_32`, and the runtime carries Winsock and POSIX socket
  paths. `examples/std/net.xulo` and `examples/std/net_shutdown.xulo` now
  compile and match the interpreter byte for byte; a regression test covers
  handle validation, the read-size domain, wrong-kind handles, and a second
  close. Stage 1 build coverage reaches 58 of 66 example files.
- Stage 1's C backend now lowers `std::regex` over a new `runtime_regex.inc`:
  a backtracking engine for literals, `.`, classes and escapes, groups
  (numbered, named, non-capturing), alternation, greedy/lazy and counted
  repetition, anchors, and the `i`/`g`/`m`/`s`/`u` flags; `RegExp::compile`
  returns `Result<RegExp, RegexError>` with the engine's parse-error text.
  `test`/`find`/`find_all`, `RegexMatch.group`, `string.replace` (templates
  and closures), and `string.split` are lowered. `examples/std/regex.xulo`
  now compiles and matches the interpreter byte for byte; a regression test
  adds alternation order, empty matches, dotall, multiline, lazy/counted
  repetition, named groups, word boundaries, and Unicode indices. Stage 1
  build coverage reaches 56 of 66 example files.
- Closures now box pattern bindings and capture only bindings in live scopes.
  This fixes a latent bug exposed by match-heavy programs: pattern bindings
  were declared as plain values while reads used cells, and locals from
  closed sibling scopes leaked into later closure capture lists.
- Stage 1's C backend now lowers `lock`, `spawn`, services, and the `Task`
  combinators in the compiled model: `lock target { … }` evaluates its block,
  a spawn block runs immediately (so `await` stays the identity), and
  `spawn.process Type { … }` builds a `Type` instance whose `send` dispatches
  to `on_message` and whose `stop` is a no-op. `Task::all`/`resolve`/`race`/
  `timeout` read already-settled values, and `reply` is the handler's value.
  `examples/concurrency/spawn_lock.xulo` now compiles and matches the
  interpreter byte for byte, including repeated service messages. Stage 1
  build coverage reaches 55 of 66 example files.
- Stage 1's C backend now lowers const generic parameters: the parser marks
  `const N: int` as `ConstGenericParam`, call sites append explicit const
  arguments (a literal or an enclosing const parameter) after the value
  arguments, and the function body binds each one as a local. `Array::filled`
  accepts such a parameter as its length. `examples/types/generics_impl.xulo`
  now compiles and matches the interpreter; a regression test covers
  const-only, mixed type/const, and const-length array construction. Stage 1
  build coverage reaches 54 of 66 example files.
- Stage 1's C backend now lowers `std::fmt::format` over a new
  `runtime_fmt.inc`, including every verb (`v`/`s`/`q`/`t`/`c`, the integer
  and floating-point verbs), the flag/width/precision vocabulary, the
  `Display`/`Debug` consultation for user structs (with a `Format` carrying
  `precision` and `alternate`), `#[derive(Debug)]` fallback, and the
  qualified, imported, and aliased call forms. `examples/std/fmt.xulo` now
  compiles and matches the interpreter byte for byte; a regression test adds
  rounding, negative zero, alternate forms, quoting, multibyte width, and the
  extreme integer cases. Stage 1 build coverage reaches 53 of 66 example
  files.
- Stage 1's C backend now lowers `defer`: each block keeps a registration
  list, and its operands run in reverse registration order when the block
  leaves through fallthrough, `return`, `break`, `continue`, or `?`, after the
  block's value is determined. Nested blocks run innermost first, and a
  `panic` still stops before any defer runs. `examples/functions/defer.xulo`
  now compiles and matches the interpreter byte for byte; a regression test
  also covers loop `continue`/`break`, `?` propagation, nested blocks, and
  block-expression values. Stage 1 build coverage reaches 52 of 66 example
  files.
- Stage 1's C backend now lowers closures: function literals and arrow
  closures, first-class function values called through any expression,
  captured bindings (boxed into shared heap cells, so mutable captures and
  returned closures keep working), and nested closures. The bootstrap runtime
  gains an `XT_FN` value and a generated `xr_closure_dispatch` that maps a
  closure id to its body; a function value renders as `<function>` like stage
  0. `examples/functions/closures_hof.xulo` and `examples/types/aliases.xulo`
  now compile and match the interpreter, so stage 1 build coverage reaches 51
  of 66 example files, and both are pinned in the lowered-example test.
- Stage 1's C backend now lowers `std::time`: the wall and monotonic clocks,
  `sleep`, and the UTC calendar (`format`, `parse`, `parts`, `from_parts`,
  `weekday`) over a `runtime_time.inc` module that uses pure integer date
  arithmetic, so it does not depend on the host time zone or locale.
  `examples/std/time.xulo`, `math_time.xulo`, and `std.xulo` now compile and
  match the interpreter byte for byte. Stage 1 build coverage reached 49 of 66
  example files before the `std::io` readers landed.
- Stage 1's C backend now lowers the rest of `std::io`: the two tty probes and
  the three stdin readers (`read_line`, `read`, `read_n`) over a new
  `runtime_io.inc`. The readers decode strict UTF-8, report the first invalid
  byte's offset, distinguish `Ok(null)` at end of input from `Ok("")`, and
  `read_n` keeps an incomplete trailing scalar for the next call.
  `examples/std/io_extra.xulo` now compiles and matches the interpreter on
  stdout and stderr, so stage 1 build coverage reached 50 of 66 example files
  before closures landed. `examples/std/io.xulo` is now pinned alongside it.
- Stage 1's C backend lowers postfix `?` (propagating `Result::Err` with a
  `return`), `Error("…")`, assignment in expression position (`a = b = 3`),
  `shared` as a pass-through unary, and `Array::filled<T, N>` with a literal
  length. Call-site type arguments are dropped because the backend is
  dynamically typed, and Xulo's `\u{…}` escapes are translated to C's
  `\uXXXX`/`\UXXXXXXXX` form. The bootstrap runtime now expands `%g` exponent
  notation to plain decimal, so `1000.0` prints like stage 0. The stage 1
  build coverage test pins `basics/lexical.xulo`, `errors/propagation.xulo`,
  and `collections/arrays.xulo` end to end.
- Stage 1's parser now accepts the whole example corpus, so
  `crates/xulo-cli/tests/stage1_examples_baseline.tsv` is empty (66 files, no
  lexer or parser gaps). It gained postfix `?` with the specification's
  ternary/postfix disambiguation, arrow closures, call-site type arguments,
  literal types, tuple position chains (`p.0.1`), right-associative chained
  assignment, function-macro calls (bodies are skipped as token trees), `lock`,
  `spawn`, and service spawn. Binary operators were rewritten as a
  precedence-climbing loop, which keeps deeply nested `match` expressions
  (`std/net.xulo`, `std/http.xulo`) under the interpreter's 128-call limit.
  Regressions: `xuloc/src/tests.xulo::parses_postfix_propagation_beside_ternary`
  and the other parser tests there;
  `crates/xulo-cli/tests/stage1.rs::stage1_example_corpus_tracks_baseline`.
- Struct deconstruction in `match` (`Point(x, y)`) now works on all three paths:
  the checker validates the struct type and field count and binds each field
  with its declared type, the interpreter deconstructs the object by
  declaration order, and the AOT backend reads the fields through `ObjectGet`.
  The grammar gate's last `error-only:` row (`examples/coverage.tsv`,
  `StructPattern`) now points at `examples/types/structs.xulo`. Nested patterns
  inside a struct slot (`Shape::Dot(Point(x, y))`) remain unsupported and are
  rejected with a clear diagnostic.
- `examples/std/` now covers the 38 standard-library members the grammar gate
  could not see: `math_extra.xulo` (trig/log/`trunc`/`clamp`/`sign`, the integer
  bit ops, `random`), `fs_extra.xulo` (temporary creators, exclusive create,
  byte append, times/mode, `realpath`), `io_extra.xulo` (`eprint`, the tty
  probes, the EOF reads), `net_shutdown.xulo` (`sock_shutdown`), `exit` in
  `process.xulo`, and a `split` example in `regex.xulo`. Every one builds
  natively and prints what the interpreter prints.
- `crates/xulo-cli/tests/examples.rs::std_members_are_exercised_by_the_corpus`
  keeps that coverage honest: it walks every row of
  `std-spec/signature-index.md`, ignores comments, exempts `type …` rows, and
  fails when a callable member has no `std::<module>::<member>` call (or
  `.method(` for the `string.*` pseudo members). It skips when the `std-spec`
  submodule is not checked out.

### Fixed

- A `const` initializer is now checked as a constant expression. A call is
  `E0210` ("const initializer is not a constant expression"), and constant
  arithmetic reports `E0210` for division/remainder by zero, integer overflow,
  a negative exponent, or a shift amount outside `0..64`; references to another
  `const` and arithmetic/comparison over constants stay legal. Float constant
  arithmetic keeps IEEE-754 semantics. Regression:
  `crates/xulo-semantic/tests/semantic_tests.rs::const_initializer_must_be_a_constant_expression`.
  This clears the two `const` divergences from the spec baseline (44 known,
  67 of 111 pass).
- The conformance runner no longer passes rejected examples vacuously. It now
  strips an inline `// error[E…]` annotation from the staged source, keeps a
  fully-commented statement's trailing annotation as a comment, inserts a
  rejected line at the position left after earlier rejected lines are removed,
  and reads codes only from diagnostic headers instead of echoed snippets. The
  fix cleared 6 cases, exposed 19 masked divergences (now triaged in
  `spec_conformance_baseline.tsv`: 46 known, 65 of 111 pass), and the parser now
  accepts the pinned examples' prefix parameter mode (`fn watch(mut xs: …)`)
  and a brace map's string key (`{ "a": 1 }`). A default integer literal above
  `u64::MAX` is now `E0209`. Regression:
  `crates/xulo-cli/tests/spec_conformance.rs` (three runner tests) and
  `crates/xulo-semantic/tests/semantic_tests.rs::default_integer_literal_above_u64_max_is_e0209`.
- Stage 1's C backend now matches the stage 0 runtime on the last four
  drift-governance deviations (D-01–D-04). Integral `+`/`-`/`*`, `/`, `%`,
  `**`, and unary `-` are checked and fail with `panic: integer overflow`
  instead of wrapping or hitting C UB; runtime failures print stage 0's
  `panic: <message>` prefix; floats keep the plain-decimal shortest form
  (`1e300`, `1e-300`, `1e21`); `u64` annotations and integer literals above
  `i64::MAX` are rejected with `E0005` instead of being mis-tagged as `int`.
  Windows C builds also link `advapi32` explicitly (the runtime's
  `GetUserNameA` call previously depended on the host linker's defaults), and
  the Windows runtime includes `<process.h>` for `_getpid`.
  Regression:
  `crates/xupm/tests/stage1_build.rs::stage1_c_backend_traps_like_the_stage0_runtime`,
  `::stage1_c_backend_matches_stage0_float_formatting`, and
  `::stage1_rejects_u64_in_the_bootstrap_subset`.
- Windows `extern "C"` FFI now works end to end. The interpreter resolves a
  symbol through the process's loaded modules (`GetProcAddress`, falling back to
  the executable and UCRT) instead of returning an "unsupported" error; the JIT
  already resolved through cranelift-jit's Windows lookup, and AOT leaves the
  import to the linker so it binds the UCRT. `examples/ffi/ffi.xulo` no longer
  carries `@no-aot windows` / `@no-run windows`, so the AOT differential covers
  it on every host. Regression: `crates/xulo-runtime/tests/ffi_tests.rs` and
  `crates/xulo-compiler/tests/ffi_codegen_tests.rs` (both un-gated from Unix).
- Both engines now enforce the `f32` format (T12). The interpreter carries
  `Value::Float32`/`Num::Float32` and rounds binding annotations, parameters,
  returns, and every f32 arithmetic result; the AOT backend rounds f32
  bindings, parameters, returns, struct fields, and f32 operations through
  `xulo_round_f32`. `let o: f32 = 0.8` now prints
  `0.800000011920929` on both paths, and `1.0 / 3.0` in f32 prints
  `0.3333333432674408`. `types/float_math.xulo` covers values that differ
  between binary32 and binary64. Regression:
  `crates/xulo-runtime/tests/type_system.rs::f32_rounds_at_binding_and_arithmetic`
  and
  `crates/xulo-compiler/tests/codegen_tests.rs::test_codegen_fixed_width_float_annotations_print_as_floats`.
- AOT: `spawn` / `lock` / service now lower. The compiled concurrency model is
  synchronous: a spawn block runs immediately (so `await` is the identity),
  `lock name { … }` evaluates its block, `spawn.process Type { … }` builds a
  deep-copied service state and calls the compiled `on_message` on `send`, and
  `reply(v)` records the value `send` returns. This matches the interpreter's
  eager async model for the checked forms. `concurrency/spawn_lock.xulo` no
  longer carries `@no-aot`. Regression:
  `crates/xulo-compiler/tests/aot_syntax_coverage_tests.rs::spawn_lock_and_services_follow_the_compiled_model`.
- AOT: dynamic trait dispatch through a generic parameter now works. Struct
  construction registers the source type name alongside the value-category
  marker (and copies preserve it), and `dyn:{Trait}:{method}` picks the
  registered `impl_{Trait}_{Type}_{method}` by testing the receiver's runtime
  struct/enum name (primitive impls use the runtime tag). This covers
  `Area::area(x)` with `x: T`, generic `impl`s such as `Box2<T>`, and inherent
  methods that loop over a `List<T>`. `types/generics_impl.xulo` no longer
  carries `@no-aot`. Regression:
  `crates/xulo-compiler/tests/trait_dispatch_codegen_tests.rs::generic_trait_dispatch_runs`.
- AOT: match guards, or-patterns, numeric range patterns, and type patterns now
  lower instead of being rejected. Guards run after the pattern's bindings; an
  or-pattern tests each alternative before one shared arm body; ranges compare
  numbers (and strings) with the same semantics as the interpreter; type
  patterns test the runtime tag and enum type name. Direct calls now pass the
  runtime tags of dynamic (`unknown`/unannotated/union/optional) arguments, so
  `bool`/`int` patterns distinguish values that share the `0`/`1` slot.
  `patterns/match_patterns.xulo` no longer carries `@no-aot`. Regression:
  `crates/xulo-compiler/tests/aot_syntax_coverage_tests.rs::match_guards_or_ranges_and_type_patterns`.
- AOT: `defer` now lowers to a per-block queue instead of being rejected. The
  operand runs in reverse registration order when its block exits, including
  before `return` and `?` propagation, and on loop `break`/`continue`; nested
  blocks, closures, and match arm blocks drain their own queues.
  `functions/defer.xulo` no longer carries `@no-aot`. Regression:
  `crates/xulo-compiler/tests/aot_syntax_coverage_tests.rs::defer_runs_at_block_exit_in_reverse`
  and `::defer_runs_on_break_continue_and_return`.
- AOT: nested tuple positional access (`nested.0.0`) now resolves the element
  type through every level, and a tuple returned from or passed to a function
  keeps its array tag instead of printing as a raw pointer. `types/tuples.xulo`
  no longer carries `@no-aot`. Regression:
  `crates/xulo-compiler/tests/aot_syntax_coverage_tests.rs::nested_tuple_access_and_tuple_pass_return`.
- AOT: `+` on a string or list bound from an enum payload no longer goes
  through the dynamic-number path. `match std::fs::read(p) { Result::Ok(dir) =>`
  used to hand a float to `xulo_string_concat`, so `dir + "/file"` crashed (or
  concatenated two raw pointers when both operands were payload bindings).
  Regression:
  `crates/xulo-compiler/tests/codegen_tests.rs::test_codegen_string_concat_with_match_payload_binding`
  and `::test_codegen_list_concat_with_match_payload_binding`.
- AOT: user functions now emit as `xulo_fn_<name>`, so a program may define
  `fn read(…)`, `fn listen(…)`, or any other name that libc/Winsock also uses
  without the link failing with `LNK2005: listen already defined`. The entry
  point stays `main` and `pub extern "C" fn` exports keep their declared name.
  Regression: `crates/xulo-compiler/tests/aot_symbols.rs`.
- AOT: `string.split` with a compiled `RegExp` was lowered as a string
  separator, so `"ada, bob".split(re)` split into characters. The intrinsic now
  carries the argument's tag and dispatches to `RegExp::split` for a regex
  payload. Regression:
  `crates/xulo-compiler/tests/regex_codegen_tests.rs::string_split_follows_a_compiled_regexp`
  and `::string_split_accepts_a_separator_string`.

## [0.1.0] - 2026-11-14

First public release, stage 0: the Rust bootstrap toolchain.

### Added

- Native Rust interpreter (`xulo run`) for the core language: literals,
  variables, functions, closures, recursion, control flow, `match`, enums,
  lists, objects, `try`/`catch`, optional chaining, null coalescing, spread,
  `print`/`println`/`str`, `async`/`await`, local `import`/`pub`, and UI
  component syntax.
- CLI (`xulo`) with `run`, `check`, `fmt`, and `repl`.
- `xupm` package manager with native AOT builds through the LLVM 22 backend
  (statically linked LLVM in distribution builds, Cranelift fallback when the
  `llvm` feature is disabled).
- LSP language server (`xulo-analyzer`) with diagnostics, go-to-definition,
  hover, references, outline, formatting, and semantic highlighting.
- Terminal renderer for `main(): View` (`xulo run --render terminal`).
- Language and standard-library specifications in the `spec` and `std-spec`
  submodules (version 0.1.0).
- `install.sh` and a `curl | sh` install path for GitHub Releases, plus
  `install.ps1` for Windows PowerShell.
- Multi-platform release artifacts: Linux x86_64, macOS Intel/Apple Silicon,
  and Windows x86_64.
- MIT license.

### Changed

- Removed the UI examples (`examples/ui.xulo`, `examples/layout.xulo`) and the
  `@xulo/ui` demo shim; the UI language surface and renderers remain available.

### Known limitations

- The Linux release builds `xupm` with statically linked LLVM 22. The macOS
  and Windows stage-0 previews build `xupm` with the Cranelift backend instead
  (no LLVM installation required); install LLVM 22 and build with
  `--features distribution` for the product AOT path on those hosts.
- The interpreter's FFI (`extern "C"`) lookup is Unix-only; Windows returns a
  clear "unsupported" error. AOT FFI is wired for the Windows calling
  convention but is not yet covered by CI.
- The webview and Skia renderers are not part of this release artifact; the
  webview backend also requires the `wasm32-unknown-unknown` target at build
  time.
- The formatter discards comments.
- `@Environment` is not implemented.
- The compiler is a tree-walking interpreter plus an LLVM/Cranelift AOT path;
  self-hosting is not part of stage 0.

[0.1.0]: https://github.com/xulo-lang/xulo/releases/tag/v0.1.0
