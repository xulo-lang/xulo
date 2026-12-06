# 宏展开缓存：相位 C（磁盘缓存）提案（v6）

**状态**：提案（待评审，未实现）
**日期**：2026-12-06
**关联**：`spec/builtins/cache.md`（规范已接受）、`spec/builtins/execution.md`、
`docs/macro-cache-proposal.md`（相位 A/B 已实现）、`docs/stdlib-layering.md` §5.4
**范围**：`xulo-runtime` 的宏缓存与 `xulo-compiler` 的装载路径

> **摘要**：在现有进程内缓存之上增加**跨进程、跨构建**的磁盘缓存。默认**关闭**，
> 通过环境变量显式开启；缓存只复用 AST，**从不执行缓存内容**；条目按
> `(可执行文件哈希, compile date)` 隔离，文件名与校验使用 SHA-256；写入原子化，
> 任何损坏、版本不符、观察不匹配都退化为 miss。安全评审通过前不默认开启。

> **v6 修订（文档口径）**：
> 1. 清理与 `last-used` 统一为“每个 `MacroCache` 实例最多一次”，不再混用“进程内
>    最多一次”。
> 2. 损坏条目删除前用**文件标识**确认（Unix `dev + inode`；Windows 卷序列号 +
>    文件索引）；标识不可用时才退回 size/mtime。

> **v5 修订（v4 复审）**：
> 1. 损坏条目的删除只在 `write` 模式；`readonly` 只返回 miss，不修改/删除任何文件。
> 2. §4.5 的预算统一引用 §4.3：单值 4 MiB、条目 8 MiB、200k 节点；代码已在
>    `c1e5ea8` 对齐 4 MiB，C1a 只需保持。
> 3. 明确节点计数必须共用遍历/规则，并加“同一输入两条编码路径 nodes 相同”的测试；
>    写路径伪代码补完整条目预检。
> 4. spike 单位改为 MiB，注明 Windows/.NET/热态；C1b 三平台冷/热复核，并定义
>    “>2× 回归”的比较对象。
> 5. §3 正文去掉历史版本号；统一耗时字段名为 `disk_build_id_elapsed`。

