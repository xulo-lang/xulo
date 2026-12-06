# 标准库分层：代码实现计划

**状态**：计划 v5（AOT host registry 收尾）
**日期**：2026-12-06
**关联**：`docs/stdlib-layering.md`（架构决策记录，下称“ADR”）、`docs/std-signature-manifest.md`（F3）
**范围**：ADR 中尚未落地的**代码**部分（§10 Phase 1、3、4，以及 §7.1/§7.2 的宏沙箱与缓存键）
**不在范围**：语言规范与 std 规范的改动（在 `spec/`、`std-spec` 独立仓库推进）；Phase 5 hostless 运行时

> **v5 修订（2026-12-06）**
> 1. 批次 2 的 AOT host shim 依赖已移除：`xulo-std` 正常依赖只剩 `xulo-port-api`；
>    `xulo-runtime::runtime::xulo_init_host` 在 JIT/AOT 入口注册 `HostClock`/`HostEntropy`。
> 2. `cargo tree -p xulo-std --edges normal` 不再包含 `xulo-port-host`（dev-dependencies 仍
>    用它做 std 语义测试）。
> 3. 宏缓存键状态更新：进程内相位 A/B 已实现，磁盘相位 C 经 C0 spike 终止。
>
> **v4 修订**
> 1. D5 补构造点清单与反向测试；批次 1 增加“清单字段核对”和“构造点穷举”两个前置/验收项。
> 2. D8 补能力生命周期：子解释器共享 `Rc`，宏展开用宿主能力集。
> 3. 批次 2 的种子时机收敛为“实例构造时确定”。
> 4. 修正 `macros.xylo` 笔误。
>
> **v3 修订**
> 1. **D5 推翻 v2 的“保持现状”**。实测证明沙箱可被函数值逃逸：
>    `let f = std::fs::read; f("Cargo.toml")` 在宏里成功读取了文件，
>    `std::io::println` 作为值/回调在编译期写入了真实 stdout。
>    修复方案改为把资源检查放进 native 被调者内部，而不是匹配调用点的名字。
> 2. D2 给出推荐：内核接口放 `xulo-core` 的 `kernel` 模块，不新建 crate。
> 3. D3 补充 `build.rs` 与子模块未检出时的处理，推荐不引入 build-dependency。
> 4. D8 补充能力句柄从解释器到 `xulo_std::math::random` 的贯通方式。

---

## 0. 摘要

真正待做的代码工作有四块：

1. **宏沙箱的禁止判定有可复现的逃逸**：运行时 guard 只看语法上的被调用名，
   函数值与库回调绕过了它；`std::math::random`、输出也没有覆盖。**正确性问题，优先修。**
2. **宿主能力没有 port 化**：`std::math::random` 直接读 `/dev/urandom`，`std::time` 直接读
   `SystemTime`，违反 ADR §4.3/§4.7 与 F6。
3. **编译器没有统一的内核接口**：同时直接依赖 `xulo-runtime` 与 `xulo-std` 的符号。
4. **版本兼容矩阵不存在**：清单没有 kernel 范围，编译器不固定默认 std 版本。

依赖顺序：

```
§3 前置决策（D1–D8）
        │
        ├─ 批次 1 沙箱判定 ────────────────┐
        ├─ 批次 2 能力 port（熵/时钟）──┐  │
        │                              ├─ 批次 4 纯/宿主拆分
        └─ 批次 3 内核收拢 ────────────┘  │
                                           └─ 批次 5 清单收尾
批次 6 兼容矩阵（阻塞于跨仓库提案）
```

批次 1 与批次 3 互不依赖；批次 2 是批次 4 的前提。

---

## 1. 现状核对（2026-12-05）

### 1.1 宏沙箱：可复现的逃逸

用一个临时探针（`expand → analyze → run`，与 `crates/xulo-runtime/tests/macro_system.rs`
的 `pipeline` 相同）实测，结果如下（探针文件已删除，结论在批次 1 转成正式测试）：

