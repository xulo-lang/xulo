# 宏展开缓存：相位 C（磁盘缓存）提案（v1）

**状态**：提案（待评审，未实现）
**日期**：2026-12-06
**关联**：`spec/builtins/cache.md`（规范已接受）、`spec/builtins/execution.md`、
`docs/macro-cache-proposal.md`（相位 A/B 已实现）、`docs/stdlib-layering.md` §5.4
**范围**：`xulo-runtime` 的宏缓存与 `xulo-compiler` 的装载路径

> **摘要**：在现有进程内缓存之上增加**跨进程、跨构建**的磁盘缓存。默认**关闭**，
> 通过环境变量显式开启；缓存只复用 AST，**从不执行缓存内容**；条目按
> `(build id, compile date)` 隔离，文件名与校验使用 SHA-256；写入原子化，任何
> 损坏、版本不符、观察不匹配都退化为 miss。安全评审通过前不默认开启。

---

## 1. 背景与目标

相位 A/B 已经实现：

- 键的六元组材料（限定宏名、结构化输入、实现哈希、编译器版本、编译日期、quota）；
- 上下文观察记录/重放；
- 定义模块 + 导入/当前模块的可达实现哈希；
- 进程内 `MacroCache` 与容量上限；
- `LoadedModules.macro_cache` 的命中/淘汰/耗时报告。

**目标**

- 同一个宏、相同结构化输入、相同观察回答、相同实现与构建标识、同一编译日期时，
  跨进程复用一次成功的展开结果。
- 命中与未命中的 AST、span、诊断完全一致。
- 缓存是纯数据：读取端只做反序列化与校验，不执行缓存中的任何内容。
- 缓存损坏、版本不符、权限不足、磁盘满时**静默退化为 miss**，不改变编译结果。
- 可随时禁用；默认关闭，直到安全评审与性能数据通过。

**非目标**

- 跨机器/跨用户共享缓存（构建标识与路径假设不同；后续可单独讨论）。
- 缓存失败的展开（规范明确不缓存）。
- 缓存内建 `Debug`/`Display`/`ToString` 派生（它们由编译器直接生成，不经宏执行器）。
- 用缓存替代类型检查或改变诊断归属。

---

## 2. 规范的硬约束（摘要）

键是六元组：

```text
(qualified macro name, structured input, context observations,
 macro implementation, compiler version, compile date)
```

- **结构化输入**：节点种类、名字、书面类型、字段/变体顺序、属性及参数、泛型参数、
  每个 span 与字符串（含 `ast::ExpressionInfo.text`）；不整体哈希源码/注释。
- **上下文观察**：查询序列及每次结果；经 `ast::call_*` 到达的宏所做的查询也算。
- **实现哈希**：宏的已检查定义，加上传递可达的所有函数体（任意 module）与可达宏
  定义；过近似只导致更早失效。
- **可缓存性**：可达代码中的每个 `ast::call_*` 目标都必须是字符串字面量；计算出的
  名字合法，但放弃复用。
- **quota**：条目记录创建时的 step/memory/depth 用量；当前预算更低且任一维度会被
  超出时不得命中。
- **失效**：任一键分量变化、可达 module 变化、定义属性/参数变化、上下文回答变化、
  编译器版本变化、编译日期变化都失效。缓存作用域是一次包树编译（磁盘缓存是可选的
  跨编译扩展）。
- **透明性**：命中与 miss 产生相同 AST/span/诊断；缓存启停不改变语言语义。
- **确定性**：固定实现、输入、观察、编译日期产生相同输出。

**与当前实现的对应**

- `ast::current_span` 返回调用点 span，`ast::span_of` 只读输入节点的 span；两者都是
  **结构化输入**的函数。当前实现因此只动态记录 `lookup_type` / `lookup_function` /
  `lookup_variable` / `fields_of`；输入逐字节比较覆盖前两者。若以后新增读取输入之外
  的查询，必须加入观察集合。
- 执行了 `ast::call_*` 的父宏当前不缓存（其结果依赖子宏输出）；子宏按自己的键独立
  缓存。相位 C 沿用该规则，因此无需把子宏定义并入父宏的实现哈希。