> **v4 修订（第三轮评审）**：
> 1. **exe 哈希成本 spike**：C0 已对现有 debug 二进制实测（18.1 MiB → 18.3 ms
>    热态，约 990 MiB/s）；release 未构建但更小。结论：opt-in 磁盘层可接受；C1
>    只做 Rust `sha2` 的复核，不再把“成本测量”作为 C1 前置。
> 2. **`last-used` 时机**：采用“每 `MacroCache` 实例最多刷新一次，仅 `write` 模式，
>    且是读路径写例外之一”；`readonly` 不刷新、不删除损坏条目、不自动删除。
> 3. **统一预算**：编码与解码共用 200k 节点；单值 4 MiB；整个条目 8 MiB。写路径
>    在写盘前按**完整条目**预计算字节/节点，写成功的条目一定能读。
> 4. **Windows**：`FILE_FLAG_OPEN_REPARSE_POINT` + `MetadataExt::file_attributes()`
>    常量即可，不需要 `windows-sys`；`libc` 仅用于 Unix `O_NOFOLLOW`。
> 5. **长路径**：不默认加 `\\?\`；先把缓存根转为绝对路径，依赖标准库的 Windows
>    长路径支持，用 >260 字符测试验证；失败再考虑前缀。
> 6. **C1 拆分**：`refactor/macro-cache-sha256-postcard`（不动磁盘）与
>    `feat/macro-cache-disk` 两个分支，符合“一个分支只做一件事”。
> 7. 修正 “Debug/大二进制” 笔误；明确 `set_compile_date` 的签名变化。

> **v3 修订（第二轮评审）**：
> 1. **编码预算**：规范编码增加节点/字节上限，共享 DAG 不得指数展开；超限只放弃
>    缓存。该问题已在 `encode_value` 修复（提交 `0238422`），磁盘 DTO 复用同一预算。
> 2. **陈旧 build 目录**：按 `last-used` 标记/目录 mtime 自动清理超过 N 天的其他
>    build 目录（活跃 build 写入时刷新）。
> 3. **exe 哈希成本**：C1 先测量并计入 `disk_elapsed`；若代价过高，评估
>    “路径+大小+mtime”或构建 ID 注入的备选，作为 C0 决策项。
> 4. **Windows**：reparse point 用 `FILE_FLAG_OPEN_REPARSE_POINT` 打开后按句柄
>    检查；build 目录名只取 32 个十六进制字符，完整 build id 保存在条目/键中，
>    避免 260 字符路径限制。
> 5. 依赖清单补 `libc`（Unix）与 `windows-sys`（Windows）；修正
>    `lookup_variable` 的返回值描述；补充 spec 提交 `a7f9e9a` 的核实方式。
> 6. 模块指纹包含 span 的风险量化；测试清单增加 DAG 预算、exe 哈希耗时、Windows
>    路径/reparse 用例。

> **v2 修订（第一轮评审）**：
> 1. `build id` 改为**运行中可执行文件的 SHA-256**，不再依赖 `build.rs` 触发规则、
>    git 状态或环境变量；取不到时禁用磁盘层。
> 2. 统一规范编码：AST 增加可选 serde 派生，模块指纹、输入、观察、输出都用
>    `postcard` 的结构化编码；键路径不再使用 `format!("{:?}")`。
> 3. **循环值检测**（当前 `encode_value` 已修复，提交 `8fcdaa5`；磁盘 DTO 同样
>    使用路径栈），循环即不可缓存，不递归崩溃。
> 4. `compile_date` 与磁盘目录由同一个字段派生；`set_compile_date` 只允许在首次
>    磁盘访问前调用。
> 5. C1 直接实现读写，`readonly` 是验证模式而非单独代码阶段；避免“只读但无夹具”。
> 6. 清理按 build id 限定；Windows rename 失败静默跳过，不删除目标；符号链接/
>    reparse point 明确处理；未知 flags/kind 视为损坏。
> 7. 补全四类上下文查询的返回值审计、测试项与文字修正。

---

## 1. 背景与目标

相位 A/B 已经实现：

- 键的六元组材料（限定宏名、结构化输入、实现哈希、编译器版本、编译日期、quota）；
- 上下文观察记录/重放；
- 定义模块 + 导入/当前模块的可达实现哈希；
- 进程内 `MacroCache` 与容量上限、`LoadedModules.macro_cache` 度量。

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

### 2.1 “单次编译作用域”需要澄清（阻塞项）

`spec/builtins/cache.md` 写的是 “The cache is scoped to one compilation of a
package tree.”。本提案把它理解为**失效与正确性作用域**（条目只对同一包树、同一完整
键有效），而不是禁止跨编译持久化；但这是规范性解释。进入 C1 前必须与 spec 维护者
确认。对应 OpenSpec 提案：`spec` 仓库 `changes/add-macro-cache-persistence/`
（状态 `proposed`，提交 `a7f9e9a`）。它尚未并入 xulo 的 pinned spec（`d2ad42d`），
所以 pinned checkout 里看不到该目录。核实用：

```text
git -C spec fetch origin
git -C spec show --stat a7f9e9a
git -C spec ls-tree -r --name-only a7f9e9a changes/add-macro-cache-persistence
```

接受后再更新 submodule pin 与 readiness 基线。

建议在 `spec/builtins/cache.md` 增加一段（措辞供评审）：

> A compiler MAY persist successful entries across compilations. A persisted
> entry is untrusted data: the compiler MUST validate its key, build identity,
> compile date, observation answers, and encoding before use, and MUST NOT
> execute cached content. Persistence does not change the key or the
> transparency requirements above.

若规范意图禁止持久化，本提案不实施，或先提交 spec 变更。

### 2.2 与当前实现的对应

- `ast::current_span` 返回调用点 span，`ast::span_of` 只读输入节点的 span；两者都是
  **结构化输入**的函数。当前实现因此只动态记录 `lookup_type` / `lookup_function` /
  `lookup_variable` / `fields_of`；输入逐字节比较覆盖前两者。若以后新增读取输入之外
  的查询，必须加入观察集合。
- 执行了 `ast::call_*` 的父宏当前不缓存。这是**当前实现的保守选择**，不是规范要求：
  spec 允许字面量目标由可达哈希覆盖，因此未来可以放开父宏缓存；C1 不做，留待有
  命中率数据后再评估（§10 #6）。
- 观察集合不进入键的摘要，而是作为条目的候选变体保存并在命中前重放；这比“观察哈希”
  更强（哈希碰撞不会导致错误复用）。

### 2.3 上下文查询返回值审计

磁盘层要求观察结果的规范字节跨进程稳定。四类查询的返回值如下（全部是结构化文本/
整数/布尔/null/列表/对象/span，没有类型表索引、`Rc` 地址或宿主句柄）：

| 查询 | 返回值 | 可能的进程内标识 |
|---|---|---|
| `lookup_type` | `{kind, name, fields, variants, generics, attrs, span}`，其中字段是 `{name, ty, attrs, span}`，泛型是 `{kind, name, bounds, ty, span}` | 无 |
| `lookup_function` | `Value::String(function_signature(f))`（参数与返回类型的文本） | 无 |
| `lookup_variable` | 已声明类型的字符串；未标注类型的 `let` 返回**空字符串**；找不到名字返回 `Null` | 无 |
| `fields_of` | `field_info` 列表：`{name, ty, attrs, span}` | 无 |
| `span_value_json` | `{file, start, end, line, column}` | 只有 `file` 字符串（输入的一部分） |

- 这些结果最终只包含 `Int`/`String`/`Boolean`/`Null`/`List`/`Object`。
- 若未来某类查询返回函数、句柄、内部索引或 `Rc` 地址，必须改为可结构化的 DTO，或
  把该宏标记为不可缓存。
- C1 测试必须包含“同一查询在两个独立进程中得到相同规范字节”的用例（§7）。

---

## 3. 为什么不能直接序列化内存缓存

1. **构建标识不可靠**：`build.rs` 的触发范围、脏工作树、开发 shell 中固定的
   `XULO_BUILD_ID` 都可能让不同编译器共享同一个 id。本提案改为**可执行文件内容
   哈希**。
2. **Debug 不是结构化编码**：`format!("{:?}", program)` 依赖字段名/顺序，跨构建不
   稳定；在本构建内也会因无关字段顺序变化而过度失效。本提案用 `postcard` 的 AST
   结构编码替代。
3. **磁盘内容是未信任输入**：可能是旧版本残留、被截断、被其他程序改写，甚至被恶意
   放置。读取端必须把它当纯数据：限长、校验、限深、拒绝非法值，绝不执行。
4. **循环值与共享 DAG**：`Value` 的列表/对象/集合用 `Rc<RefCell<…>>`，可形成环；
   共享的 DAG（如 `[x, x]` 嵌套）虽然不是环，但按值展开会指数膨胀。当前
   `encode_value` 已加入路径栈检测（`8fcdaa5`）和节点/字节预算（`0238422`）；
   磁盘 DTO 必须重复这两种检查，否则写路径会递归崩溃或耗尽内存。
5. **编译日期每日变化**：规范要求日期始终在键里；磁盘条目天然按日期隔离，不能跨日
   复用。
6. **并发写**：多个编译器进程可能同时写同一个键；必须原子替换，不能原地截断；
   Windows 上目标被打开时 rename 可能失败，必须安全跳过。

---

## 4. 设计

### 4.1 开关、作用域与编译日期

- 现有 `XULO_MACRO_CACHE=0` 继续关闭**全部**缓存。
- `XULO_MACRO_CACHE_DISK`：
  - 未设置或 `0`：磁盘层关闭；
  - `1` 或 `write`：读写；
  - `readonly`：只读已有条目（验证/评估用）；
  - 其他取值（例如 `yes`）：视为关闭，每进程最多给一次警告；不猜测未知模式。
- `XULO_MACRO_CACHE_DIR=<path>` 覆盖缓存根目录（测试与受限环境）。相对路径按
  编译器进程的**当前工作目录**解析，并在初始化时转为绝对路径；无法规范化时禁用
  磁盘层。
- 平台缓存目录（`LOCALAPPDATA` / `XDG_CACHE_HOME` / 平台对应目录）缺失或无法创建
  时，禁用磁盘层并计入 `disk_disabled`；不 panic，不影响编译。
- 磁盘层与进程内层共存：**先查进程内，再查磁盘**；磁盘命中后填入进程内；miss 时
  正常执行，成功且可缓存时同时写两层。
- 一次包树装载共享一个 `MacroCache`（现有行为）；磁盘层在该 `MacroCache` 上按
  根目录/build/date 延迟打开一次。
- **编译日期一致性**：`MacroCache` 只保留一个 `compile_date` 字段；键与磁盘目录都
  从它派生。`set_compile_date`（测试钩子）只允许在首次磁盘访问前调用；首次访问后
  调用返回错误。**签名变化**：从 `()` 改为
  `Result<(), CompileDateLocked>`（`CompileDateLocked` 为零大小错误类型）；目前只有
  测试调用它，C1a 同步更新。测试也可用 `MacroCache::with_compile_date` 构造，避免
  “键日期已变、目录未变”的状态。

### 4.2 构建标识（build id）

**主方案：运行中可执行文件的 SHA-256**

- 磁盘层首次启用时，读取 `std::env::current_exe()` 指向的文件，流式计算 SHA-256，
  结果缓存在进程级 `OnceLock`。
- 它覆盖所有链接进可执行文件的 crate（parser、semantic、core、runtime、std 等），
  不依赖 `build.rs` 的 `rerun-if-changed`、git 状态或环境变量。
- 开发环境的脏工作树只要重新链接了可执行文件，哈希就变化；未重新链接则运行的仍是
  旧二进制，哈希相同是正确的。
- **不使用** `XULO_BUILD_ID` 环境变量替换这个哈希。若发布流程需要记录 git 信息，
  只能作为日志/诊断的辅助字段，不能参与键。
- 取不到 `current_exe` 或读取失败时，**禁用磁盘层**（`disk_disabled` 计数），不退化为
  弱 id；这样最多失去复用，不会错误复用。
- 测试可用 `MacroCache::with_build_id([u8; 32])` 注入固定值；生产路径不接受外部
  覆盖，避免开发 shell 固定 id 导致误复用。
- **成本 spike（C0 已完成，粗略上限）**：Windows + PowerShell/.NET SHA-256，热文件
  缓存：`xulo.exe` 18,999,296 B = 18.1 MiB → 18.3 ms（min 18.0），约 990 MiB/s；
  `xupm.exe` 25.1 MiB → 25.3 ms，约 992 MiB/s。release 二进制在本次审查的 checkout
  中未构建，但通常更小。该数字只是 .NET 实现的上限参考，不是 Rust `sha2` 的结果。
  C1b 必须在 **Windows/Linux/macOS** 三平台分别测 **冷/热** 两种状态，用 Rust
  `sha2` 复核，并记录 `disk_build_id_elapsed`。出现以下任一情况才重评退路：
  - 热态吞吐 < 495 MiB/s（相对 C0 Windows 基线的 2× 回归）；或
  - 小项目的 `disk_build_id_elapsed` > 本次 load 总墙钟的 5%。
  退路：
  - （弱）`路径 + 文件大小 + mtime`：开销低，但 mtime 可被保留或伪造，理论上可能让
    不同构建共享 id；只能作为测量后的退路，并额外结合编译日期与版本字符串；
  - （强）构建时注入 `XULO_BUILD_ID`：需要可靠的 CI/构建脚本注入，且必须防止开发
    shell 固定值；只有在其可靠性高于 exe 哈希时采用；
  - 不接受“便宜但不隔离构建”的方案。
- 动态库注意：当前编译器代码静态链接进可执行文件；若未来引入可热替换的动态编译器
  插件，需要把插件文件哈希也加入 build id。
- 不采用 `git rev-parse HEAD` + `rustc` 组合作为主方案；它无法覆盖未提交改动，且
  build script 的触发规则不可靠。可作为辅助诊断信息。

### 4.3 键、规范编码与文件名

- **统一编码**：AST 类型增加可选 serde 派生；`xulo-runtime::macro_cache` 定义
  `CachedValue` DTO。以下全部使用同一套 `postcard` 结构编码：
  - 模块指纹：`SHA-256(postcard(Program))`；
  - 宏输入：`postcard(CachedValue)`；
  - 观察结果：`postcard(CachedValue)`；
  - 输出：`postcard(CachedValue)`。
- 键路径不再使用 `format!("{:?}")`；这解决跨构建不稳定与过度失效问题。
- **预算（统一单位）**：
  - `MAX_VALUE_NODES = 200_000`：单个输入/观察/输出值在编码与解码时使用**同一**
    节点计数（`encode_value` 与 `CachedValue` 共用）。
  - `MAX_VALUE_BYTES = 4 MiB`：单个值的规范字节上限。
  - `MAX_ENTRY_BYTES = 8 MiB`：完整条目文件上限，含 magic/header/key/input/
    variants/checksum。
  - 写路径在落盘前按**完整条目**预计算节点与字节；只有 `nodes <= MAX_VALUE_NODES`
    且 `entry_len <= MAX_ENTRY_BYTES` 才写。读路径使用同一组上限，因此写成功的条目
    一定能读，不会出现“写入成功、读取永久超限”的状态。
  - 编码器的 per-value 预算只是早期拒绝；条目预检是权威。共享 DAG 不得指数展开；
    超限只放弃缓存，不改变展开。
  - **代码状态**：`c1e5ea8` 已把 `encode_value` 的 `MAX_CANONICAL_BYTES` 从 8 MiB
    调到 4 MiB（`0238422` 引入的仍是 8 MiB）。C1a 只需保持该常量，不再重复修改；
    若 C1a 调整节点计数，必须同步更新这个常量与测试。
  - **有效上限**：单值 4 MiB 只是上限；输入 + 观察 + 输出合计必须装进 8 MiB 条目
    （含头部/键/校验）。接近上限时可能因条目预检而放弃写入，这是预期行为，不是错误。
  - **节点计数实现**：`encode_value` 的 canonical 字节与 `CachedValue` 的 postcard
    字节是两种编码，不会自然得到相同节点数。实现必须共用一个遍历/计数函数（或
    同一计数规则），写前统计完整条目的节点数；测试断言同一输入在两条路径上得到
    相同 `nodes`。否则“写成功即可读”的边界保证不成立。
- **模块指纹包含 span**：这是刻意的，因为 `ast::quote!` 的输出 span 来自定义模块
  源码；源码位置移动会改变生成 span，复用旧条目会违反 span 透明性。代价是注释/
  空白改动可能使整模块失效；C1 度量命中率，必要时再讨论更细的指纹（不能简单去掉
  span）。
- **哈希**：模块/实现/条目摘要/校验和都迁移到 SHA-256（新增 `sha2` 依赖）。当前
  128 位 FNV 的碰撞风险在磁盘层不可接受（会表现为静默错误复用）。
- 键材料仍是完整字节串：限定宏名、输入规范字节、实现哈希、构建标识、编译日期、
  quota 覆盖值。条目保存**完整键字节**，命中前逐字节比较。
- 文件名：

```text
<root>/v1/<build-id-16>/<YYYY-MM-DD>/<前2位>/<sha256(key_bytes)>.mc
```

- `<build-id-16>` 只取完整 32 字节 build id 的前 16 字节（32 个十六进制字符），
  降低 Windows 260 字符路径限制的风险；完整 build id 仍在键和条目头部。缓存根
  若是相对路径，先转换为绝对路径；默认不加 `\\?\`（它会关闭路径规范化），依赖
  标准库的 Windows 长路径支持，并用 >260 字符的测试路径验证；测试失败再考虑前缀。
- 前 2 位分片避免单目录过大；文件名碰撞只造成覆盖/miss，完整键比较负责正确性。
- 编译日期取 `MacroCache.compile_date`（UTC）；同一 `MacroCache` 内固定。
- 输入包含 span 的 `file` 字符串，因此不同绝对路径不会共享条目；这是规范要求，
  不做路径归一化（避免把不同文件误认为相同）。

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
    <build-id-16>/
      2026-12-06/
        a3/a3f1...c9.mc
        ...
```