| 探针 | 结果 | 结论 |
|---|---|---|
| 宏内直接 `std::fs::read("secret")` | `E1007` | 已拦截（静态表） |
| 宏内闭包体调用 `std::fs::read` | `E1007` | 已拦截（动态 guard 命中内层调用名） |
| 闭包经 `map` 回调调用 `std::fs::read` | `E1007` | 已拦截 |
| `let f = std::fs::read; f("Cargo.toml")` | 运行成功，**文件被读取** | **逃逸** |
| 同上，带 `fn(string): Result<...>` 注解 | 运行成功 | **逃逸** |
| `["secret"].map(std::fs::read)` | 运行成功 | **逃逸（回调）** |
| `let p = std::io::println; p(...)` | 运行成功，**真实 stdout 有输出** | **逃逸** |
| 宏内直接 `std::io::println(...)` | 运行成功，真实 stdout 有输出 | **逃逸** |
| 宏内 `["x"].map(std::io::println)` | 运行成功，真实 stdout 有输出 | **逃逸（回调）** |
| 宏内直接 `print(...)` | 运行成功（写入解释器缓冲） | 违反 §7.1“禁止输出” |
| 宏内直接 `std::math::random()` | 运行成功 | **逃逸（名字不匹配）** |
| `let p = print; p(...)` | `E0101` | prelude 函数不是值，无法间接调用 |

根因：

- guard 在 `crates/xulo-runtime/src/interpreter/call.rs:6-24`，
  用 `forbidden_callee(&call.callee)`（同文件 1796 行）匹配**调用点的语法名字**。
- 闭包不构成漏洞：内层 `std::fs::read` 仍是一个有名字的调用节点，会被 guard 命中。
- **函数值构成漏洞**：`std::fs`/`std::io` 等命名空间对象持有 `Value::Native`
  （`interpreter/mod.rs` 的 `fs_members`/`io_members` 等），`let f = std::fs::read`
  拿到 native 值后，调用点名字变成 `f`，guard 看不到真实目标。
- `native_print` 在 `Interpreter::new`（`mod.rs:264`）里绑定，直接调用也不在禁止表里。
- `std::math::random` 只精确匹配旧名 `Math::random`，`std::math::*` 不命中。

规范依据：`spec/builtins/sandbox.md:40-47` 要求无法静态确定目标时**保守拒绝**，
或用**能保证同一契约**的运行时 guard 强制执行，并明确禁止“假定允许”。
当前 guard 按名字匹配，对函数值既不保守也不等价，**不合规**。

### 1.2 宿主能力直接调用

| 文件 | 直接调用 | 能力 | 备注 |
|---|---|---|---|
| `xulo-std/src/math.rs` | `/dev/urandom`、`SystemTime`、`process::id()`（211–227 行） | `entropy` | 违反 F6 |
| `xulo-std/src/time.rs` | `SystemTime::now()`、`Instant::now()`（8–26 行） | `clock` | — |
| `xulo-std/src/os.rs` | `std::env`、`std::fs::read_to_string`、`canonicalize`、`Command`、`available_parallelism` | `os` / `fs` | — |
| `xulo-std/src/process.rs` | `Instant::now()`（235、395、472 行）、`thread::sleep`（482 行）、`Command` | `process` + `clock` | 时钟归批次 4 |
| `xulo-std/src/net.rs` | `Instant::now()`（121、135 行）、`thread::sleep`（138 行） | `net` + `clock` | 同上 |
| `xulo-std/src/http.rs` | `Instant::now()`（275、287 行）、`SystemTime::now()`（998 行，`Date` 头） | `net` + 可选 `clock` | 与清单一致 |
| `xulo-std/src/fs.rs` | `SystemTime::now()`（102、337 行）、`std::env::temp_dir`（365、371 行） | `fs` | — |

`math.rs` 的 PRNG 是 `thread_local` + 惰性播种（`RNG: RefCell<[u64; 4]>`），
这决定了 D8 的改法。`time.rs` 的 `static START: OnceLock<Instant>` 是 std 内部状态，
符合 ADR §8.1，保留。

### 1.3 内核接口

- `crates/xulo-compiler/Cargo.toml` 同时依赖 `xulo-runtime` 与 `xulo-std`。
- `crates/xulo-compiler/src/backend.rs`：约 225 处 `xulo_runtime::runtime::xulo_*`，
  约 60 处 `xulo_std::ffi::xulo_*`；JIT 注册与两个后端的 import 声明各写一份列表。
