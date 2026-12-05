# 标准库分层：代码实现计划

**状态**：计划 v2（已按评审修订）
**日期**：2026-12-05
**关联**：`docs/stdlib-layering.md`（架构决策记录，下称“ADR”）、`docs/std-signature-manifest.md`（F3）
**范围**：ADR 中尚未落地的**代码**部分（§10 Phase 1、3、4，以及 §7.1/§7.2 的宏沙箱与缓存键）
**不在范围**：语言规范与 std 规范的改动（在 `spec/`、`std-spec/` 独立仓库推进）；Phase 5 hostless 运行时

> **v2 修订**：核对代码后修正了 v1 的三处错误——(a) 宏沙箱的传递性已由运行时 guard 实现，
> 静态表只是早拒绝优化；(b) 能力接口必须归内核，不能放在 `xulo-std`；(c) `xupm` 的
> `update`/`tree` 等尚未实现、清单没有 kernel 兼容字段、宏缓存键尚无实现。
> 同时把 v1 的“开放问题”收敛为动工前必须拍板的前置决策（§3）。

---

## 0. 摘要

对照代码后，真正待做的代码工作有四块：

1. **宏沙箱的禁止判定**：运行时 guard 已做传递检查，但禁止表有两份重复的硬编码前缀表，
   且漏了输出（`print`/`println`）、`std::io`、`std::math::random`。这是**正确性漏洞**，优先修。
2. **宿主能力没有 port 化**：`std::math::random` 直接读 `/dev/urandom`，`std::time` 直接读
   `SystemTime`，违反 ADR §4.3/§4.7 与 F6。
3. **编译器没有统一的内核接口**：同时直接依赖 `xulo-runtime` 与 `xulo-std` 的符号。
4. **版本兼容矩阵不存在**：清单没有 kernel 范围，编译器不固定默认 std 版本。

依赖顺序：

```
§3 前置决策（D1–D7）
        │
        ├─ 批次 1 沙箱禁止判定 ─────────────┐
        ├─ 批次 2 能力 port（熵/时钟）──┐   │
        │                               ├─ 批次 4 纯/宿主拆分
        └─ 批次 3 内核收拢 ─────────────┘   │
                                            └─ 批次 5 清单收尾
批次 6 兼容矩阵（阻塞于跨仓库提案）
```

批次 1 与批次 3 互不依赖；批次 2 是批次 4 的前提；批次 4 的纯模块扫描在批次 2 完成后才会转绿。

---

## 1. 现状核对（2026-12-05）

### 1.1 宏沙箱：传递性已实现，禁止表有缺口

- **运行时 guard 是权威**：`crates/xulo-runtime/src/interpreter/call.rs:6-24` 在
  `step_quota` 生效（即编译期执行）时，对**每次调用**检查 `forbidden_callee(&call.callee)`
  （同文件 1796 行）。这已覆盖经普通函数、跨 module 的传递调用，
  且有测试 `crates/xulo-runtime/tests/macro_system.rs:413 sandbox_applies_through_helpers`。
  ADR §7.1 与 `spec/builtins/sandbox.md:40-47` 明确允许“静态拒绝**或**运行时 guard”，
  现实现选择 guard，合规。
- **静态表**：`crates/xulo-runtime/src/macro_system.rs:2634 forbidden_resource`
  在展开前扫描宏体，对直接出现的禁止调用提前报 `E1007`。它只是早拒绝优化，
  不能覆盖未执行分支，也不负责传递性。
- **两份表重复**：`macro_system.rs:2634` 与 `call.rs:1796` 的前缀列表逐行相同，
  改一处必须同步另一处。
- **实际缺口**（用前缀匹配核对）：
  - `print` / `println`：`spec/builtins/sandbox.md:13` 将输出列为禁止，
    但两个函数都不在列表里，`forbidden_callee("print")` 返回 `None`；
  - `std::io`（`print`、`eprint`、`read` 等）：不在任何前缀里；
  - `std::math::random` / `random_int`：只精确匹配旧名 `Math::random`/`Math::random_int`，
    `forbidden_callee("std::math::random")` 返回 `None`。
- 两份表都靠字符串前缀判断，与 `std-spec/signature-manifest.toml` 的
  `profile` / `capabilities` 字段脱钩。
- **宏缓存键（ADR §7.2）**：本仓库没有任何实现（全仓库 grep 无 `cache_key`/`缓存`）。
  规范变更 F1 已合并，但代码侧尚未落地；它不属于 stdlib 分层，单独跟踪（见 §8）。

