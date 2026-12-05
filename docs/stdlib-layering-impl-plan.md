# 标准库分层：代码实现计划

**状态**：计划草案（待评审）
**日期**：2026-12-05
**关联**：`docs/stdlib-layering.md`（架构决策记录，下称“决策记录”）、`docs/std-signature-manifest.md`（F3）
**范围**：决策记录中尚未落地的**代码**部分（§10 Phase 1、3、4，以及 §7.1/§7.2 的宏沙箱与缓存键）
**不在范围**：语言规范与 std 规范的改动（它们在 `spec/`、`std-spec/` 子模块的独立仓库里推进）；Phase 5 hostless 运行时（决策记录 §10 注明另行提案）

---

## 0. 摘要

决策记录的 F1–F8 大多已标记完成，但它们主要是规范、签名清单和 `xupm` 的 profile 门控。
对照代码后，以下内容尚未实现：

1. **宏沙箱不是传递的**，且禁止资源靠前缀字符串匹配（§7.1 的硬缺口）。
2. **宿主能力没有 port 化**：`std::math::random`、`std::time` 等直接调用宿主 API，与 F6 的“熵经 `entropy` 能力取得”不符。
3. **编译器没有统一的内核接口**：编译器同时直接依赖 `xulo-runtime` 与 `xulo-std` 的符号。
4. **版本兼容矩阵不存在**：`xupm` 的清单没有 std 兼容线，编译器也不固定默认 std 版本。

计划按 6 个批次推进，依赖顺序如下：

```
批次 1 宏沙箱  ──────────────────────────────┐
批次 2 能力 port（熵/时钟）──┐               │
                              ├─ 批次 4 宿主/纯拆分 ─ 批次 5 清单收尾
批次 3 内核收拢 ─────────────┘
批次 6 兼容矩阵（范围待定）
```

批次 1 与批次 3 互不依赖，可并行；批次 2 是批次 4 的前提。

---

## 1. 现状核对

以下结论来自对当前代码的阅读（2026-12-05）。标注“待验证”的项需要在动工前确认。

### 1.1 宏沙箱（`crates/xulo-runtime/src/macro_system.rs`）

- `forbidden_resource`（约 2634 行）只检查宏体内**直接**出现的调用，不沿调用图传递。
  决策记录 §7.1 要求传递检查：宏调用的普通函数最终触达禁止资源，仍是 `E1007`。
- 禁止判定依赖硬编码前缀：`std::fs`、`std::net`、`std::http`、`std::os`、
  `std::process`、`std::time`、`Time::`、`Task::`，以及 `Math::random`/`Math::random_int`。
  这与 `std-spec/signature-manifest.toml` 的模块 profile 不同步。
- 漏项：`std::math::random`/`random_int`（只匹配了旧名 `Math::`）、`std::io`、
  `print`/`println`（§7.1 明确禁止输出）。
- `E1007` 已存在（约 355 行）。

### 1.2 宿主能力直接调用（`crates/xulo-std/src/`）

| 文件 | 直接调用 | 应归属的能力 |
|---|---|---|
| `math.rs` | `/dev/urandom`、`SystemTime`、`process::id()`（种子，约 211–227 行） | `entropy` |
| `time.rs` | `SystemTime::now()`、`Instant::now()` | `clock` |
| `os.rs` | `std::env`、`std::fs::read_to_string`、`canonicalize`、`Command`、`available_parallelism` | `os` / `fs` |
| `fs.rs`、`io.rs`、`net.rs`、`http.rs`、`process.rs` | 各自的宿主 API | `fs` / `io` / `net` / `process` |

`time.rs` 中的 `static START: OnceLock<Instant>` 是 std 内部状态，符合决策记录 §8.1，可保留。

### 1.3 内核接口（编译器的依赖面）

- `crates/xulo-compiler/Cargo.toml` 同时依赖 `xulo-runtime` 与 `xulo-std`。
- `crates/xulo-compiler/src/backend.rs` 中：
  - 约 225 处引用 `xulo_runtime::runtime::xulo_*`（打印、字符串、堆、值复制、任务等）；
  - 约 60 处引用 `xulo_std::ffi::xulo_*`（Math/Time/Path/Hint/Fmt 等）。