- `crates/xulo-std` 目前零依赖 `xulo-runtime`，需要保持。
- `crates/xulo-runtime/src/runtime/` 与 `xulo-std` 有同名模块，职责边界不清。
- 依赖拓扑：`xulo-core`（零依赖）← `xulo-semantic`、`xulo-runtime`；`xulo-runtime` ← `xulo-compiler`。
  **`xulo-runtime` 不能依赖 `xulo-semantic`**（会成环）。

### 1.4 版本与兼容

- `crates/xupm/src/manifest.rs` 的 `Manifest` 只有 `name`、`version`、`edition`、`entry`、
  `workspace_members`。
- `crates/xupm/src/cli.rs:149-155`：`init`、`add`、`remove`、`fetch`、`update`、`tree`、`clean`
  全部 `not_implemented`。**没有 lockfile，也没有解析器。**
- `std-spec/signature-manifest.toml` 只有 `version = 1`（清单格式版本），没有 kernel 兼容范围字段。
- `std-spec/README.md:174` 的兼容表仍是 `0.1.x → 0.1.x`。

### 1.5 已完成、无需返工

- F3：`builtin_member`（`xulo-semantic/src/lib.rs:1586`）已全量来自清单；
  手写只剩静态调用的分模块措辞（`lib.rs:11050+`，`Command`/`Child` 等）与类型 face，
  与 `docs/std-signature-manifest.md` §3.3 的 residual 一致。
- F7：`E0114` 保留根检查。
- F8：`xupm --profile host|hostless` 编译前门控。

### 1.6 其他实测记录

- `ast::call_function("helper", input)` 指向普通函数时得到 `E1005`
  （“macro call was not expanded”）。规范说这三个入口调用的是**宏**；
  普通函数目标不解析到宏，按规范就该是 `E1005`；指向另一类宏（derive 的
  `Model`）是 `E1006`。已用回归测试确认。

---

## 2. 前置决策

### D1 能力接口的位置

ADR §4.3 第 5 条、§4.7：接口由内核声明，实现由 port 提供。因此：

- `Clock`、`Entropy` 等 trait 放内核侧；
- `xulo-std` 只依赖接口，不依赖宿主实现；
- 宿主实现放独立 crate（建议 `xulo-port-host`），由 `xulo-runtime` 链接并注册。

**推荐**：`xulo-port-api`（trait + 能力枚举）+ `xulo-port-host`（宿主实现）两个小 crate。
若不想加 crate，退而求其次把 trait 放 `xulo-core` 的 `port` 模块，但依旧要拆出宿主实现。

### D2 内核接口的位置（已定）

**实现：新建 `xulo-kernel` facade crate（依赖 `xulo-runtime`，re-export
`runtime::*`、`macro_system`、`value`）。**

理由：

- `xulo-core` 是零依赖叶子，且位于 `xulo-runtime` 的下游；在 `xulo-core` 里
  re-export 运行时函数会形成依赖环。
- 编译器为了 JIT 符号注册**必须**链接 `xulo-runtime`（经 `xulo-kernel` 传递即可）；
  facade crate 不改链接关系，只收拢引用面。
- 将来若 hostless 需要“链接期隔离”，换 facade 的实现即可，编译器不动。

内容边界（按 ADR §4.3 第 2 条）：

- 内核接口只含运行时部分：值/堆/字符串/打印/panic/任务的符号与 ABI 类型；
- **std 的 ABI 表不进内核**，由编译器作为聚合层持有（`backend.rs` 的
  `xulo_std::ffi::` 段）。

### D3 清单派生表的共享方式（有推荐）

禁止判定需要“模块 → profile/能力”“成员 → 能力”两张表，来源是
`std-spec/signature-manifest.toml`。约束：`xulo-runtime` 不能依赖 `xulo-semantic`。

**推荐：把现有清单解析器移到共享叶子，在运行时用手写解析 + `OnceLock` 建表。**

- 解析器目前就在 `xulo-semantic`，手写、无 `toml` 依赖；移进 `xulo-core`
  （或新的 `xulo-std-face` 小 crate）即可被 semantic 与 runtime 共用。
- 不做 `build.rs`：`xulo-core` 目前零依赖，`build.rs` 会引入 build-dependency（TOML 解析），
  并且子模块未检出时构建直接失败。