### 1.2 宿主能力直接调用

| 文件 | 直接调用 | 能力 | 备注 |
|---|---|---|---|
| `xulo-std/src/math.rs` | `/dev/urandom`、`SystemTime`、`process::id()`（211–227 行） | `entropy` | 违反 F6 |
| `xulo-std/src/time.rs` | `SystemTime::now()`、`Instant::now()`（8–26 行） | `clock` | — |
| `xulo-std/src/os.rs` | `std::env`、`std::fs::read_to_string`、`canonicalize`、`Command`、`available_parallelism` | `os` / `fs` | — |
| `xulo-std/src/process.rs` | `Instant::now()`（235、395、472 行）、`thread::sleep`（482 行）、`Command` | `process` + `clock` | 时钟属批次 4 |
| `xulo-std/src/net.rs` | `Instant::now()`（121、135 行）、`thread::sleep`（138 行） | `net` + `clock` | 同上 |
| `xulo-std/src/http.rs` | `Instant::now()`（275、287 行）、`SystemTime::now()`（998 行，`Date` 头） | `net` + 可选 `clock` | 与清单一致 |
| `xulo-std/src/fs.rs` | `SystemTime::now()`（102、337 行）、`std::env::temp_dir`（365、371 行） | `fs` | — |

`time.rs` 的 `static START: OnceLock<Instant>` 是 std 内部状态，符合 ADR §8.1，保留。

### 1.3 内核接口

- `crates/xulo-compiler/Cargo.toml` 同时依赖 `xulo-runtime` 与 `xulo-std`。
- `crates/xulo-compiler/src/backend.rs`：约 225 处 `xulo_runtime::runtime::xulo_*`，
  约 60 处 `xulo_std::ffi::xulo_*`；JIT 注册与两个后端的 import 声明各写一份列表。
- `crates/xulo-std` 目前零依赖 `xulo-runtime`，需要保持。
- `crates/xulo-runtime/src/runtime/` 与 `xulo-std` 有同名模块（fs/http/io/json/net/os/path/
  process/regex/time/fmt），职责边界不清。
- 依赖拓扑：`xulo-core`（零依赖）← `xulo-semantic`、`xulo-runtime`；`xulo-runtime` ← `xulo-compiler`。
  **`xulo-runtime` 不能依赖 `xulo-semantic`**（会成环），所以清单派生的禁止表不能直接复用
  `xulo-semantic` 的实现。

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
- F8：`xupm --profile host|hostless` 编译前门控（`crates/xupm/src/capabilities.rs`、
  `crates/xupm/tests/cli.rs:198+`）。

---

## 2. 评审结论的处置

| 评审项 | 结论 | 处置位置 |
|---|---|---|
| 1 port 位置违反 §4.3/§4.7 | 采纳 | §3 D1；批次 2 重写 |
| 2 纯模块扫描会失败 | 采纳（顺序依赖） | §3 D6；批次 2 先行，批次 4a 在其后转绿 |
| 3 漏了 `call.rs` 第二份表 | 采纳（比评审更严重） | §1.1；批次 1 重写 |
| 4 未知目标策略不清 | 采纳 | §3 D5；批次 1 不引入静态保守拒绝 |
| 5 `OnceLock` 测试干扰 | 采纳 | §3 D8；批次 2 改为实例级能力集 |
| 6 批次 4 过大 | 采纳 | 拆成 4a/4b/4c |
| 7 `Clock` 范围偏窄 | 采纳 | 批次 2 只做 `time.rs`；其余归批次 4 |
| 8 内核含 std ABI 表 | 采纳 | §3 D2；批次 3 改为编译器聚合层 |
| 9 批次 6 第 4 条无对象 | 采纳 | 批次 6 重写 |
| 10 residual 未核对 | **已核实，原计划正确** | §1.5 |
| ADR §7.2 与 F1 矛盾 | 采纳，已修 ADR | `docs/stdlib-layering.md` |
| ADR 头部兼容表说明 | 部分采纳，已修 ADR | 兼容表更新需单独跨仓库变更 |
| docs/ 分支、drift gate | 采纳 | §9 |

---

## 3. 动工前必须拍板的决策

这些是批次 1–6 的前提，不再作为“开放问题”留到实现时。