- 观察集合不进入键的摘要，而是作为条目的候选变体保存并在命中前重放；这比“观察哈希”
  更强（哈希碰撞不会导致错误复用）。

**“单次编译作用域”需要澄清（阻塞项）**

`spec/builtins/cache.md` 写的是 “The cache is scoped to one compilation of a
package tree.”。本提案把它理解为**失效与正确性作用域**（条目只对同一包树、同一完整
键有效），而不是禁止跨编译持久化；但这是规范性解释。进入 C1 前必须与 spec 维护者
确认：

- 若规范允许可选持久化：在 `cache.md` 增加一段“磁盘缓存 MAY 存在，但必须满足键、
  构建标识、日期、未信任数据与安全要求”，并引用本提案；
- 若规范意图禁止持久化：本提案不实施，或先提交 spec 变更。

主提案已把磁盘缓存列为相位 C；本提案不绕过该门槛。

---

## 3. 为什么不能直接序列化内存缓存

1. **哈希输入不稳定**：当前模块指纹用 `format!("{:?}", program)`。Rust 的 `Debug`
   输出在同一构建内稳定，但**不保证跨编译器构建/版本稳定**。若构建标识不进入键，
   升级编译器后可能错误复用旧 AST。
2. **只有 crate version 不够**：同一 `0.1.0` 可能对应不同 git 提交、不同 rustc、
   不同目标或不同 feature；必须加入**构建标识**。
3. **磁盘内容是未信任输入**：可能是旧版本残留、被截断、被其他程序改写，甚至被恶意
   放置。读取端必须把它当纯数据：限长、校验、限深、拒绝非法值，绝不执行。
4. **编译日期每日变化**：规范要求日期始终在键里；磁盘条目天然按日期隔离，不能跨日
   复用。
5. **并发写**：多个编译器进程可能同时写同一个键；必须原子替换，不能原地截断。

---

## 4. 设计

### 4.1 开关与作用域

- 现有 `XULO_MACRO_CACHE=0` 继续关闭**全部**缓存。
- 新增 `XULO_MACRO_CACHE_DISK=1` 开启磁盘层；默认关闭。
- `XULO_MACRO_CACHE_DISK=readonly`（测试/评估用）：只读已有条目，不写新条目。
- `XULO_MACRO_CACHE_DIR=<path>` 覆盖缓存根目录（测试与受限环境）。
- 磁盘层与进程内层共存：**先查进程内，再查磁盘**；磁盘命中后填入进程内；miss 时
  正常执行，成功且可缓存时同时写两层。
- 一次包树装载共享一个 `MacroCache`（现有行为）；磁盘层在同一 `MacroCache` 上按
  根目录/build/date 打开一次。

### 4.2 构建标识（build id）

新增 `xulo-runtime/build.rs`（或由 CI 注入）：

```text
XULO_BUILD_ID =
  SHA-256(
    git commit (git rev-parse HEAD，取不到则 "unknown")
    + rustc -Vv
    + CARGO_PKG_VERSION
    + target triple
    + profile (debug/release)
    + 启用的关键 feature
  )
```

- 优先使用环境变量 `XULO_BUILD_ID`（发布/CI 注入，保证可复现）。
- 取不到 git 时退化为 `rustc + version + target + profile`；仍能隔离不同工具链。
- **工作树不干净时不能只用 `git rev-parse HEAD`**：未提交的编译器改动会与同一
  commit 共享 build id，导致错误复用。构建脚本检查 `git status --porcelain`；非空时
  在 id 中加入随机/源码哈希后缀（或者直接生成本次构建专用的随机 id），从而关闭
  “脏工作树”的跨构建复用。发布构建必须干净。
- 构建标识以 64 位十六进制字符串写入路径；任何构建变化都换目录，旧条目自然失效。
- `std` 是 Rust 实现并随编译器发布，构建标识覆盖它；不需要单独的 std 哈希。

### 4.3 键、哈希与文件名

- **迁移到 SHA-256**（新增 `sha2` 依赖）：模块指纹、实现哈希、条目摘要、校验和都用
  SHA-256。当前 128 位 FNV 的碰撞风险在磁盘层不可接受（会表现为静默错误复用）。