- 子模块依赖不是新增风险：`xulo-semantic` 现在就用
  `include_str!("../../std-spec/signature-manifest.toml")`，未检出子模块时本来就编译失败。
  共用后行为不变，但要在文档里写明“构建需要 `std-spec` 子模块”。
- 若选 `build.rs`，必须回答：清单缺失时是报错还是跳过、生成文件是否提交、
  是否接受新增 build-dependency。这些成本高于收益，不推荐。

### D4 禁止输出

确认 `print`、`println`、`std::io` 的写流成员按 `spec/builtins/sandbox.md:13` 禁止。
实测 `print` 在宏内可执行；`std::io::println` 可写真实 stdout。
`examples/macros/macros.xulo` 只在 `main` 打印，宏体不打印，修复不会破坏示例。

### D5 间接调用：把检查放进被调者（推翻 v2）

**结论：不能保持现状。** 实测已证明函数值/回调逃逸（§1.1）。

**方案**：资源检查从“调用点名字”移到“被调者内部”。

1. 在构造宿主命名空间成员时用 `guarded(resource, f)` 包装：
   调用时若 `interp.in_sandbox()`（即 `step_quota` 生效），直接返回 `E1007`。
   - 覆盖范围：直接调用、函数值、`map` 等库回调、跨 module 传递，因为检查发生在
     被调者执行的那一刻。
   - 不改 `Value::Native` 的形状。按 `Value::Native(` 统计共 182 处（其中 176 处是
     `Value::Native(Rc::new …)`，6 处是匹配/转发点），只改宿主命名空间与 prelude 的
     构造列表，其余构造点不动。
2. `std::math::random`/`random_int` 用同样的包装，资源标签来自清单（D3）。
3. 静态表（`macro_system.rs:2634`）保留为**早拒绝 + 更好的 span**，从清单派生；
   它与运行时检查结论一致，但不再是唯一防线。
4. 闭包/函数值的“可达集分析”不引入：闭包本身不构成漏洞（内层调用有名字），
   函数值由第 1 条的包装覆盖，不需要额外的静态可达性。

**构造点清单（实施时必须逐条确认覆盖）**

| 位置 | 内容 | 处置 |
|---|---|---|
| `interpreter/mod.rs:264-281` | prelude `print`、`println`、`str`、`assert`、`Error` | `print`/`println` 包装；其余允许 |
| `interpreter/mod.rs:309-317` | `Task` 命名空间 | 包装（concurrency） |
| `interpreter/mod.rs:337-470` | `Math` | 仅 `random`/`random_int` 包装 |
| `interpreter/mod.rs:476-513` | `Time` | 整模块包装（clock） |
| `interpreter/mod.rs:522-595` | `Fs` | 整模块包装（fs） |
| `interpreter/mod.rs:606-635` | `Io` | 整模块包装（output/io） |
| `interpreter/mod.rs:647-699` | `Os` | 整模块包装（os/fs） |
| `interpreter/mod.rs:708-737` | `Path` | 不包装（pure） |
| `interpreter/mod.rs:749-785` | `Net` | 整模块包装（net） |
| `interpreter/mod.rs:797-813` | `Process` | 整模块包装（process） |
| `interpreter/mod.rs:824-849` | `Json`、`Fmt`、`Regex` | 不包装（pure） |
| `interpreter/mod.rs:861-869` | `Http` | 整模块包装（net） |
| `interpreter/mod.rs:894-903` | `Hint` | 不包装（pure） |
| `interpreter/mod.rs:815`、`872-887`、`978` | `Command`、`Response`、`Server` 类型对象 | `Command`/`Server` 的静态/实例成员包装；`Response`/`Request` 的构造与纯方法不包装 |
| `interpreter/native.rs:1663-1732` | `Command::*`、`Child::*` 实例成员 | 包装（process） |
| `interpreter/native.rs:2391-2398` | `Server::serve` | 包装（net） |
| `interpreter/native.rs:2640-2668` | `Request`/`Response` 成员 | 不包装（纯数据） |
| `interpreter/native.rs:1901`、`1997`、`2693` | `RegExp`、`Span`、`StringBuilder` | 不包装（pure / 宏上下文 / kernel） |
| `interpreter/decl.rs:364,430`、`expr.rs:326,376`、`task.rs:109` | service 的 `test`/`find`/`send`/`stop`/`reply` | 已有 `Spawn` 守卫（`expr.rs:285`）；确认无法绕过 `Spawn` |
| `interpreter/ffi.rs:411` | extern 导入绑定的 native | 待确认宏内可达性；若可达则按平台能力包装 |
| `macro_system.rs` 的 `ast` 命名空间 | `ast::*` | 允许 |