**D1 能力接口的位置（批次 2 前提）**
ADR §4.3 第 5 条与 §4.7：接口由内核声明，实现由 port 提供。因此：
- `Clock`、`Entropy` 等 trait 放在内核侧（建议新建 `xulo-port-api`，或 `xulo-core` 的 `port` 模块）；
- `xulo-std` 只依赖该 API，不依赖宿主实现；
- 宿主实现（`/dev/urandom`、`SystemTime`、`std::env` 等）放独立 crate（建议 `xulo-port-host`），
  由 `xulo-runtime` 链接并注册。
推荐：`xulo-port-api` + `xulo-port-host` 两个小 crate，边界最清楚；最小改动方案是
放到 `xulo-core` 的 `port` 模块 + 一个 `xulo-port-host`。

**D2 内核接口的位置（批次 3 前提）**
- 新建 `xulo-kernel` crate，或在 `xulo-core` 划出 `kernel` 模块；
- **内核接口只含运行时部分**（值/堆/打印/panic/任务）；std 的 ABI 表由编译器作为聚合层持有，
  不放进内核（ADR §4.3 第 2 条）。

**D3 清单派生表的共享方式（批次 1、2 前提）**
禁止判定需要“模块 → profile/能力”和“成员 → 能力”两张表，来源是
`std-spec/signature-manifest.toml`。约束：`xulo-runtime` 不能依赖 `xulo-semantic`。
推荐在 `xulo-core` 用 `build.rs` 解析清单，生成静态表，`xulo-semantic` 与 `xulo-runtime`
共同消费；备选方案是由 `xulo-std` 暴露一张 `include_str!` 派生的表（语义类 crate 仍各自解析，
存在漂移风险）。

**D4 禁止输出**
确认 `print`/`println` 以及 `std::io` 的写流成员按 `spec/builtins/sandbox.md:13` 禁止。
已核对：`examples/macros/macros.xulo` 只在 `main` 里打印，宏体不打印，因此不会破坏现有示例。

**D5 未知调用目标策略**
按 `spec/builtins/sandbox.md:40-47`，无法静态确定时允许“保守拒绝**或** runtime guard”。
现实现选 guard，**保持**。静态表只对能静态识别的直接调用做早拒绝，不把闭包/函数值/
`ast::call_*` 计算名一律判 `E1007`（会误伤合法宏）。只改内在问题，不改语义。

**D6 `Clock` 的接入范围**
批次 2 只覆盖 `time.rs`。`process.rs`/`net.rs`/`http.rs`/`fs.rs` 的 `Instant`/`SystemTime`
随批次 4 的宿主 port 一起接入，避免批次 2 过大。

**D7 批次 6 的范围**
只做“清单声明的 kernel 范围不包含当前编译器时报错”，不做多 std 版本冲突检测
（当前每个编译器固定一个默认 std，不存在多个来源）。第 1 条依赖 `std-spec` 跨仓库提案，
列为阻塞项。

**D8 能力集的注入粒度**
能力集属于**解释器/会话实例**，不是进程级 `OnceLock`；这样测试可以逐实例注入固定种子。
AOT 产物没有解释器，由入口在启动时注册一次进程级默认实现。

---

## 4. 批次 1：统一沙箱禁止判定（§7.1，F5）

**目标**：消除两份重复前缀表，补齐遗漏，保持现有传递语义不变。

**改动**

1. 把 `call.rs:1796 forbidden_callee` 与 `macro_system.rs:2634 forbidden_resource`
   合并为一个函数，由 D3 的清单派生表驱动：
   - `profile = "host"` 的模块整体禁止；
   - 成员带 `capability` 的（如 `math::random` 的 `entropy`）按能力禁止；
   - 输出：`print`、`println`、`std::io::*` 写流成员；
   - 保留 `Time::`、`Task::`、`Math::` 旧名识别，直到语言规范移除它们（ADR §4.3 注）。
2. **不改变判定模型**：运行时 guard 仍是权威，静态表只做早拒绝（D5）。
3. 两份表合并后，`macro_system.rs` 与 `interpreter/call.rs` 调用同一个判定函数。
4. 错误 note 的文案补上 “output”，与 `spec/builtins/sandbox.md:13` 对齐。

**测试**（`crates/xulo-runtime/tests/macro_system.rs`）

- 保持 `sandbox_applies_through_helpers` 为绿（传递性回归）；
- 宏体内 `print("x")` → `E1007`；
- 宏体内 `std::io::print("x")` → `E1007`；
- 宏体内 `std::math::random()` → `E1007`（当前会漏）；
- 宏体内 `std::math::abs(1.0)` → 允许；
- 宏体内 `std::json::parse(...)` → 允许；
- 静态表与运行时 guard 对同一输入给出一致结论（表驱动测试）。