- `crates/xulo-std` 目前不依赖 `xulo-runtime`，这一点需要保持。
- `crates/xulo-runtime/src/runtime/` 下有 `fs.rs`、`http.rs`、`io.rs`、`json.rs`、`net.rs`、
  `os.rs`、`path.rs`、`process.rs`、`regex.rs`、`time.rs`、`fmt.rs`，与 `xulo-std` 的同名模块并存，
  职责边界不清。

### 1.4 版本与兼容

- `crates/xupm/src/manifest.rs` 的 `Manifest` 只有 `name`、`version`、`edition`、`entry`、
  `workspace_members`，没有 std 兼容线与 kernel 范围。
- 待验证：`xupm` 的 `update`、`tree` 子命令是否实现了 lockfile 与解析器（`cli.rs` 中有命令定义）。
- 待验证：决策记录 §10 Phase 4 中“compiler ↔ std 兼容矩阵”是否在 `std-spec` 的清单中有对应字段。

### 1.5 已完成、无需返工的部分

- F3：`xulo-semantic` 的 `std_face_members` 与常规成员签名从清单生成。
- F7：`E0114` 保留根检查。
- F8：`xupm build/run/check/test --profile host|hostless` 在编译前门控，报
  `capability-unavailable`（`crates/xupm/src/capabilities.rs`、`crates/xupm/tests/cli.rs`）。

---

## 2. 批次 1：宏沙箱传递性与禁止资源判定（§7.1，F5）

**目标**：`E1007` 的判定与决策记录 §7.1 一致。

**改动**

1. 在宏展开阶段构建宏体的调用图：沿普通函数调用（无论在本 module 还是其他 module）递归检查。
2. 未知调用目标（无法解析、动态分派、闭包调用）保守视为可能触达禁止资源（F5）。
3. 禁止资源判定改为读取 `std-spec/signature-manifest.toml` 的模块 profile：
   `profile = "host"` 的模块整体禁止；`profile = "pure"` 模块中带 `capability` 的成员按能力禁止（如 `math::random`）。
   清单读取复用批次 2 的能力表，不另起一份。
4. 禁止列表补上 `print`、`println`，以及 `std::io`（经 profile 覆盖）。
5. 保留 `Time::`、`Task::`、`Math::` 的旧写法识别，直到语言规范移除这些名字（决策记录 §4.3 注）。

**测试**（放在 `crates/xulo-runtime/tests/macro_system.rs`）

- 直接调用 `std::fs::read` → `E1007`；
- 经普通函数间接调用 `std::fs::read` → `E1007`（传递）；
- 调用纯函数（`std::json::stringify`、`str`）→ 允许；
- 调用 `std::math::random` → `E1007`，`std::math::abs` → 允许；
- 宏体内 `print` → `E1007`；
- 未知目标调用 → 按保守规则处理，并有显式测试。

**验收**：`cargo test -p xulo-runtime` 全绿；`E1007` 的 corpus 用例（若有）保持结果不变。

---

## 3. 批次 2：能力 port，先做熵与时钟（§4.7，F6）

**目标**：`math::random`/`random_int` 的种子与 `std::time` 的时钟读取，经由能力接口，而不是直接调用宿主 API。

**设计**

- 在 `xulo-std` 中新增 `port` 模块，声明能力 trait（只声明，不含宿主实现）：
  ```text
  trait Clock { fn wall_nanos(&self) -> i128; fn monotonic_nanos(&self) -> u128; }
  trait Entropy { fn fill(&self, buf: &mut [u8]) -> Result<(), CapabilityError>; }
  ```
- 能力集合 `Capabilities`：`clock`、`entropy`、`fs`、`io`、`net`、`os`、`process`，
  与 `xupm/src/capabilities.rs` 的 `Capabilities::host()` / `empty()` 对齐。
- 宿主实现放在新模块 `xulo-std/src/port/host.rs`（或独立 crate，见 §8 问题 2）。
- 注册方式：进程启动时由运行时（解释器与 AOT 产物的入口）注入一次。**不引入语言层 `static`**（§8.1）；
  实现上可用 Rust 内部的 `OnceLock`，但它不暴露为语言级全局。