`spawn`/`lock` 已经在操作点检查 `step_quota`（`interpreter/expr.rs:285,410`），
与 D5 的“在被调者/操作处检查”是同一模型，可作为实现参照。

**验收项**：对 `crates/xulo-runtime/src` 全量 grep `Value::Native(`（不要只搜
`Value::Native(Rc::new`，否则会漏掉先建 `Rc`、经辅助函数或 `ffi.rs` 绑定的构造点），
逐个对照上表；表外新增的构造点必须在 PR 中说明为什么不需要包装。

**测试**（全部转成正式用例，放 `crates/xulo-runtime/tests/macro_system.rs`）：

- 保留 `sandbox_applies_through_helpers`；
- `let f = std::fs::read; f(...)` → `E1007`；
- 带函数类型注解的同上 → `E1007`；
- `["x"].map(std::fs::read)` → `E1007`；
- `let p = std::io::println; p(...)` → `E1007` 且**无 stdout 输出**；
- `["x"].map(std::io::println)` → `E1007` 且无 stdout 输出；
- 宏内直接 `print`/`std::io::println` → `E1007`；
- `std::math::random()` → `E1007`；`std::math::abs(1.0)` → 允许；
- **反向用例**：非宏上下文（`step_quota` 为空）里 `std::fs::read` 仍能读文件、
  `std::io::println` 仍写 stdout、`std::math::random()` 仍返回数值——guard 不能变成
  全局禁用；
- 静态表与运行时检查对同一输入一致（表驱动）。

### D6 `Clock` 的接入范围

批次 2 只覆盖 `time.rs`。`process.rs`/`net.rs`/`http.rs`/`fs.rs` 的 `Instant`/`SystemTime`
随批次 4 的宿主 port 接入。

### D7 批次 6 的范围

只做“清单声明的 kernel 范围不包含当前编译器时报错”，不做多 std 版本冲突检测
（当前每个编译器固定一个默认 std，不存在多个来源）。第 1 条依赖 `std-spec` 跨仓库提案。

### D8 能力句柄的贯通方式与生命周期

- 解释器路径：`NativeFn = Rc<dyn Fn(&Interpreter, &[Value]) -> Result<Value, RunError>>`
  已经拿到 `&Interpreter`，所以给 `Interpreter` 加一个能力集字段即可，
  **不改 native 函数签名**。
- `xulo_std::math::random` 目前是“无参 + thread_local PRNG”。要支持逐实例注入，
  需要：
  - 新增 `math::Rng`（或 `random_with(&mut Rng)`）入口；
  - 解释器的 `native_math_random` 改为使用 `interp` 上的 RNG；
  - `thread_local` 版本保留给 `xulo_std::ffi::*`（AOT/宿主默认路径）。
- AOT/`ffi`：没有解释器上下文，`xulo-std/src/host.rs`（AOT shim）在首次使用时按线程
  从宿主 port 播种并读取时钟；批次 3 若把 `ffi` 上移到内核接口，可改为显式注册。
  宿主 port 因此是 `xulo-std` 的依赖，但只有 `host.rs` 引用它；`math`/`time` 与纯模块
  不出现宿主调用，由源扫描测试守住（批次 2 验收）。
- 批次 2 的改动清单因此包含：`Interpreter` 字段、`math` 的新入口、`ffi` 保持默认路径。
  这不是“只改 `math.rs`”，实现前要按此估算工作量。
- 能力错误在解释器路径映射为 `capability-unavailable`（ADR §9、F8），不占语言诊断码。

**生命周期规则（必须实现为这一条，避免歧义）**

- 能力集用 `Rc<Capabilities>` 保存。`Interpreter::new()` 取宿主默认；
  `Interpreter::with_caps(caps)` 供测试注入。