**验收**：`cargo test -p xulo-runtime`、`cargo test -p xulo-compiler` 全绿；
`examples/macros/macros.xulo` 输出不变。

---

## 5. 批次 2：能力 port，先做熵与时钟（§4.7，F6）

**目标**：`math::random`/`random_int` 经 `entropy` 取种子，`time` 经 `clock` 读时钟。

**前置**：D1、D3、D8。

**改动**

1. 新建能力 API（D1），声明：
   ```text
   trait Clock { fn wall_nanos(&self) -> i128; fn monotonic_nanos(&self) -> u128; }
   trait Entropy { fn fill(&self, buf: &mut [u8]) -> Result<(), CapabilityError>; }
   ```
2. 宿主实现（D1 的 `xulo-port-host`）：现有 `math.rs:211-227` 的种子逻辑迁入；
   `time.rs` 的 `SystemTime`/`Instant` 读取迁入。
3. 注入：解释器实例持有能力集（D8）；AOT 入口注册进程级默认实现。
   内部可用 `OnceLock`，但不暴露为语言级全局（ADR §8.1）。
4. `Entropy` 缺失时，`random`/`random_int` 返回能力错误，映射为
   `capability-unavailable`（ADR §9、F8），不占语言诊断码；确定性成员不受影响。
5. 种子在**首次使用**时取得，注入固定实现时结果可复现。

**测试**（`crates/xulo-std/tests/`、`crates/xulo-runtime/tests/`）

- 每实例注入固定种子 → `random` 序列可复现，测试互不干扰；
- 实例不提供 `Entropy` → `random` 报 `capability-unavailable`，`abs`/`floor` 正常；
- 实例注入假 `Clock` → `time` 成员使用注入值；
- `cargo tree -p xulo-std` 不含宿主实现 crate。

**验收**：`xulo-std/src/math.rs` 不再出现 `std::fs`、`SystemTime`、`process::id`；
`time.rs` 不再直接读时钟。

---

## 6. 批次 3：内核收拢（§10 Phase 1）

**目标**：编译器只通过一个内核接口访问运行时 ABI。

**前置**：D2。

**步骤**

1. 建立内核接口（D2）：值/堆/字符串/打印/panic/任务。
2. 编译器聚合层持有 std ABI 表；`backend.rs` 的两段 `addr: …` 列表合成一份，
   JIT 注册与两个后端的 import 声明共用（沿用 `backend.rs:46` 的注释约定）。
3. 加测试守住 `xulo-std` 不依赖 `xulo-runtime`（`cargo tree` 或元数据测试）。
4. 逐模块清理 `xulo-runtime/src/runtime/` 与 `xulo-std` 的重复：ABI 包装留 runtime，
   std 语义迁到 `xulo-std`。每迁一个模块，对应两侧测试都通过。
5. 漂移门控：`crates/xupm/tests/stage1_build.rs::drift_gate_reconciles_stage0_and_stage1`
   保持绿色；`xuloc/runtime`（C 运行时）不纳入，差异按 `docs/drift-governance.md` 记入 ledger。

**验收**：编译器的 `xulo_runtime::`/`xulo_std::` 直接引用只剩内核接口；
workspace 测试、clippy、drift gate 全绿。

---

## 7. 批次 4：纯 std 与宿主 std 拆分（§10 Phase 3）

拆成三个可独立评审的步骤。

### 4a 纯模块依赖扫描（可前移至批次 2 之后）

- 扫描 `xulo-std` 的纯模块（`math` 的确定性部分、`json`、`regex`、`fmt`、`path`、`hint`），
  禁止 `std::fs`、`std::net`、`std::process`、`std::env`、`std::time`、`std::thread`
  以及宿主 port 实现路径。
- **粒度按函数**，不是整文件：`math::random` 走 `Entropy` trait 后不再命中，
  扫描才整体转绿；若批次 2 未完成，先以函数白名单放行 `random`/`random_int`。
- 注意：纯模块允许使用堆/GC（ADR §4.2）。

### 4b 宿主 port 接口设计（文档先行）

- 为 `fs`、`io`、`net`、`http`、`process`、`os` 各写一份能力 trait 表面积；
- 明确错误模型、阻塞语义、句柄生命周期（ADR §11.2 第 1 条的触发条件）；
- 评审通过后再动实现。

### 4c 宿主模块迁移