- `math::random` 的种子在首次使用时从 `Entropy` 取得；`Entropy` 缺失时，`random`/`random_int`
  返回 `CapabilityError`，并由调用方映射为工具/运行时错误（不占语言诊断码，见决策记录 §9）。
- `time.rs` 的 `wall`/`monotonic` 读取改走 `Clock`。

**测试**（放在 `crates/xulo-std/tests/`）

- 注入固定种子的 `Entropy` 实现后，`random` 序列可复现；
- 注入缺失 `Entropy` 时，`random` 报能力错误，`abs`、`floor` 等确定性成员不受影响；
- `Clock` 替换后，`time` 成员使用注入的时钟。

**验收**：`xulo-std` 的 `math` 模块不再直接调用 `std::fs`、`std::time::SystemTime`、`std::process::id`。

---

## 4. 批次 3：内核收拢（§10 Phase 1）

**目标**：编译器只通过一个内核接口访问运行时 ABI 与 std ABI。

**步骤**

1. **确定内核接口位置**（见 §8 问题 1）。接口内容：
   - 值表示与堆：`xulo_value_*`、`xulo_string_*`、`xulo_mark_struct*` 等；
   - 打印与 panic：`xulo_print*`、`xulo_panic`；
   - 任务：`xulo_task_*`；
   - std 的 ABI 表：只暴露函数表，不暴露实现细节。
2. **建立统一符号表**：把 `backend.rs` 中两段 `addr: … as *const u8` 的列表合并为一份由内核接口生成的表。
   JIT 注册与两个后端的 import 声明共用这一份（与现有 `backend.rs` 第 46 行的注释约定一致）。
3. **切断 std 对 runtime 的依赖**：`xulo-std` 保持零依赖于 `xulo-runtime`；
   增加一个测试或 CI 检查（例如 `cargo tree -p xulo-std` 不含 `xulo-runtime`）。
4. **拆分重复模块**：对 `xulo-runtime/src/runtime/` 中与 `xulo-std` 同名的模块逐个判断：
   - 只做 ABI 包装与值转换的，留在 runtime；
   - 含 std 语义的，迁到 `xulo-std`，runtime 只调用。
   每迁移一个模块，对应的 `xulo-runtime/tests/*.rs` 与 `xulo-std/tests/*.rs` 都要保持通过。
5. **stage0/stage1 漂移门控**：`crates/xupm/tests/stage1_build.rs::drift_gate_reconciles_stage0_and_stage1`
   必须保持绿色。`xuloc/runtime`（C 运行时）本批次不移植；若行为有差异，按 `docs/drift-governance.md`
   在 ledger 中显式记录。

**验收**：编译器的 `xulo_runtime::` / `xulo_std::` 直接引用只剩内核接口；`cargo test --workspace` 与 clippy 通过；漂移门控绿色。

---

## 5. 批次 4：宿主 std 与纯 std 的拆分（§10 Phase 3）

**目标**：纯模块不依赖宿主能力；宿主模块只通过 port 访问宿主。

**纯模块**（`std::math`（确定性部分）、`json`、`regex`、`fmt`、`path`、`hint`）

- 新增一个测试：扫描这些模块的源码，禁止出现 `std::fs`、`std::net`、`std::process`、
  `std::env`、`std::time`、`std::thread` 以及 port 的宿主实现路径。
- 按决策记录 §11.1 第 1 条，迁移期允许保留 Rust 原生实现，不要求用 Xulo 重写。

**宿主模块**（`time`、`io`、`fs`、`os`、`net`、`http`、`process`）

- 所有宿主 API 调用改走 port 的 trait；宿主实现放在 `port/host.rs`。
- `http` 的 `Date` 头走可选的 `clock`（与 `std-spec/modules/README.md` §1.1 一致）。
- `os` 的 `{os, fs}` 联合能力门控保持不变，由清单驱动。

**验收**：纯模块的依赖扫描测试通过；宿主模块中不再直接出现宿主 API 调用（可用同一扫描测试的反向断言覆盖）。

---

## 6. 批次 5：清单收尾（F3 残留，§3.3 / Phase 4）