- **子解释器/任务共享父解释器的 `Rc`**，不复制、不重新播种。
- **宏展开的临时解释器**显式使用宿主能力集（与编译器进程一致）。因为沙箱禁止
  `entropy`/`clock`，宏无法观察到该能力集，所以不影响可复现性。
- 同一 `Interpreter` 上的 `random`/`random_int` 共享一个 `Rng`，
  种子在实例构造时确定（见批次 2 第 5 条）。

---

## 3. 批次 1：沙箱判定（§7.1，F5）

**目标**：消除 §1.1 的可复现逃逸，统一两份重复表，保持闭包语义不变。

**改动**

1. 实现 D5 的 `guarded` 包装，覆盖宿主命名空间与 prelude `print`；
   `std::math::random*` 一并覆盖。
2. 合并 `call.rs:1796 forbidden_callee` 与 `macro_system.rs:2634 forbidden_resource`，
   由 D3 的清单表驱动；运行时检查仍按 D5 放在被调者内部。
3. 补 `print`/`println`/`std::io::*` 与 `std::math::random*`。
4. 错误 note 补 “output”，与 `spec/builtins/sandbox.md:13` 对齐。
5. 保留 `Time::`/`Task::`/`Math::` 旧名识别，直到规范移除它们（ADR §4.3 注）。
6. **前置检查**：确认清单字段足以派生资源标签。已核实：模块有
   `profile`、`capabilities`、`optional_capabilities`，成员有 `capability`
   （`std-spec/signature-manifest.toml:257-259`、`:171-182`、`:765-768` 等）。
   `print`/`println` 与 `Task` 属内核 prelude，不在 std-spec，标签由内核侧固定。
   若后续发现某个宿主成员缺少 `capability` 标签，先在 `std-spec` 提变更，不在这里硬编码。
7. **构造点穷举**：按 D5 的构造点清单逐条覆盖；PR 里附上
   `Value::Native(` 的 grep 结果与逐项对照。

**验收**：`cargo test -p xulo-runtime`、`cargo test -p xulo-compiler` 全绿；
D5 的测试全部通过；`examples/macros/macros.xulo` 无输出变化。

---

## 4. 批次 2：能力 port，先做熵与时钟（§4.7，F6）

**前置**：D1、D3、D8。

**改动**

1. 能力 API（D1）：`Clock`、`Entropy` 与能力枚举。
2. 宿主实现（`xulo-port-host`）：`math.rs:211-227` 的种子逻辑、`time.rs` 的时钟读取迁入。
3. 注入：解释器实例持有能力集（D8）；AOT 入口注册进程级默认实现。
4. `Entropy` 缺失时 `random`/`random_int` 报 `capability-unavailable`，确定性成员不受影响。
5. **种子时机唯一规则**：种子在**实例构造时**从注入的 `Entropy` 取得；
   首次及之后的 `random`/`random_int` 只消费已确定的流，不再读取熵源。
   这样序列只由注入决定，与调用顺序、测试并发无关。
6. `xulo_std::math` 增加逐实例入口；`ffi` 保持宿主默认路径（D8）。

**测试**

- 每实例注入固定种子 → 序列可复现；改变调用顺序不改变序列；
- 构造后立即调用与先做其他工作再调用，第一个值相同（种子在构造时确定）；
- 不提供 `Entropy` → `capability-unavailable`，`abs`/`floor` 正常；
- 注入假 `Clock` → `time` 成员使用注入值；
- `cargo tree -p xulo-std --edges normal` 不含宿主实现 crate（dev-dependencies 仍可用
  `xulo-port-host` 做 std 语义测试，不影响依赖它的程序）。

**验收**：`math.rs`/`time.rs` 不出现宿主调用（`std::fs`、`std::time::SystemTime`、
`xulo_port_host`）；纯模块同样不出现；宿主默认路径只在 `src/host.rs`。源扫描测试守住这一条。

**进度（2026-12-06）**：`xulo-std` 的正常依赖已移除 `xulo-port-host`。AOT 默认路径改为
运行时机注册：`xulo-runtime::runtime::xulo_init_host` 把 `HostClock`/`HostEntropy` 的
构造函数注册到 `xulo_std::host`，JIT/AOT 入口在运行用户代码前调用一次；`xulo-std` 只
依赖 `xulo-port-api`。测试覆盖 `std::time::now` 与 `std::math::random` 的 JIT/AOT 路径。