- 键材料仍是完整字节串：限定宏名、输入规范字节、实现哈希、构建标识、编译日期、
  quota 覆盖值。条目保存**完整键字节**，命中前逐字节比较。
- 文件名：

```text
<root>/v1/<build-id>/<YYYY-MM-DD>/<前2位>/<sha256(key_bytes)>.mc
```

- 前 2 位分片避免单目录过大；文件名冲突时仍以完整键比较裁决（冲突会覆盖另一条，
  只造成 miss，不会误命中）。
- 编译日期取 `compile_date()` 的 UTC 日期；同一 `MacroCache` 内固定。

### 4.4 目录布局与清理

默认根目录（按平台）：

| 平台 | 路径 |
|---|---|
| Windows | `%LOCALAPPDATA%\xulo\macro-cache` |
| Linux | `$XDG_CACHE_HOME/xulo/macro-cache` 或 `~/.cache/xulo/macro-cache` |
| macOS | `~/Library/Caches/xulo/macro-cache` |

布局：

```text
macro-cache/
  v1/
    <build-id>/
      2026-12-06/
        a3/a3f1...c9.mc
        ...
```

- 不放进项目目录，避免污染 VCS 与工作树。
- 清理策略（尽力而为，失败不影响编译）：
  - 进程内最多执行一次；
  - 删除超过 `XULO_MACRO_CACHE_DAYS`（默认 14）的日期目录；
  - 超过 `XULO_MACRO_CACHE_SIZE`（默认 512 MiB）时按日期/构建从旧到新裁剪；
  - 不跟随符号链接；无法删除时跳过。
- `xulo cache clean --macro`（可选 CLI）删除整个 `macro-cache/v1`。

### 4.5 条目格式

单文件、版本化、显式长度、末尾校验：

```text
magic            b"XMC1"
format_version   u16
flags            u16
build_id_len     u16 + build_id bytes
key_len          u32 + key_bytes
input_len        u32 + input_bytes
variant_count    u16
variant*:
  observation_count u16
  observation*:
    kind            u8   (type/function/variable/fields)
    arg_len         u32 + arg bytes
    result_len      u32 + canonical_value_bytes
  output_len        u32 + output (postcard DTO)
  step_used         u64
  memory_used       u64
  depth_used        u32
checksum         [u8; 32]   // SHA-256 of everything above
```

- **观察结果只存规范字节**（与 `encode_value` 相同），命中时重放并重新编码比较；
  不需要反序列化观察结果。
- **输出**用 `postcard` + serde DTO 序列化；只接受可缓存的值（无函数/宿主句柄/
  `Ptr`/Promise 等身份型值）。
- 上限：文件 ≤ `XULO_MACRO_CACHE_MAX_ENTRY`（默认 8 MiB）、变体 ≤ 16、观察 ≤ 1024、
  单字符串 ≤ 4 MiB、解码递归深度 ≤ 256、节点数 ≤ 1,000,000。超限即视为损坏。
- `format_version` 变更时整体换目录/版本；不与旧格式混读。

### 4.6 编解码选择（建议）

**建议：serde + postcard**

- 在 `xulo-core` 增加可选 feature `serde`，给 AST 类型加
  `#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]`。AST 是纯拥有数据
  （`String`/`Vec`/`Box`），没有 `Rc`/`RefCell`，适合派生。
- 在 `xulo-runtime::macro_cache` 定义 `CachedValue` DTO，覆盖 `Value` 的可缓存子集
  （int/uint/float/float32/string/bool/null/list/set/object/enum/ast-node），
  `TryFrom<&Value>` 拒绝身份型值；反序列化后转回 `Value`。
- 格式由 `postcard` 固定（非自描述、无浮点 NaN 歧义以外的额外标记）；所有长度由
  外层 frame 限制，解码时用有界 reader。
- 新增依赖：`serde`（core，可选）、`postcard`、`sha2`（runtime）。相比手写整套
  `Statement`/`Expression` 编解码，派生方案的维护面小得多。

**备选：手写二进制编解码**

- 保持 `xulo-core` 零依赖，但需要为 `Statement`/`Expression` 的每个变体实现
  encode/decode，并随 AST 演进而维护；容易漏变体。除非项目明确拒绝新增依赖，否则
  不推荐。

