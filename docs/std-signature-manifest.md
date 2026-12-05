# 标准库签名清单（F3 设计）

**状态**：已完成（std-spec `f322fec`，xulo `5ce0ed7`；类型 face 由清单生成）；
静态调用诊断仍手写（residual 见 §3.3）。批次 5 增加了
`crates/xulo-semantic/tests/std_manifest.rs`，守住 face 与能力事实来自清单、不漂移。
**日期**：2026-12-04
**范围**：`std-spec` 的机器可读签名清单，以及 `xulo-semantic` 的 std 表生成
**关联**：`docs/stdlib-layering.md` §5.4、§10 Phase 2、F3

---

## 1. 目标

把 `xulo-semantic` 中硬编码的 std 表改为从 `std-spec` 的**机器可读签名清单**
生成/加载，做到：

- 改一个 std 签名只改一处；
- checker 与 `std-spec` 不漂移；
- 清单可被测试和工具消费，而不是解析 Markdown。

## 2. 现状

`crates/xulo-semantic/src/lib.rs` 有两处硬编码：

- `std_face_members(module)`（约行 1799）：每个模块的 glob face，即
  `FaceKind::Value` / `FaceKind::Fn` 的成员名列表。
- `builtin_member(ns, member)`（约行 1581）：每个成员的签名，使用
  `BuiltinTy` / `BuiltinRet` / `BuiltinMember` 小词表（`Number`、`Int`、
  `Float`、`String`、`U64`、`Bool`、`Any`、`Result*Err`、`List*` 等），
  以及 `optional_tail`。

`std-spec/signature-index.md` 是人类可读的 Markdown 表格：

```text
| Member | Signature | Module |
| `abs` | `fn(x: number): number` | `std::math` |
```

它不是机器可读清单；直接解析 Markdown 既脆弱，也无法表达 checker 需要的
`optional_tail`、特殊返回类型和类型成员。

## 3. 目标形态

### 3.1 清单放在 std-spec

新增 `std-spec/signature-manifest.toml`（或 JSON；见 §7），作为单一来源。
`signature-index.md` 由清单生成或与清单做一致性校验。清单覆盖：

- 13 个模块；
- 每个模块的成员：常量、函数、类型；
- 函数的参数类型、返回类型、可选尾参数量；
- 类型的构造/静态成员和实例成员（`RegExp`、`RegexMatch`、`Server`、
  `Request`、`Response`、`Command`、`Child` 等）；
- 模块的 pure/host profile 与能力依赖（与
  `modules/README.md` §1.1 一致）。

示例（TOML 草案）：

```toml
[[module]]
name = "math"
profile = "pure"

[[module.member]]
name = "PI"
kind = "const"
type = "float"

[[module.member]]
name = "abs"
kind = "fn"
params = ["number"]
ret = "number"

[[module.member]]
name = "random_int"
kind = "fn"
params = ["int", "int"]
ret = "int"
```

清单的类型词表有两种选择：

1. **镜像 `BuiltinTy`/`BuiltinRet`**：`params = ["Number"]`、
   `ret = "ResultStrErr"`。映射直接，但把 checker 的内部词表暴露到 std-spec。
2. **使用 Xulo 类型写法**：`params = ["number"]`、`ret = "Result<string, Error>"`。
   更贴近规范，但 checker 需要把清单类型映射到 `BuiltinTy`/`BuiltinRet`，
   并处理 `Result` 的 `E` 参数、`List`、`any`、`Task` 等泛型。

推荐先做 **(2) 的受限子集**：清单写 Xulo 类型，生成器负责映射到
`BuiltinTy`/`BuiltinRet`；无法映射的特例留在 residual 表（§4）。

### 3.2 生成方式

在 `xulo-semantic` 中：

- 通过 `include_str!("../../std-spec/signature-manifest.toml")` 或
  `build.rs` 读取清单；
- 生成 `std_face_members` 的静态表；
- 生成 `builtin_member` 的匹配表（或一个 `phf`/`HashMap`）；
- 保留一个小的 **residual 表** 给无法由清单表达的特例。

`build.rs` 生成 Rust 代码的好处：运行时零解析、类型安全；缺点是清单变更
需要重新构建。对 std 表这种静态数据是可接受的。

### 3.3 特例（residual）

以下保持手写，直到清单能表达它们：

- `std::process::Command::*` / `Child::*`、`std::http::Response::*`、
  `std::regex::RegExp::compile` 的分模块消息措辞（签名与可选尾参已由清单提供）；
- `std::hint::black_box` 返回实参类型；
- `any` 参数、`Task` 返回、`Never` 返回、`Result` 的特殊 `E` 类型；
- 可选尾参（`optional_tail`）和 `null` 填充规则。

residual 表按 `(module, member)` 键覆盖生成表；测试保证 residual 只覆盖
清单无法表达的情况，且不静默覆盖普通成员。

**当前 residual（批次 5 核实）**：只剩静态调用的分模块消息措辞
（`Command`/`Child`/`Response`/`RegExp::compile`）与 `black_box` 的返回实参类型；
face、函数/常量签名、类型成员与能力事实都由清单生成，并由
`crates/xulo-semantic/tests/std_manifest.rs` 守住。

## 4. 分阶段迁移

### Phase 1：清单与一致性测试（std-spec）

- 新增 `signature-manifest.toml`；
- 从 `signature-index.md` 生成清单，或手写并用脚本校验；
- 新增测试/脚本：清单的成员集合与 `signature-index.md` 一致；
- 不改变 checker。

### Phase 2：生成 face 表（xulo）

- `xulo-semantic` 读取清单，生成 `std_face_members`；
- 保留 `builtin_member` 手写；
- 测试：每个模块的 face 与清单一致；glob `use` 行为不变。

### Phase 3：生成签名表（xulo）

- 生成 `builtin_member` 的常规成员；
- residual 表承接 §3.3 的特例；
- 测试：现有 std 调用测试全部通过；residual 覆盖有显式清单。

### Phase 4：删除硬编码

- 删除 `std_face_members` / `builtin_member` 的大表；
- 保留 residual 表并注明原因；
- 更新 `docs/stdlib-layering.md` F3 为完成。

## 5. 验收

- 改一个 std 签名只需改 `signature-manifest.toml`（或生成它的源）；
- `signature-index.md` 与清单一致；
- `xulo-semantic` 的 std 表不再手写常规成员；
- 全量 `cargo test --workspace` 与 `cargo clippy --workspace --all-targets
  -- -D warnings` 通过；
- residual 表有测试，且不会静默覆盖清单成员。

## 6. 开放问题

1. **清单格式**：TOML 还是 JSON？TOML 更适合手写，JSON 更适合生成。
2. **单一来源方向**：清单是源、`signature-index.md` 生成；还是反过来？
3. **类型词表**：镜像 `BuiltinTy`/`BuiltinRet`，还是 Xulo 类型 + 映射？
4. **生成方式**：`build.rs` 生成 Rust，还是运行时 `include_str!` + 解析？
5. **类型成员**：`RegExp` 等的实例成员是否也进清单，还是只保留在 residual？
6. **跨仓库版本**：清单属于 std-spec 的哪个版本？checker 如何报告不兼容？

## 7. 推荐的第一步

先做 **Phase 1**：在 `std-spec` 建 `change-signature-manifest` 提案，定义
清单格式与 `signature-index.md` 的一致性校验；不改 checker。清单稳定后，
再在 xulo 做 Phase 2/3 的生成。