- 按 4b 的接口逐个迁移，`time`/`process`/`net`/`http`/`fs` 的 `Instant`/`SystemTime` 一并接入 `Clock`（D6）；
- `http` 的 `Date` 头走可选 `clock`；
- `os` 的 `{os, fs}` 联合门控保持不变，由清单驱动；
- 迁移期允许纯模块保留 Rust 原生实现（ADR §11.1 第 1 条）。

**验收**：4a 扫描绿；宿主模块不再直接出现宿主 API（同一测试的反向断言）。

---

## 8. 批次 5：清单收尾（F3 残留）

**已核实的内容**（不需要再查）：

- `builtin_member` 已全量来自清单（`lib.rs:1586`）；
- 手写残留只在静态调用的分模块措辞（`lib.rs:11050+`）与类型 face；
- 与 `docs/std-signature-manifest.md` §3.3 一致。

**改动**

1. 把上述残留登记为显式 residual 表（或注释块），并加测试：residual 只覆盖
   `Command`/`Child`/`Response`/`RegExp::compile` 的消息措辞与 `black_box` 的返回类型，
   不静默覆盖清单成员。
2. 核对清单 `capability` 与 `std-spec/modules/README.md` §1.1 一致，重点：
   `std::http` 可选 `clock`、`std::os` 的 `{os, fs}`。
3. 更新 `docs/std-signature-manifest.md` 的状态行，列出 residual。

**验收**：`cargo test -p xulo-semantic` 与清单一致性脚本通过。

---

## 9. 批次 6：兼容矩阵（§5.2–§5.5，Phase 4）

**范围**（按 §5.5）：只做兼容矩阵与 release 固定。

1. **阻塞项**：`std-spec` 的清单加入 `kernel = ">=0.1, <0.2"` 之类的范围字段。
   这是跨仓库改动，需在 `std-spec` 的 `changes/` 下提案，未落地前批次 6 不排期。
2. 编译器 release 内固定默认 std 版本（构建时常量）。
3. `xupm` 读取当前编译器的 kernel 版本与清单范围；范围不包含时报 `xupm` 错误
   （不占语言诊断码，§5.5、§9）。
4. 删除 v1 的“多条 std 兼容线冲突”检查：当前没有多个来源，无输入对象。

**不做**：依赖解析、lockfile、多 std 共存（§5.5 明确延后）。

**验收**：范围内构建成功；范围外报 `xupm` 错误；`crates/xupm/tests/` 有集成测试。

---

## 10. 跨仓库与 ADR 修正项

已完成（本分支）：

- ADR §7.2 的“本地分支，待合并”改为已合并并归档，与 §13 F1 一致；
- ADR 头部兼容表说明改为“仍列 0.1.x，更新需单独的 `std-spec` 变更，F4 只覆盖 platform profiles”。

未完成（需在对应独立仓库推进）：

- `std-spec`：清单加 kernel 兼容范围（批次 6 阻塞项）；
- `std-spec`：§2 兼容表更新到当前编译器版本；
- `spec`：`Time::`/`Task::`/`Math::` 旧名移除后，清理沙箱表的旧名识别。

另记：ADR §7.2 的宏缓存键（可达定义哈希）在本仓库**没有实现**。它是规范已接受的机制，
但不在 stdlib 分层的代码范围内，建议单独立项。

---

## 11. 执行约定

- 分支（按 AGENTS.md 的类型前缀）：
  - 本计划文档：`docs/stdlib-layering-impl-plan`（本分支）
  - 批次 1：`fix/macro-sandbox-capability-table`
  - 批次 2：`feat/std-port-entropy-clock`
  - 批次 3：`refactor/kernel-facade`
  - 批次 4a：`test/std-pure-module-scan`
  - 批次 4b：`docs/std-host-port-design`
  - 批次 4c：`refactor/std-host-port`
  - 批次 5：`chore/signature-manifest-residual`
  - 批次 6：`feat/std-compat-matrix`（等跨仓库提案）
- 从最新 `master` 切出；合并前 `git rebase origin/master` 并在该分支跑验证。
- 每批验证清单：
  1. `cargo test --workspace`
  2. `cargo clippy --workspace --all-targets -- -D warnings`
  3. `crates/xupm/tests/stage1_build.rs` 的 drift gate（批次 3、4c 必须；其余批次若触及
     runtime/std 行为也跑）
- 测试放各 crate 的 `tests/`，不在 `src/` 写 `#[cfg(test)]`（AGENTS.md）。
- 跨仓库改动在对应独立仓库的 `changes/` 提案，本仓库只更新子模块指针与跟踪条目。
- 每批次完成后更新 ADR §13 的跟踪条目。