**备选：只缓存顶层转换后的 AST**

- 把 `derive_output`/`attribute_output`/`function_output` 的转换前移，磁盘只存
  `MacroOutput`（语句/表达式），嵌套宏仍只在进程内缓存。可减少 `Value` DTO 的
  表面积，但需要重构调用链，且仍要 AST 编解码；收益有限。

### 4.7 读路径

```text
if !enabled: return None
if input not encodable: return None
key = canonical_key(...)
path = entry_path(build_id, date, key)
if in-memory negative set contains key: return None
open file; if missing: negative.add(key); return None
if size > MAX_ENTRY: mark corrupt; remove; return None
read magic/version/build_id; mismatch -> miss
read key_bytes; != key -> miss
verify checksum
for variant in variants:
    if !quota_fits(budget, variant): continue
    if !replay_observations(ctx, variant.observations): continue
    output = decode_output(variant.output)   // bounded, validated
    return Some(output)
# no variant matched
negative.add(key)
return None
```

- 任何 IO/格式/校验/解码错误都视为 miss；可安全删除的文件尽量删除，删不掉也不报错。
- **负缓存**：一次编译内记住“查过但不存在/不可用”的键，避免同一宏重复 stat/read。
- 命中后把条目放入进程内 `MacroCache`，后续调用不再读盘。
- 输出 AST 的 span 做基本校验：`start <= end`、`end <= max(定义模块源长, 当前模块
  源长)`；为此 `ExpansionWorld` 为每个模块保存 `source_len`（不保存源码副本）。
- 命中后仍需按现有逻辑计入 quota；解码失败不得部分使用。

### 4.8 写路径

```text
if !enabled or readonly: return
if expansion failed: return
if input/output/observations not encodable: return
entry = build_entry(...)
if entry.len() > MAX_ENTRY: return
mkdir -p parent (0700 on Unix)
tmp = parent / .<digest>.<pid>.<rand>.tmp
write tmp; sync_all (best effort)
rename tmp -> final        // 原子替换；Windows 用 MoveFileEx 语义
```

- 写入是**尽力而为**：磁盘满、权限不足、只读文件系统都静默跳过。
- 不写“未命中”标记；负缓存只在进程内。
- 同键多观察变体：单文件保存变体列表，后写者覆盖先写者；丢失变体只导致 miss，
  不影响正确性。若后续需要并发合并，再引入变体文件或锁。
- 失败展开不写入（规范）。

### 4.9 并发

- 读者只看到完整文件：写入先落到同目录临时文件，再原子 rename。
- 两个进程同时写同一键：最后 rename 者胜出；内容要么是完整旧条目、要么是完整新
  条目，不会交错。
- 清理与写入并发：清理只删除旧日期/旧构建目录；删除正在写的临时文件最多让该次写
  失败，不影响编译。
- 不引入全局锁；缓存正确性不依赖跨进程协调。

### 4.10 安全

磁盘缓存是**未信任输入**，安全要求：

- **绝不执行缓存内容**：只反序列化为 `Value`/AST 并交回展开器；没有 `eval`、没有
  路径/命令/网络调用。
- **有界解码**：先看文件长度，上限 8 MiB；所有长度字段在读取前与剩余字节比较；
  递归深度/节点数/字符串长度都有限制。
- **校验和**：SHA-256 覆盖条目全部字节；不匹配即丢弃。
- **键隔离**：build id、format version、编译日期、完整键字节逐项比较；旧版本/旧
  日期/旧构建不可达。
- **路径安全**：根目录由用户/环境变量给出；条目路径由固定格式 + 十六进制摘要组成，
  不含用户输入；拒绝符号链接（Unix 用 `O_NOFOLLOW` 或 `symlink_metadata` 检查）。
- **权限**：Unix 上目录 `0700`、文件 `0600`；Windows 使用用户缓存目录默认 ACL。
- **拒绝路径**：任何解析失败都返回 miss，不 panic、不 `unsafe`、不部分信任。
- **威胁模型**：能写用户缓存目录的攻击者通常已能影响该用户环境；本设计仍保证
  “最多导致 miss”，不把缓存提升为代码执行或权限边界。