- 不放进项目目录，避免污染 VCS 与工作树。
- **清理只在 `write` 模式执行**（每个 `MacroCache` 实例最多一次）；`readonly` 不删除
  任何文件。
  - 当前 build：删除超过 `XULO_MACRO_CACHE_DAYS`（默认 14）的日期目录；当前 build
    总量超过 `XULO_MACRO_CACHE_BUILD_SIZE`（默认 256 MiB）时按日期从旧到新裁剪。
  - 其他 build：每个 build 目录维护一个 `last-used` 标记。**刷新时机**：每个
    `MacroCache` 实例最多刷新一次，且只在 `write` 模式。这是读路径的写例外之一；
    另一个是 `write` 模式下删除损坏条目（§4.7）。标记先写同目录临时文件，再原子
    rename 到 `last-used`；失败静默跳过。删除 `last-used`（若缺失则用目录内最新
    文件 mtime，再缺失则用目录 mtime）超过 `XULO_MACRO_CACHE_BUILD_DAYS`（默认 30）
    的整个 build 目录。活跃 build 因 `last-used` 刷新不会被误删；纯读取且超过 30 天
    的 build 会被清理，这是接受的语义（下次写入会重建）。
  - 可选全局上限 `XULO_MACRO_CACHE_SIZE`（默认 1 GiB）：超过时从最旧的 build 目录
    开始裁剪，但**永不删除当前 build**。