---

## 5. 批次 3：内核收拢（§10 Phase 1）

**前置**：D2。

**步骤**

1. 新建 `xulo-kernel` facade：re-export `xulo_runtime::runtime::*`、
   `macro_system`、`value`（D2）。编译器依赖它，**不再直接依赖 `xulo-runtime`**
   （`xulo-runtime` 只留在 `[dev-dependencies]` 供测试取输出）。
2. std ABI 表仍由编译器聚合；`backend.rs` 的 `RUNTIME_FNS` 已经是 JIT 注册与
   两后端 import 声明共用的一份表，本次只把其中的运行时项改指 `xulo_kernel::abi::*`。
3. 加源扫描测试：编译器 `src/` 不出现 `xulo_runtime::`，`[dependencies]` 不含
   `xulo-runtime`；`xulo-std` 的 `[dependencies]` 不含 `xulo-runtime`。
4. `xulo-runtime/src/runtime/` 已确认全是 `xulo-std` 的 ABI 包装（各模块均调用
   `xulo_std::`），本批次不做模块搬迁；语义仍只在 `xulo-std`。
5. 漂移门控：`crates/xupm/tests/stage1_build.rs::drift_gate_reconciles_stage0_and_stage1`
   保持绿色；`xuloc/runtime` 不纳入，差异按 `docs/drift-governance.md` 记入 ledger。

**验收**：编译器源码无 `xulo_runtime::` 直接引用；workspace 测试、clippy、drift gate 全绿。

---

## 6. 批次 4：纯 std 与宿主 std 拆分（§10 Phase 3）

### 4a 纯模块依赖扫描（可在批次 2 后前移）

- 扫描纯模块（`math` 的确定性部分、`json`、`regex`、`fmt`、`path`、`hint`），
  禁止宿主 API 与宿主 port 实现路径。
- **粒度按函数**：`math::random` 走 `Entropy` 后不再命中；批次 2 未完成前用函数白名单放行。
- 纯模块允许使用堆/GC（ADR §4.2）。

### 4b 宿主 port 接口设计（文档先行）

- 为 `fs`、`io`、`net`、`http`、`process`、`os` 各写能力 trait 表面积；
- 明确错误模型、阻塞语义、句柄生命周期（ADR §11.2 第 1 条）；
- 评审通过后再实现。

### 4c 宿主模块迁移

- 按 4b 接口迁移；`process`/`net`/`http`/`fs` 的时钟接入 `Clock`（D6）；
- `http` 的 `Date` 头走可选 `clock`；
- `os` 的 `{os, fs}` 联合门控不变；
- 迁移期允许纯模块保留 Rust 原生实现（ADR §11.1 第 1 条）。

**验收**：4a 扫描绿；宿主模块不再直接出现宿主 API。

**进度（2026-12-05）**：`os`、`io`、`fs`、`process`、`net`、`http` 已迁移（trait + 宿主实现 +
解释器/AOT 接线 + 能力缺失与能力替身测试）；批次 4c 完成。`http` 通过 `net` 能力实现，
与清单的能力划分一致。

---

## 7. 批次 5：清单收尾（F3 残留）

**已核实**：`builtin_member` 已全量来自清单；手写只剩静态调用措辞与类型 face，
与 `docs/std-signature-manifest.md` §3.3 一致。

**改动**

1. 把残留登记为显式 residual，并加测试：只覆盖
   `Command`/`Child`/`Response`/`RegExp::compile` 的措辞与 `black_box` 返回类型，
   不静默覆盖清单成员。
2. 核对清单 `capability` 与 `std-spec/modules/README.md` §1.1：
   `std::http` 可选 `clock`、`std::os` 的 `{os, fs}`。
3. 更新 `docs/std-signature-manifest.md` 状态行。

**验收**：`cargo test -p xulo-semantic` 与清单一致性脚本通过。

**进度（2026-12-05）**：已完成。新增 `crates/xulo-semantic/tests/std_manifest.rs`
覆盖 face/能力事实与 residual 边界；`docs/std-signature-manifest.md` 的 residual 清单已更新。

---

## 8. 批次 6：兼容矩阵（§5.2–§5.5，Phase 4）