1. 核对 `builtin_member`（`crates/xulo-semantic/src/lib.rs` 约 1586 行）中剩余的手写项，
   确认它们都在 residual 表中，并注明原因（`Command`/`Child`、`Response`、`RegExp::compile` 的消息措辞、
   `black_box` 的返回类型等，见 `docs/std-signature-manifest.md` §3.3）。
2. 增加测试：residual 不会静默覆盖清单的普通成员。
3. 核对清单中的 `capability` 字段与 `std-spec/modules/README.md` §1.1 表一致，
   尤其是 `std::http` 的可选 `clock` 与 `std::os` 的 `{os, fs}`。
4. 完成后把 `docs/std-signature-manifest.md` 的状态从“静态调用诊断仍手写”更新为完成（或列出残留）。

**验收**：`cargo test -p xulo-semantic` 通过；清单与 `signature-index.md` 的校验脚本通过。

---

## 7. 批次 6：兼容矩阵（§5.2–§5.5，Phase 4）

**范围**（按 §5.5 的当前阶段）：只做兼容矩阵与 release 固定，不做完整 resolver/lockfile。

1. std 清单声明自己兼容的 kernel 范围（例如 `kernel = ">=0.1, <0.2"`）。该字段在 `std-spec` 仓库中加入，属于跨仓库改动，需要单独提案。
2. 编译器 release 中固定一个默认 std 版本（常量，构建时写入）。
3. `xupm` 读取当前编译器的 kernel 版本与 std 清单的兼容范围；不兼容时报 `xupm` 错误（不占语言诊断码，§5.5、§9）。
4. 一个程序只允许一条 std 兼容线；多条冲突时报错，而不是静默混合（§5.2）。

**不做**：完整的依赖解析、lockfile、多 std 版本共存（§5.5 明确延后）。

**验收**：兼容范围内构建成功；范围外构建报 `xupm` 错误；有对应的集成测试（`crates/xupm/tests/`）。

---

## 8. 开放问题

1. **内核接口的位置**：新建 `xulo-kernel` crate，还是在 `xulo-core` 下划出 `kernel` 模块？
   前者边界最清楚，但会多一个 crate 的依赖链；后者改动小，但 `xulo-core` 目前不含运行时代码。
2. **宿主 port 的位置**：放在 `xulo-std/src/port/host.rs`，还是独立的 `xulo-port-host` crate？
   独立 crate 能让 hostless 构建不链接宿主实现，更符合决策记录 §4.7；代价是多一个 crate。
3. **宏沙箱的禁止列表是否禁止 `print`/`println`**：决策记录 §7.1 要求禁止，但需要确认这不会破坏现有的宏示例（`crates/xulo-examples`）。
4. **`xuloc/runtime`（C 运行时）**是否纳入本计划：建议不纳入，只在 drift ledger 中记录差异。
5. **批次 6 是否执行**：若只做到批次 5，决策记录 Phase 4 保留为未完成。
6. **宏缓存键（§7.2）**：待验证现有实现是否已覆盖可达函数体哈希；若未覆盖，建议并入批次 1 之后单独成批。

---

## 9. 执行约定

- 每个批次一个分支，类型前缀按 AGENTS.md：
  - 批次 1：`fix/macro-sandbox-transitive`
  - 批次 2：`feat/std-port-entropy-clock`
  - 批次 3：`refactor/kernel-facade`
  - 批次 4：`refactor/std-pure-host-split`
  - 批次 5：`chore/signature-manifest-residual`
  - 批次 6：`feat/std-compat-matrix`
- 分支从最新 `master` 切出，合并前 `git rebase origin/master` 并在该分支上跑验证。
- 每个批次的验证命令：`cargo test --workspace` 与 `cargo clippy --workspace --all-targets -- -D warnings`。
- 测试放在各 crate 的 `tests/` 目录，不在 `src/` 内写 `#[cfg(test)]`（AGENTS.md）。
- 跨仓库改动（`spec/`、`std-spec/`）在对应的独立仓库的 `changes/` 下提案，本仓库只更新子模块指针与跟踪条目。
- 决策记录 §13 的跟踪条目随每个批次更新。