- 可执行文件哈希意味着每次重新链接都会产生新的 build 目录；按 `last-used` 清理
  其他 build 是必需的，不能只依赖手动清理。
- 不跟随符号链接/reparse point；无法删除时跳过。

### 4.5 条目格式

单文件、版本化、显式长度、末尾校验：

```text
magic            b"XMC1"
format_version   u16
flags            u16          // 未知位 -> 损坏
build_id_len     u16 + build_id bytes
key_len          u32 + key_bytes
input_len        u32 + input_bytes
variant_count    u16
variant*:
  observation_count u16
  observation*:
    kind            u8         // 保留值，见下
    arg_len         u32 + arg bytes
    result_len      u32 + canonical_value_bytes
  output_len        u32 + output (postcard CachedValue)
  step_used         u64
  memory_used       u64
  depth_used        u32
checksum         [u8; 32]     // SHA-256 of everything above
```

- 观察结果只存规范字节；命中时重放并重新编码比较，不需要反序列化观察结果。
- 输出用 `postcard` + `CachedValue` 序列化；只接受可缓存的值（无函数/宿主句柄/
  `Ptr`/Promise 等身份型值，且无环）。
- **编码预算**：输入、观察结果、输出在编码/序列化前都经过 §4.3 的同一组预算
  （单值 200k 节点 / 4 MiB，完整条目 8 MiB）；超限只放弃缓存，不写条目。共享 DAG
  不得指数展开。`MAX_ENTRY_BYTES` 检查在编码之后，不能替代编码器预算。
- `kind` 当前写入 `type/function/variable/fields`；`current_span`/`span_of` 保留值
  但当前不写入（它们由输入覆盖）。读取端遇到未知/不支持的 `kind` 视为损坏。
- `flags` 的未知非零位视为损坏。
- 上限（**读写共用同一组单位**）：文件 ≤ `XULO_MACRO_CACHE_MAX_ENTRY`（默认 8 MiB）、
  单值 ≤ 4 MiB、变体 ≤ 16、观察 ≤ 1024、单字符串 ≤ 4 MiB、解码递归深度 ≤ 256、
  节点数 ≤ 200,000（与 `encode_value` 相同）。写路径按完整条目预检，超限即不写；
  读路径使用同样的上限，因此写成功的条目一定能读。
- `format_version` 变更时整体换目录/版本；不与旧格式混读。

### 4.6 编解码选择（建议）

**建议：serde + postcard**