**前置**：已完成。`std-spec` 的 `add-kernel-compat-range` 已接受
（`7156d72`），清单为 format 2 + `kernel = ">=0.1.0, <0.2.0"`；本仓库的子模块指针
已更新到该提交。

**进度（2026-12-05）**：6a + 6b 已完成。

- 6a：`xulo-std-face::{STD_LINE, STD_VERSION}` 固定默认 std 线，`xupm --version`
  输出 `xupm <版本>` 与 `std 0.1`。
- 6b：`xulo-std-face::kernel_range()` 读取清单范围；`xupm::compat` 在
  `build`/`run`/`test`/`check` 前校验，范围外报 `std-incompatible` 工具链错误；
  测试覆盖范围边界与 `(MAJOR, MINOR, PATCH)` 元组比较。

1. 编译器 release 固定默认 std 版本（构建时常量）。
2. `xupm` 读取 kernel 版本与清单范围；范围不含当前编译器时报 `xupm` 错误
   （不占语言诊断码，§5.5、§9）。
3. 不做多 std 版本冲突检查（无输入对象）。

**验收**：范围内构建成功；范围外报错；`crates/xupm/tests/` 有集成测试。

---

## 9. 跨仓库与 ADR 修正项

已完成（本分支）：

- ADR §7.2 的“本地分支，待合并”改为已合并并归档；
- ADR 头部基线更新为 `std-spec` 0.1.0 兼容表（language 0.2.x、kernel 范围，
  `std-spec@7156d72`）；
- `std-spec` 的 `add-kernel-compat-range` 已接受并合入 `main`（`7156d72`）：
  清单 format 2 + `kernel = ">=0.1.0, <0.2.0"`，README §2 规则与表格，
  校验器解析/交叉检查/`--emit` 保留；本仓库子模块指针已更新到该提交。

未完成：

- `spec`：`Time::`/`Task::`/`Math::` 旧名移除后清理沙箱表；
- **清单资源标签核对（批次 1 前置）**：已核对模块字段
  `profile`/`capabilities`/`optional_capabilities` 与成员字段 `capability`
  （`signature-manifest.toml:257-259`、`:171-182`、`:765-768`）；
  缺标签的宿主成员目前没有发现。`print`/`println`/`Task` 不在 std-spec，
  标签由内核侧固定。若后续新增宿主成员而未带 `capability`，先在 `std-spec`
  提变更，不在实现里补硬编码。

另记：

- ADR §7.2 的宏缓存键：**进程内相位 A/B 已实现**（键可达哈希、观察重放、嵌套子宏、
  度量）；磁盘相位 C 经 C0 spike 判定语料不足而终止，见 `docs/macro-cache-phase-c.md`。
- `ast::call_function` 指向普通函数时返回 `E1005`：已确认符合规范（名字不解析到宏）；
  指向另一类宏（如 derive 的 `Model`）返回 `E1006`。已在 `macro_system.rs` 加回归测试。

---

## 10. 执行约定

- 分支：
  - 本计划文档：`docs/stdlib-layering-impl-plan`
  - 批次 1：`fix/macro-sandbox-indirect`
  - 批次 2：`feat/std-port-entropy-clock`
  - 批次 3：`refactor/kernel-facade`
  - 批次 4a：`test/std-pure-module-scan`
  - 批次 4b：`docs/std-host-port-design`
  - 批次 4c：`refactor/std-host-port`
  - 批次 5：`chore/signature-manifest-residual`
  - 批次 6：`feat/std-compat-matrix`（等跨仓库提案）
- 从最新 `master` 切出；合并前 `git rebase origin/master` 并在该分支跑验证。
- 每批验证：
  1. `cargo test --workspace`
  2. `cargo clippy --workspace --all-targets -- -D warnings`
  3. `crates/xupm/tests/stage1_build.rs` 的 drift gate（批次 3、4c 必须；其余若触及
     runtime/std 行为也跑）
- 测试放各 crate 的 `tests/`，不在 `src/` 写 `#[cfg(test)]`（AGENTS.md）。
- 跨仓库改动在对应独立仓库的 `changes/` 提案，本仓库只更新子模块指针与跟踪条目。
- 每批次完成后更新 ADR §13 的跟踪条目。