- **Codec 审计**：serde/postcard 本身是内存安全的；额外审计长度/深度限制与
  `CachedValue` 的转换，确保不会构造出宏执行器不接受的形状。

### 4.11 度量

在现有 `MacroCacheReport` 上增加（仅诊断，不进入语言输出）：

```text
disk_hits, disk_misses, disk_writes, disk_corrupt,
disk_bytes_read, disk_bytes_written, disk_elapsed
```

- `XULO_MACRO_CACHE_REPORT=1` 时在 stderr 打印一行 JSON 摘要，供集成测试与用户观测。
- 默认静默；不影响诊断码或 stdout。

---

## 5. 与现有实现的关系

- `MacroCache` 仍是唯一入口；磁盘层作为它的后端，不改变 `invoke_macro` 的语义。
- `ExpansionWorld` 增加每模块 `source_len`（span 校验）与 SHA-256 指纹；现有 128 位
  路径迁移到 256 位。
- `LoadedModules.macro_cache` 扩展磁盘计数；现有字段保持兼容（结构体新增字段，内部
  构造点只有 `module.rs`）。
- `XULO_MACRO_CACHE=0` 同时关闭内存与磁盘；`XULO_MACRO_CACHE_DISK` 只控制系统盘层。
- 不改变 `expand_program`/`expand_program_in` 的签名；磁盘配置从环境读取。

---

## 6. 风险与缓解

| 风险 | 缓解 |
|---|---|
| 键漏项导致错误复用 | 完整键字节比较 + 观察重放 + build id/date；安全评审逐项对照 `cache.md` |
| 128 位哈希碰撞 | 相位 C 迁移到 SHA-256；文件名校验 + 完整键比较 |
| Debug/Hash 跨构建不稳定 | build id 隔离；同一 build 内 Debug 确定（AST 无 HashMap/HashSet） |
| 未信任字节导致崩溃/DoS | 长度/深度/节点上限、校验和、有界 reader、拒绝即 miss |
| 缓存投毒 | 只解码不执行；完整键 + 观察重放；文件权限与路径校验 |
| 并发写损坏 | 临时文件 + 原子 rename；读者只看到完整文件 |
| 磁盘膨胀 | 日期/大小上限 + 进程内一次清理 + 可选 CLI 清理 |
| 每日失效 | 规范要求日期在键里；接受同日内复用，跨日重算 |
| 小宏写入比执行更贵 | 度量后设最小条目阈值或按宏大小采样；默认关闭直到数据支持 |
| Windows rename 语义差异 | 使用 `std::fs::rename`（替换语义）并加“失败则删除目标后重试”的兜底 |

---

## 7. 测试计划

**编解码**

1. 对宏测试语料中的所有输出形状做 `Value -> CachedValue -> bytes -> CachedValue -> Value`
   往返，断言结构相等、span 不变。
2. 拒绝身份型值（函数、Native、Promise、Ptr、StringBuilder）。
3. 损坏输入：截断、超长长度字段、非法 tag、超深递归、超大字符串 → 返回错误/None，
   不 panic、不超量分配。
4. 随机字节 fuzz（至少数千组）解码不 panic。

**跨进程 / 跨构建**

5. 同一进程两次 `load` 同一包、同一 `XULO_MACRO_CACHE_DIR`：第一次 `disk_writes > 0`，
   第二次 `disk_hits > 0`，两次 AST/诊断一致。
6. 子进程测试：启动两次编译器（同一二进制、同一缓存目录），第二次命中；模拟不同
   build id/日期目录，确认不命中。
7. `XULO_MACRO_CACHE_DISK=readonly` 不写文件；`XULO_MACRO_CACHE=0` 完全不读不写。

**失效**

8. 改定义模块/导入模块 → 文件键不同 → miss。
9. 改无关模块 → 仍命中（可达哈希）。
10. 观察不匹配：篡改条目中的观察结果或构造不同上下文 → miss。
11. quota 更低且记录用量超出 → miss。
12. 编译日期不同 → 不同目录 → miss。
13. 失败展开不写条目；下次仍执行并复现诊断。

**安全 / 并发**