- 在 `xulo-core` 增加可选 feature `serde`，给 AST 类型加
  `#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]`。AST 是纯拥有数据
  （`String`/`Vec`/`Box`），没有 `Rc`/`RefCell`，适合派生。
- `xulo-runtime::macro_cache` 定义 `CachedValue` DTO，覆盖 `Value` 的可缓存子集
  （int/uint/float/float32/string/bool/null/list/set/object/enum/ast-node），
  `TryFrom<&Value>` 拒绝身份型值；反序列化后转回 `Value`。
- **环检测**：DTO 转换使用“当前路径”栈（不是全局 visited 集合），允许共享的 DAG，
  拒绝真正的环；与 `encode_value` 的修复保持一致。
- 格式由 `postcard` 固定；所有长度由外层 frame 限制，解码时用有界 reader。
- 新增依赖：`serde`（core，可选）、`postcard`、`sha2`（runtime）；Unix 的
  `O_NOFOLLOW` 需要 `libc`（各平台常量不同，不能硬编码）。Windows 不需要额外
  crate：用 `std::os::windows::fs::OpenOptionsExt::custom_flags` 传入
  `FILE_FLAG_OPEN_REPARSE_POINT`（`0x0020_0000`），再用
  `MetadataExt::file_attributes()` 检查 `FILE_ATTRIBUTE_REPARSE_POINT`
  （`0x0000_0400`）。相比手写整套 `Statement`/`Expression` 编解码，派生方案的维护
  面小得多。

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
if build_id unavailable: return None
if input not encodable (identity/cycle): return None
key = canonical_key(...)
path = entry_path(build_id, compile_date, key)
if in-memory negative set contains key: return None
open file with no-follow/reparse checks; if missing: negative.add(key); return None
if size > MAX_ENTRY_BYTES:
    if write_mode: remove()          // readonly never writes/deletes
    return None
read magic/version/flags; unknown -> miss (optionally remove in write_mode)
read build_id; != current -> miss
read key_bytes; != key -> miss
verify checksum
for variant in variants:
    if !quota_fits(budget, variant): continue
    if !replay_observations(ctx, variant.observations): continue
    output = decode_output(variant.output)   // bounded, validated
    validate_output(output)
    return Some(output)
negative.add(key)
return None
```

- 任何 IO/格式/校验/解码错误都视为 miss。**损坏条目的删除只在 `write` 模式**；
  `readonly` 下只返回 miss，不修改、不删除任何文件。删除前用**文件标识**确认是
  校验时的同一个文件：Unix 比较 `dev + inode`，Windows 比较卷序列号 + 文件索引；
  标识不可用时退回 size + mtime。已变化或无法确认则**不删除**，只返回 miss。检查与
  删除之间仍有极短竞争，接受“最多多一次 miss”的语义。
- **负缓存**：一次编译内记住“查过但不存在/不可用”的键，避免重复 stat/read。
- 命中后把条目放入进程内 `MacroCache`，后续调用不再读盘。
- 输出 AST 的 span 做**基本合理性校验**：`start <= end`、
  `end <= max(定义模块源长, 当前模块源长)`。这只是拒绝明显越界的值，不证明 span 在
  语义上正确；正确性仍由完整键、观察重放与构建标识保证。
- 命中后按现有逻辑计入 quota；解码失败不得部分使用。
- 读路径除读取该条目文件外，不进行其他 I/O/网络/进程调用；写例外仅限 `write`
  模式的 §4.4 `last-used` 标记（每 `MacroCache` 实例最多一次）与损坏条目删除，
  `readonly` 下两者都不发生。

### 4.8 写路径

```text
if !enabled or readonly: return
if expansion failed: return
input_bytes = canonical(input)              // per-value budget check
observation_bytes = canonical(observations) // per-value budget check
output_bytes = canonical(output)            // per-value budget check
if any value exceeds MAX_VALUE_BYTES or MAX_VALUE_NODES: return
entry = build_entry(key, input_bytes, observation_bytes, output_bytes, ...)
if entry.nodes > MAX_VALUE_NODES: return     // whole-entry preflight
if entry.len() > MAX_ENTRY_BYTES: return
mkdir -p parent (0700 on Unix)
tmp = parent / .<digest>.<pid>.<rand>.tmp
write tmp; sync_all (best effort)
rename tmp -> final
```

- 写入是**尽力而为**：磁盘满、权限不足、只读文件系统、rename 失败都静默跳过。
- **Windows**：`std::fs::rename` 在目标被另一个进程打开（未带 `FILE_SHARE_DELETE`）
  时可能失败。此时**跳过写入**，不删除目标文件（删除也会失败，且会破坏并发读者）。
  计数 `disk_write_skipped`。
- Unix：rename 原子替换；读者只看到完整旧文件或完整新文件。
- 不写“未命中”标记；负缓存只在进程内。
- 同键多观察变体：单文件保存变体列表，后写者覆盖先写者；丢失变体只导致 miss，
  不影响正确性。若后续需要并发合并，再引入变体文件或锁。
- 失败展开不写入（规范）。

### 4.9 并发

- 读者只看到完整文件：写入先落到同目录临时文件，再原子 rename。
- 两个进程同时写同一键：最后 rename 者胜出；内容要么是完整旧条目、要么是完整新
  条目，不会交错。
- Windows 上“读者持有文件 + 写者 rename”只导致写者跳过；读取方仍得到完整文件。
- 清理与写入并发：清理只删除旧日期/旧构建目录；删除正在写的临时文件最多让该次写
  失败，不影响编译。
- 不引入全局锁；缓存正确性不依赖跨进程协调。

### 4.10 安全

磁盘缓存是**未信任输入**，安全要求：

- **绝不执行缓存内容**：只反序列化为 `Value`/AST 并交回展开器；没有 `eval`、没有
  路径/命令/网络调用。**缓存模块内不使用 `unsafe`**（解释器 FFI 的其他 `unsafe`
  不受此限制）。
- **有界解码**：先看文件长度，上限 8 MiB；所有长度字段在读取前与剩余字节比较；
  递归深度/节点数/字符串长度都有限制。
- **校验和**：SHA-256 覆盖条目全部字节；不匹配即丢弃。
- **键隔离**：build id、format version、编译日期、完整键字节逐项比较；旧版本/旧
  日期/旧构建不可达。
- **路径安全**：
  - Unix：用 `O_NOFOLLOW` 打开（通过 `OpenOptionsExt::custom_flags` + `libc`），
    避免 `symlink_metadata` 与 open 之间的 TOCTOU；
  - Windows：用 `OpenOptionsExt::custom_flags` 传
    `FILE_FLAG_OPEN_REPARSE_POINT`（`0x0020_0000`）打开，再用
    `MetadataExt::file_attributes()` 检查 `FILE_ATTRIBUTE_REPARSE_POINT`
    （`0x0000_0400`）；标准库即可，不需要 `windows-sys`。只做“打开前检查”仍有
    TOCTOU，按句柄检查才是可靠的。
  - 若平台无法可靠检查，TOCTOU 的后果最多是 miss 或读取一个攻击者本就可读的文件，
    不会把未校验内容当作可信；内容仍要过键、校验和与解码检查。
  - **路径长度**：build 目录名只取 32 个十六进制字符；缓存根先转绝对路径，默认
    不加 `\\?\`，用 >260 字符测试路径验证标准库的长路径支持；失败再按测试结果
    决定。打开失败按 miss 处理，不 panic。
- **权限**：Unix 上目录 `0700`、文件 `0600`；Windows 使用用户缓存目录默认 ACL。
- **拒绝路径**：任何解析失败都返回 miss，不 panic、不部分信任。损坏条目的删除只在
  `write` 模式执行；`readonly` 下保持文件不变。
- **威胁模型**：能写用户缓存目录的攻击者通常已能影响该用户环境；本设计仍保证
  “最多导致 miss”，不把缓存提升为代码执行或权限边界。

### 4.11 度量

在现有 `MacroCacheReport` 上增加（仅诊断，不进入语言输出）：

```text
disk_hits, disk_misses, disk_writes, disk_write_skipped, disk_corrupt,
disk_disabled, disk_bytes_read, disk_bytes_written, disk_elapsed,
disk_build_id_elapsed
```

- `XULO_MACRO_CACHE_REPORT=1` 时在 stderr 打印一行 JSON 摘要，供集成测试与用户观测。
- 默认静默；不影响诊断码或 stdout。

---

## 5. 与现有实现的关系

- `MacroCache` 仍是唯一入口；磁盘层作为它的后端，不改变 `invoke_macro` 的语义。
- `ExpansionWorld` 增加每模块 `source_len`（span 校验）与 SHA-256 结构化指纹；现有
  128 位路径迁移到 256 位。
- `encode_value` 的环检测（`8fcdaa5`）与节点/字节预算（`0238422`）已落地；磁盘
  DTO 复用同样的路径栈与预算策略。
- `LoadedModules.macro_cache` 扩展磁盘计数；现有字段保持兼容（结构体新增字段，内部
  构造点只有 `module.rs`）。
- `XULO_MACRO_CACHE=0` 同时关闭内存与磁盘；`XULO_MACRO_CACHE_DISK` 只控制磁盘层。
- 不改变 `expand_program`/`expand_program_in` 的签名；磁盘配置从环境读取。
- 编译日期、build id、磁盘根目录都由 `MacroCache` 统一持有，避免键与路径漂移。

---

## 6. 风险与缓解

| 风险 | 缓解 |
|---|---|
| 键漏项导致错误复用 | 完整键字节比较 + 观察重放 + build id/date；安全评审逐项对照 `cache.md` |
| build id 不可靠 | 可执行文件内容 SHA-256；失败则禁用磁盘层；不用环境变量替换 |
| Debug/哈希跨构建不稳定 | 迁移到 postcard 结构编码；build id 再隔离一层 |
| 128 位哈希碰撞 | 迁移到 SHA-256；文件名 + 完整键比较 |
| 未信任字节导致崩溃/DoS | 长度/深度/节点上限、校验和、有界 reader、拒绝即 miss |
| 循环值递归崩溃 | 路径栈检测（已在 `encode_value` 修复；DTO 重复） |
| 共享 DAG 指数展开 | 编码节点/字节预算（已在 `encode_value` 修复，`0238422`；DTO 重复） |
| 缓存投毒 | 只解码不执行；完整键 + 观察重放；文件权限与路径校验 |
| 并发写损坏 | 临时文件 + 原子 rename；Windows rename 失败跳过 |
| 读者/写者冲突（Windows） | 写者静默跳过；读者保留完整旧文件；专项测试 |
| 符号链接 TOCTOU | Unix `O_NOFOLLOW`；Windows 用 reparse 标志打开后按句柄检查；最坏是 miss |
| Windows 路径过长 | build 目录名取 32 hex；根转绝对路径；依赖标准库长路径；测试验证后再考虑 `\\?\`；失败即 miss |
| exe 哈希启动开销 | C1 计入 `disk_build_id_elapsed` 并基准；过高则 C0 重评退路 |
| 陈旧 build 目录累积 | `last-used` 标记/最新 mtime；自动删除超过 30 天的其他 build |
| 模块指纹含 span 导致过度失效 | 这是 span 透明性所需；C1 度量命中率，不简单去掉 span |
| 磁盘膨胀/互相清理 | 当前 build 限额 + 其他 build 按 last-used 清理；全局上限可选 |
| 每日失效 | 规范要求日期在键里；接受同日内复用，跨日重算 |
| 小宏写入比执行更贵 | 度量后设最小条目阈值或按宏大小采样；默认关闭直到数据支持 |
| 编译日期与目录不一致 | 单一 `compile_date` 字段；`set_compile_date` 仅首次访问前允许 |

---

## 7. 测试计划

**规范编码 / 编解码**

1. 对宏测试语料中的所有输出形状做 `Value -> CachedValue -> bytes -> CachedValue -> Value`
   往返，断言结构相等、span 不变。
2. 模块指纹：同一 `Program` 在独立编码器实例中产生相同 SHA-256；任何函数体/属性/
   span 变化产生不同值；无 `Debug` 依赖。
3. 拒绝身份型值（函数、Native、Promise、Ptr、StringBuilder）。
4. 循环列表/对象 → 不可缓存；共享但无环的 DAG → 可缓存（`encode_value` 与 DTO 各
   一组用例）。
5. 损坏输入：截断、超长长度字段、非法 tag、超深递归、超大字符串 → 返回错误/None，
   不 panic、不超量分配。
6. 随机字节 fuzz（至少数千组）解码不 panic。

**编码预算**

- `[x, x]` 嵌套 60 层的共享 DAG → 在预算内返回 `None`，不耗尽时间/内存。
- 超大字符串/超长字段 → 拒绝，且不在拒绝前复制超过字节上限。
- 预算内的大输出仍能编码并命中；预算值可通过测试钩子调小验证。
- **计数一致性**：同一输入在 `encode_value` 与 `CachedValue`/postcard 两条路径上
  得到相同 `nodes`；否则边界保证不成立。
- **条目边界**：完整条目刚好在 8 MiB / 200k 节点内 → 写入成功且可读；略超 →
  不写、不产生读取错误；写成功的条目一定能读。

**观察结果跨进程稳定**

7. 四类查询的返回值审计（§2.3）作为测试断言：结果只含允许的 `Value` 形状。
8. 在独立进程/独立解释器中执行同一查询，比较规范字节完全一致；若某结果含进程内
   标识，测试必须失败并促使把该宏标记为不可缓存。

**跨进程 / 跨构建**

9. 同一进程两次 `load` 同一包、同一 `XULO_MACRO_CACHE_DIR`：第一次 `disk_writes > 0`，
   第二次 `disk_hits > 0`，两次 AST/诊断一致。
10. 子进程测试：启动两次编译器（同一可执行文件、同一缓存目录），第二次命中；模拟
    不同 build id/日期目录，确认不命中。
11. build id：同一进程内重复读取得到相同哈希；`current_exe` 不可读时磁盘层禁用
    （注入失败路径）。
12. **build id 成本基准**：Debug/Release 二进制各测一次 `disk_build_id_elapsed`；
    若小项目总编译时间被明显抵消，C0 重评 §4.2 的退路。
13. `XULO_MACRO_CACHE_DISK=readonly` 不写文件；`write` 写入；`XULO_MACRO_CACHE=0`
    完全不读不写。

**失效**

14. 改定义模块/导入模块 → 文件键不同 → miss。
15. 改无关模块 → 仍命中（可达哈希）。
16. 观察不匹配：篡改条目中的观察结果或构造不同上下文 → miss。
17. quota 更低且记录用量超出 → miss。
18. 编译日期不同 → 不同目录 → miss；`set_compile_date` 在首次磁盘访问后拒绝。
19. 失败展开不写条目；下次仍执行并复现诊断。

**安全 / 并发**

20. 缓存目录中放入符号链接/reparse point/目录/超大文件/垃圾文件 → 忽略，不 panic；
    `readonly` 不删除任何文件，`write` 才删除损坏条目。
21. 两个线程/进程并发写同一键 → 最终文件完整。
22. Windows：读者持有文件时写者 rename 失败 → 写者跳过，读者成功读取；不删除目标。
23. Windows：build 目录接近 260 字符、junction/reparse point、只读文件 → 打开失败
    即 miss，不 panic。
24. 只读文件系统/无权限目录 → 静默降级。
25. 陈旧 build 目录：构造超过 `XULO_MACRO_CACHE_BUILD_DAYS` 的 `last-used` → 自动
    删除；当前 build 的 `last-used` 刚刷新 → 不删除；`readonly` 模式不刷新标记、
    不自动删除；`write` 模式每 `MacroCache` 实例最多刷新一次。
26. 读路径除读取目标条目文件外无其他 I/O/网络/进程调用（审计 + 测试）；唯一例外
    是每 `MacroCache` 实例最多一次、仅 `write` 模式的 `last-used` 刷新，以及
    `write` 模式的损坏条目删除。

**配置与清理**

- `XULO_MACRO_CACHE_DISK=yes`（未知值）→ 关闭并只警告一次。
- 相对 `XULO_MACRO_CACHE_DIR` → 按当前工作目录转为绝对路径；根目录缺失/不可创建
  → `disk_disabled`，编译继续。
- `last-used` 通过临时文件 + rename 写入；rename 失败不影响编译。
- 损坏条目在“校验后、删除前”被替换（文件标识变化；不可用时 size/mtime）→ 不删除，
  只返回 miss。

**性能**

27. 宏密集包冷/热两次装载，记录 `disk_hits`、`disk_elapsed`、`disk_build_id_elapsed`、
    总墙钟；只有达到约定阈值（例如热启动改善 ≥ 10% 且无回归）才考虑默认开启。
28. 度量“仅注释/空白改动”导致模块指纹失效的比例，评估 span 过近似的成本。

---

## 8. 分阶段与评审门槛

- **C0（本提案）**：设计评审 + 安全评审；确定编解码、哈希、路径、日期策略、
  编码预算值、exe 哈希成本结论（spike 已完成，见 §4.2）、清理保留期；完成规范
  澄清。
- **C1a `refactor/macro-cache-sha256-postcard`**：把**内存层**的模块/输入/观察/
  输出编码迁移到 SHA-256 + `postcard` + 结构化 AST；不涉及磁盘、build id 或清理。
  `set_compile_date` 的签名变化在此落地。它只改变内部键格式，不改变语言。
- **C1b `feat/macro-cache-disk`**：可执行文件 build id、磁盘读/写、完整条目预算
  预检、原子写、`last-used` 清理、度量。依赖 C1a 合入。
- **C2 加固**：损坏处理、权限/符号链接/reparse、Windows 并发与长路径、fuzz、
  跨进程测试、陈旧 build 清理。
- **C3 安全签字**：威胁模型、路径/解码审计、只读文件系统、缓存投毒测试。
- **C4 评估**：性能数据 + 命中率 + exe 哈希开销；决定是否默认开启。默认开启需要
  单独记录。
- 嵌套宏的磁盘条目（当前建议先只做进程内）留在 C4 之后单独评估。

**进入 C1a/C1b 的前置条件**

- 编解码方案（serde/postcard vs 手写）获批；
- SHA-256 迁移与结构化模块指纹获批（内部键格式变化，不影响语言）；
- 可执行文件 build id 方案获批（包括动态库/失败降级）；C0 的 spike 已给出成本
  结论，C1b 只做 `sha2` 复核，不再等待成本测量；
- 编码节点/字节预算值获批；
- 缓存根目录/清理策略（含 `last-used` 语义与其他 build 保留期）获批；
- `spec/builtins/cache.md` 的“单次编译作用域”澄清为允许可选持久化（或完成 spec
  变更）；
- 循环值检测（`8fcdaa5`）与编码预算（`0238422`）已合入；
- C1a 合入后才能开始 C1b。

---

## 9. 备选方案

| 方案 | 结论 |
|---|---|
| 不做磁盘缓存 | 合规、零风险；如果度量显示跨进程收益不足，应保留现状 |
| 项目内 `.xulo/cache` | 便于清理但污染工作树、易被误提交；不推荐 |
| 全局共享缓存（跨用户/机器） | 需要信任与构建标识协议；列为后续 |
| 只缓存最终展开后的模块 AST | 键需覆盖整模块的所有宏与观察，复杂且更难失效；不推荐 |
| 手写 codec | 零依赖但维护成本高；作为备选 |
| 继续使用 `Debug` 作为模块指纹 | 本构建内可用但跨构建不稳定、过度失效；仅作为临时回退，不进入 C1 |
| 只缓存 derive | 覆盖面窄，仍需完整键/失效；收益不成比例 |

---

## 10. 决策记录

### 10.1 已决定（2026-12-06）

| 项 | 决定 |
|---|---|
| 规范 | 先提案：spec 允许可选持久化，接受后才能进入阶段 2 |
| 编解码 | `serde` + `postcard`；`xulo-core` 增加可选 `serde` feature |
| 哈希 | 全部迁移到 SHA-256 |
| 模块指纹 | 包含 span |
| 源码哈希 | 不加 |
| 编译日期 | 始终计入键 |
| 父宏/嵌套宏 | C1 不缓存磁盘条目（父宏仍按现有规则；子宏只在进程内） |
| build id | 可执行文件的 SHA-256；git/rustc 信息只作诊断 |
| 缓存目录 | 操作系统缓存目录 |
| 预算 | 200k 节点，单值 4 MiB，条目 8 MiB |
| 清理 | 当前 build 14 天 / 256 MiB；其他 build 30 天；全局 1 GiB；提供 CLI |
| Windows | 依赖标准库长路径；build 目录名 32 位十六进制；reparse 用标准库常量 |
| 分支 | C1 拆为 `refactor/macro-cache-sha256-postcard` 与 `feat/macro-cache-disk` |

这些决定替代了前一版的开放问题（编解码、哈希、日期、目录、清理、父宏/嵌套、
源码哈希、build id、预算、`last-used`、Windows、span、C1 拆分）。

### 10.2 待明确规定（阶段 1 补入）

1. **相对 `XULO_MACRO_CACHE_DIR` 的基准**：相对路径按**编译器进程的当前工作目录**
   解析，并在初始化时转为绝对路径；无法规范化时禁用磁盘层。非法值（例如
   `XULO_MACRO_CACHE_DISK=yes`）视为关闭，并每进程最多给一次警告。
2. **根目录不可用**：`LOCALAPPDATA` / `XDG_CACHE_HOME` / 平台缓存目录缺失或不可
   创建时，禁用磁盘层并计入 `disk_disabled`（不 panic，不影响编译）。
3. **`last-used` 写入**：先写同目录临时文件，再原子 rename 到 `last-used`；失败
   静默跳过。该标记只在 `write` 模式、每 `MacroCache` 实例最多刷新一次。
4. **损坏条目的删除**：`write` 模式下删除前用**文件标识**确认是校验时的同一文件：
   Unix `dev + inode`，Windows 卷序列号 + 文件索引；标识不可用时退回 size + mtime。
   已变化或无法确认则**不删除**，只返回 miss。检查与删除之间仍有极短竞争；接受
   “最多多一次 miss”的语义。`readonly` 下从不删除。

### 10.3 外部阻塞

`spec` 的 `add-macro-cache-persistence` 提案（`a7f9e9a`）仍是 `proposed`；在 spec
维护者接受并更新 submodule pin 之前，**不得开始阶段 2**。阶段 1 的决策记录与门禁
可以在接受前完成。

---

## 11. 验收

- 跨进程热启动命中，AST/span/诊断与冷启动逐字节一致；
- 改定义/导入模块失效，改无关模块仍命中；
- 观察/quota/日期/build id/格式版本任一不匹配都不命中；
- 循环值、共享 DAG、身份型值、未知 flags/kind、损坏、截断、超大、符号链接、
  reparse point、无权限目录都只导致 miss，不 panic、不改变编译结果；
- 预算内的大输出仍可编码；超预算不耗尽时间/内存；写成功的条目一定能读（同一组
  节点/字节上限），边界值有测试；
- 陈旧 build 目录按 `last-used` 自动清理，当前 build 不会被误删；`readonly` 不写
  标记也不自动删除；`last-used` 原子写入；
- 非法 `XULO_MACRO_CACHE_DISK` 值只关闭并警告一次；相对缓存目录按 CWD 解析；根目录
  不可用时 `disk_disabled` 且编译继续；
- 损坏条目在删除前被替换时不会被误删（用文件标识确认；不可用时 size/mtime；最多
  多一次 miss）；
- Windows 长路径与 reparse point 打开失败只导致 miss；
- 缓存读路径除目标条目与每 `MacroCache` 实例一次的 `last-used` 外无其他 I/O，且不
  执行任何缓存内容，安全评审清单逐项通过；
- `MacroCacheReport` 提供磁盘命中/写入/跳过/损坏/禁用/字节/耗时与
  `disk_build_id_elapsed` 数据；
- 默认关闭；只有性能与安全数据都达标后才讨论默认开启。