14. 缓存目录中放入符号链接/目录/超大文件/垃圾文件 → 忽略，不 panic。
15. 两个线程/进程并发写同一键 → 最终文件完整，读取只得到完整条目。
16. 只读文件系统/无权限目录 → 静默降级为进程内缓存。
17. 缓存内容不含可执行路径：审计读路径无 I/O/网络/进程调用（除缓存文件本身）。

**性能**

18. 宏密集包冷/热两次装载，记录 `disk_hits`、`disk_elapsed`、总墙钟；只有达到约定
    阈值（例如热启动改善 ≥ 10% 且无回归）才考虑默认开启。

---

## 8. 分阶段与评审门槛

- **C0（本提案）**：设计评审 + 安全评审；确定编解码、哈希、路径、日期策略。
- **C1 只读**：SHA-256 迁移、build id、`CachedValue`/AST 编解码、读路径；写入关闭，
  `XULO_MACRO_CACHE_DISK=readonly` 下验证命中与 miss 等价。
- **C2 写入**：原子写、损坏处理、负缓存、度量、清理；opt-in。
- **C3 加固**：fuzz、并发、权限、只读文件系统、跨进程测试；安全评审签字。
- **C4 评估**：性能数据 + 命中率；决定是否默认开启。默认开启需要单独记录。
- 嵌套宏的磁盘条目（当前建议先只做进程内）留在 C4 之后单独评估。

**进入 C1 的前置条件**

- 编解码方案（serde/postcard vs 手写）获批；
- SHA-256 迁移获批（内部键格式变化，不影响语言）；
- 构建标识来源与可复现性获批；
- 缓存根目录/清理策略获批；
- `spec/builtins/cache.md` 的“单次编译作用域”澄清为允许可选持久化（或完成 spec
  变更）。

---

## 9. 备选方案

| 方案 | 结论 |
|---|---|
| 不做磁盘缓存 | 合规、零风险；如果度量显示跨进程收益不足，应保留现状 |
| 项目内 `.xulo/cache` | 便于清理但污染工作树、易被误提交；不推荐 |
| 全局共享缓存（跨用户/机器） | 需要信任与构建标识协议；列为后续 |
| 只缓存最终展开后的模块 AST | 键需覆盖整模块的所有宏与观察，复杂且更难失效；不推荐 |
| 手写 codec | 零依赖但维护成本高；作为备选 |
| 只缓存 derive | 覆盖面窄，仍需完整键/失效；收益不成比例 |

---

## 10. 待评审决策

1. **编解码**：serde + postcard（建议）还是手写二进制？若选 serde，是否接受
   `xulo-core` 增加可选 feature 与 `serde` 依赖？
2. **哈希**：是否把整个缓存键迁移到 SHA-256（建议），还是磁盘层单独用 SHA-256？
3. **编译日期**：接受“同一天内可复用、跨日失效”吗？是否要在未来规范中改为只在
   宏实际查询 `ast::compile_date` 时才计入日期？
4. **缓存根目录**：OS 缓存目录（建议）还是项目内/显式路径？
5. **清理**：14 天 / 512 MiB 的默认值是否合适？是否需要 CLI 清理命令？
6. **嵌套宏**：磁盘层是否也缓存 `ast::call_*` 的子宏（本提案建议先不做）？
7. **源码哈希**：是否在键中额外加入“模块源码全文哈希”作为防御性措施？规范只要求
   结构化输入，加入会过度失效；建议不加，但记录理由。
8. **构建标识**：发布构建是否统一由 CI 注入 `XULO_BUILD_ID`？本地构建是否接受
   “每次重建都失效”？
9. **规范澄清（阻塞）**：`cache.md` 的 “one compilation” 是否允许可选的跨编译
   持久化？若不允许，先修改 spec 再实施。

---

## 11. 验收

- 跨进程热启动命中，AST/span/诊断与冷启动逐字节一致；
- 改定义/导入模块失效，改无关模块仍命中；
- 观察/quota/日期/build id/格式版本任一不匹配都不命中；
- 损坏、截断、超大、符号链接、无权限目录都只导致 miss，不 panic、不改变编译结果；
- 缓存读路径不执行任何缓存内容，安全评审清单逐项通过；
- `MacroCacheReport` 提供磁盘命中/写入/损坏/字节/耗时数据；
- 默认关闭；只有性能与安全数据都达标后才讨论默认开启。
