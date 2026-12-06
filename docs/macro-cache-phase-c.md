# 宏展开缓存：相位 C（磁盘缓存）提案（v14）

**状态**：**已终止（C0 spike 语料不足）**；保留进程内缓存
**日期**：2026-12-06
**关联**：`spec/builtins/cache.md`（规范已接受）、`spec/builtins/execution.md`、
`docs/macro-cache-proposal.md`（相位 A/B 已实现）、`docs/stdlib-layering.md` §5.4
**范围**：`xulo-runtime` 的宏缓存与 `xulo-compiler` 的装载路径

> **终止决定**：C0 命中面 spike 在现有 workspace 测试语料上只得到 **37 次成功展开**
> （2 次 nested，约 5.4% 不可缓存；cross_module/unresolved/identity/cycle/budget
> 均为 0）。5.4% **低于** 25%/10% 复审线——终止依据是“语料规模不具代表性”，不是
> 命中面不足。磁盘层项目终止，现有进程内缓存保持不变。本文件保留为设计记录。

> **摘要**：在现有进程内缓存之上增加**跨进程、跨构建**的磁盘缓存。默认**关闭**，
> 通过环境变量显式开启；缓存只复用 AST，**从不执行缓存内容**；条目按
> `(可执行文件哈希, compile date)` 隔离，文件名与校验使用 SHA-256；写入原子化，
> 任何损坏、版本不符、观察不匹配都退化为 miss。安全评审通过前不默认开启。

> **v14 修订（收尾核实）**：
> 1. 流程例外范围放宽为“本次决策记录前的所有纯文档提交”，并列出涉及的提交。
> 2. 已核实 spec 撤回提交 `36ffee8`：`cat-file` 为 commit，`origin/main` 指向它。
> 3. 明确终止依据是“语料规模不足”，不是 5.4% 命中面（25%/10% 复审线未触发）；
>    并说明 spec `.md` 的 332 处 `#[macro]` 中只有带注解的块可执行。

> **v13 修订（C0 结论）**：spike 完成并触发终止条件；填入 §4.12 实测数据、标记
> 终止，不再进入 C1a/C1b。保留 §4.12 的统计方法与原因分类，供未来重新提案参考。

> **v12 修订（决策回复）**：
> 1. 采用命中面复审阈值：fail-closed 合计 >25% 或单因 >10% → C1a 合入前复审，
>    结论写回 §10.1。
> 2. C0 spike 增加**终止线**：合计不可缓存 >50%，或语料不具代表性 → 终止磁盘层。
> 3. 继续推进 spec 提案；若被拒绝则放弃磁盘层、保留进程内缓存。
> 4. 接受 2026-12-06 之前已推送文档提交的流程例外；此后严格分支。
> 5. v11 合入后删除 v9/v10/v11（远端同样）；rebase + `--ff-only`。

> **v11 修订（第八轮评审）**：
> 1. **解除命中面测量的循环依赖**：C0 先做一次性 spike（不合入）填 §4.12 表；
>    C1a 再把分类实现为正式计数器并复测。
> 2. **复审阈值进入 §10.2**：25% / 10% 是否采用、由谁何时复审，作为待确认项。
> 3. §4.12 表格注明由 C0 spike 填写、C1a 复测；不再要求“C1a 之前先有计数器”。

> **v10 修订（第七轮评审）**：
> 1. 删除 §4.5 残留的“存保守（最大）用量”；计费不确定 → 该宏不可缓存。
> 2. **按原因统计 `disk_uncacheable{reason}`**（cross_module、unresolved_target、
>    nondeterministic_billing、identity_value、cycle、encode_budget、other）。
> 3. C0 一次性 spike 填 §4.12 的占比表，C1a 用正式计数器复测；fail-closed 合计
>    >25% 或单因 >10% 时先复审守卫范围，不等默认开启。

> **v9 修订（第六轮评审）**：
> 1. **不可解析目标也 fail closed**：函数值/方法派发/未知 callee → 该宏不缓存
>    （`disk_uncacheable{unresolved_target}`）；删除“回退整模块指纹”的旧规则，避免
>    漏算定义模块之外的代码。
> 2. **目录上限语义**：写路径保证每键 ≤16 文件；读路径若目录条目 >64，整个目录视为
>    损坏/不可用（miss + `disk_corrupt`），不挑选“最新 64 项”子集。
> 3. **计费不确定 → 不可缓存**：删除“存最大值”的不可实现方案；计费不确定的宏
>    内存与磁盘都不读写。
> 4. 删除 §4.1 中“撤销无 `windows-sys` 限制”的旧句子，与 §10 的 Windows 决定一致。

> **v8 修订（第五轮评审）**：
> 1. **跨模块可达守卫**：静态分析若发现调用目标在定义模块之外，该宏**不缓存**
>    （`disk_uncacheable{cross_module}`）；不可解析目标同样 fail closed
>    （`disk_uncacheable{unresolved_target}`），不回退整模块。
> 2. **Windows 根目录**：C1 只接受默认用户缓存根；`XULO_MACRO_CACHE_DIR` 在 Windows
>    被拒绝并禁用磁盘层（标准库无法验证任意 ACL）；测试用 feature-gated API。
> 3. **变体淘汰明确为 FIFO（按写入时间，不是 LRU）**，新增
>    `disk_variant_evictions`；`variant16` 只用于写侧去重，读路径必须列目录并重放。
> 4. 负缓存覆盖“目录缺失/全部候选失败”；扫描上限 64、读取上限 16 的关系写明。
> 5. **计费确定性**成为前提：同一输入两次执行的 step/memory/depth 必须一致；
>    否则该宏不可缓存（不读写缓存），不采用“存最大值”的不可实现方案。

> **v7 修订（第四轮评审）**：
> 1. **安全承诺修正**：缓存目录写权限等价于控制编译输入；无密钥校验和只防损坏、
>    不防伪造；目录必须用户私有，其他用户可写的目录禁用。
> 2. **实现指纹收紧到可达函数粒度**：逐可达函数 `postcard(FnDef)` 哈希后组合；
>    不可解析目标回退整模块；无关函数改动不再使宏失效。
> 3. **诊断约束**：成功展开不得产生诊断；未来 warning 必须参与输出/键或禁用缓存。
> 4. **多变体改为每变体一个文件**，每键 16 个、按写入时间 FIFO 淘汰；绝对路径不共享列为
>    已知限制；全局 1 GiB 上限默认生效；明确三个可执行文件各自独立缓存。
> 5. 度量增加 `disk_replay_elapsed` / `disk_observations_replayed`；`format_version`
>    说明为兜底检查。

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
> 5. 依赖清单补 `libc`（Unix）；Windows 的 reparse 用标准库常量。后续 Windows 改为
>    仅默认用户缓存根，不再需要 `windows-sys` ACL。修正
>    `lookup_variable` 的返回值描述；补充 spec 提交 `a7f9e9a`（后续 `bbe7667`
>    修订信任边界）的核实方式。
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
- 定义模块 + 导入/当前模块的实现哈希（C1a 将收紧到**可达函数**粒度）；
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

### 2.1 诊断透明性的前提

规范允许缓存“成功展开没有诊断可被压制”。本提案把这个前提写成约束：

- 宏成功展开时**不得产生诊断**（当前 `macro_system` 没有 warning 通道，条件成立）。
- 缓存只保存输出 AST，不保存诊断。若将来宏成功时能产生警告，警告必须成为输出的
  一部分并参与键/观察，或该宏禁用缓存；否则命中会静默丢失警告。
- 缓存命中不得压制 miss 会产生的任何诊断。失败展开不缓存，下一次仍复现同样的错误。

### 2.2 “单次编译作用域”需要澄清（阻塞项）

`spec/builtins/cache.md` 写的是 “The cache is scoped to one compilation of a
package tree.”。本提案把它理解为**失效与正确性作用域**（条目只对同一包树、同一完整
键有效），而不是禁止跨编译持久化；但这是规范性解释。进入 C1 前必须与 spec 维护者
确认。对应 OpenSpec 提案：`spec` 仓库 `changes/add-macro-cache-persistence/`
（状态 `proposed`；提案 `a7f9e9a`，信任边界修订 `bbe7667`）。它尚未并入 xulo 的
pinned spec（`d2ad42d`），所以 pinned checkout 里看不到该目录。核实用：

```text
git -C spec fetch origin
git -C spec show --stat bbe7667
git -C spec ls-tree -r --name-only bbe7667 changes/add-macro-cache-persistence
```

接受后再更新 submodule pin 与 readiness 基线。

建议在 `spec/builtins/cache.md` 增加一段（措辞供评审）：

> A compiler MAY persist successful entries across compilations. A persisted
> entry is untrusted data: the compiler MUST validate its key, build identity,
> compile date, observation answers, and encoding before use, and MUST NOT
> execute cached content. Persistence does not change the key or the
> transparency requirements above.

若规范意图禁止持久化，本提案不实施，或先提交 spec 变更。

### 2.3 与当前实现的对应

- `ast::current_span` 返回调用点 span，`ast::span_of` 只读输入节点的 span；两者都是
  **结构化输入**的函数。当前实现因此只动态记录 `lookup_type` / `lookup_function` /
  `lookup_variable` / `fields_of`；输入逐字节比较覆盖前两者。若以后新增读取输入之外
  的查询，必须加入观察集合。
- 执行了 `ast::call_*` 的父宏当前不缓存。这是**当前实现的保守选择**，不是规范要求：
  spec 允许字面量目标由可达哈希覆盖，因此未来可以放开父宏缓存；C1 不做，留待有
  命中率数据后再评估（§10 #6）。
- 观察集合不进入键的摘要，而是作为条目的候选变体保存并在命中前重放；这比“观察哈希”
  更强（哈希碰撞不会导致错误复用）。

### 2.4 上下文查询返回值审计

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
- **Windows 根目录限制**：标准库无法可靠检查任意目录的 ACL，因此 C1 在 Windows
  **只接受默认的用户缓存根**；设置 `XULO_MACRO_CACHE_DIR` 时禁用磁盘层并每进程
  最多警告一次。测试通过 feature-gated 的 `MacroCache::with_disk_root_for_test`
  （不在生产环境变量中暴露）使用临时目录。C1 不支持 Windows 自定义根；若将来需要，
  另开提案，不在本提案范围内。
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
- **多可执行文件隔离**：`xulo`、`xupm`、`xulo-analyzer` 链接同一 `xulo-runtime`，但
  可执行文件哈希不同，因此各自有独立 build 目录、缓存不共享。这是有意的隔离；若未来
  需要共享，必须设计独立的构建标识协议，而不是复用 exe 哈希。
- 不采用 `git rev-parse HEAD` + `rustc` 组合作为主方案；它无法覆盖未提交改动，且
  build script 的触发规则不可靠。可作为辅助诊断信息。

### 4.3 键、规范编码与文件名

- **统一编码**：AST 类型增加可选 serde 派生；`xulo-runtime::macro_cache` 定义
  `CachedValue` DTO。以下全部使用同一套 `postcard` 结构编码：
  - 实现指纹：可达函数/宏定义的 `postcard(FnDef)` 逐项 SHA-256，再按名字排序组合；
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
- **实现指纹（可达函数粒度）**：不再对整模块 `postcard(Program)` 取指纹。对定义模块中
  从宏实现**静态可达**的每个函数/宏定义分别 `SHA-256(postcard(FnDef))`，按限定名
  排序后组合；宏自身的定义、属性、宏名/`Target`、quota 也计入。span 仍在每个函数体
  编码内，范围是“可达代码”，不是整模块。
  - **可达关系**：复用检查器的静态调用图。当前执行器不解析 `use`，`exec_base` 只
    注册定义模块，因此可达函数在定义模块内。顶层 `let`/常量保守地全部计入（宏可能
    读取其初始化结果）。
  - **跨模块守卫（fail closed）**：若静态分析发现任何调用目标解析到定义模块之外
    （含 import/reexport、其他 module 的函数/宏），该宏**不缓存**，计入
    `disk_uncacheable{cross_module}`；不会只用定义模块指纹继续缓存。
  - **不可解析目标（fail closed）**：函数值、方法派发、未知 callee 等无法静态确定
    的目标，可能指向其他模块；该宏同样**不缓存**，计入
    `disk_uncacheable{unresolved_target}`。不回退到整模块指纹，因为整模块指纹仍可能
    漏掉定义模块之外的代码。
  - **整模块指纹不用于缓存**：`SHA-256(postcard(Program))` 只在诊断/调试中保留，
    不能作为“不可解析目标”的保守回退。只有静态可达集合完整时才会计算并缓存。
  - **导入/当前模块**不再整体计入实现哈希：`ast::lookup_*` 的答案由观察重放覆盖，
    输入已包含调用点。若未来支持跨 module helper，再把对应模块的可达函数加入。
  - **效果**：同一模块中无关函数的改动不再使宏失效；可达 helper/宏定义改动仍失效。
- **哈希**：模块/实现/条目摘要/校验和都迁移到 SHA-256（新增 `sha2` 依赖）。当前
  128 位 FNV 的碰撞风险在磁盘层不可接受（会表现为静默错误复用）。
- 键材料仍是完整字节串：限定宏名、输入规范字节、实现哈希、构建标识、编译日期、
  quota 覆盖值。条目保存**完整键字节**，命中前逐字节比较。
- 文件名：

```text
<root>/v1/<build-id-16>/<YYYY-MM-DD>/<2>/<key16>/<variant16>.mc
```

- `key16` = `SHA-256(key_bytes)` 的前 16 字节（32 个十六进制字符），作为该键的
  目录；`variant16` = `SHA-256(canonical observations)` 的前 16 字节，每个观察组合
  一个独立文件。完整键与观察保存在条目内，目录/文件名碰撞由完整比较裁决。
- 每个变体独立原子写入：同一键的不同观察组合不会互相挤出。每个键最多保留 16 个
  变体，`write` 模式按**写入时间 FIFO** 淘汰最旧（读取不更新 mtime，不是 LRU）；
  `readonly` 只读取最新的 16 个，不删除。`variant16` 只是写入侧的去重文件名，
  **不能用于查找**：读路径必须列 `key16` 目录并逐个重放（§4.7）。
- 同一观察组合重写映射到同一文件；只有计费（step/memory/depth）确定时字节才相同。
  若计费不确定，该宏**不可缓存**（内存与磁盘都不读写），不保存任何用量（§4.8）。
- `<build-id-16>` 只取完整 32 字节 build id 的前 16 字节（32 个十六进制字符），
  降低 Windows 260 字符路径限制的风险；完整 build id 仍在键和条目头部。缓存根
  若是相对路径，先转换为绝对路径；默认不加 `\\?\`（它会关闭路径规范化），依赖
  标准库的 Windows 长路径支持，并用 >260 字符的测试路径验证；测试失败再考虑前缀。
- 前 2 位分片避免单目录过大。
- 编译日期取 `MacroCache.compile_date`（UTC）；同一 `MacroCache` 内固定。
- 输入包含 span 的 `file` 字符串，因此不同绝对路径不会共享条目；这是规范要求，
  不做路径归一化（避免把不同文件误认为相同）。这也是已知限制：不同 worktree /
  checkout / 移动目录后缓存不共享（§6）。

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
        a3/<key16>/<variant16>.mc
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
  - **全局上限默认生效**：`XULO_MACRO_CACHE_SIZE` 默认 1 GiB；超过时从最旧的 build
    目录开始裁剪，但**永不删除当前 build**。设为 `0`/`off` 可关闭全局裁剪。
- 可执行文件哈希意味着每次重新链接都会产生新的 build 目录；按 `last-used` 清理
  其他 build 是必需的，不能只依赖手动清理。
- 同一进程多次 `load` 会各自打开/清理磁盘层；这是可接受的重复 I/O，后续可在进程级
  复用打开状态，不改变正确性。
- 不跟随符号链接/reparse point；无法删除时跳过。

### 4.5 条目格式

单变体一文件、版本化、显式长度、末尾校验：

```text
magic            b"XMC1"
format_version   u16
flags            u16          // 未知位 -> 损坏
build_id_len     u16 + build_id bytes
key_len          u32 + key_bytes
input_len        u32 + input_bytes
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

- 一个文件只保存一个观察组合；同一键的其他变体是同目录下的其他文件。文件名中的
  `variant16` 只用于写侧去重，**不能用于查找**：读路径必须列 `key16` 目录并逐个
  重放（§4.7），命中仍以完整观察序列 + 重放结果为准。
- 观察结果只存规范字节；命中时重放并重新编码比较，不需要反序列化观察结果。
- 输出用 `postcard` + `CachedValue` 序列化；只接受可缓存的值（无函数/宿主句柄/
  `Ptr`/Promise 等身份型值，且无环）。
- **编码预算**：输入、观察结果、输出在编码/序列化前都经过 §4.3 的同一组预算
  （单值 200k 节点 / 4 MiB，完整条目 8 MiB）；超限只放弃缓存，不写条目。共享 DAG
  不得指数展开。`MAX_ENTRY_BYTES` 检查在编码之后，不能替代编码器预算。
- `kind` 当前写入 `type/function/variable/fields`；`current_span`/`span_of` 保留值
  但当前不写入（它们由输入覆盖）。读取端遇到未知/不支持的 `kind` 视为损坏。
- `flags` 的未知非零位视为损坏。
- 上限（**读写共用同一组单位**）：单文件 ≤ `XULO_MACRO_CACHE_MAX_ENTRY`（默认
  8 MiB）、单值 ≤ 4 MiB、每个键最多 16 个变体文件、观察 ≤ 1024、单字符串 ≤ 4 MiB、
  解码递归深度 ≤ 256、节点数 ≤ 200,000（与 `encode_value` 相同）。写路径按完整
  条目预检，超限即不写；读路径使用同样的上限，因此写成功的条目一定能读。
- **变体淘汰**：每键最多 16 个文件；`write` 模式写入新变体前/后按写入时间 FIFO 删除最旧的
  超额文件；`readonly` 只读取最新的 16 个，不删除。淘汰只影响缓存命中，不影响正确性。
- `format_version` 变更时整体换目录/版本；不与旧格式混读。由于 build id（可执行文件
  哈希）已覆盖 AST/编码变化，`format_version` 是兜底检查而不是唯一隔离手段。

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
dir = entry_dir(build_id, compile_date, key)
if in-memory negative set contains key: return None
files = list(dir)
if dir missing or files empty: negative.add(key); return None
if files.len() > MAX_VARIANT_SCAN (=64):
    disk_corrupt += 1; negative.add(key); return None   // whole dir unusable
sort files by mtime desc (at most 64 entries were stat'ed)
for file in files (newest first, at most MAX_VARIANTS = 16):
    open with no-follow/reparse checks; on error -> skip (optionally remove in write_mode)
    if size > MAX_ENTRY_BYTES:
        if write_mode: remove()          // readonly never writes/deletes
        continue
    read magic/version/flags; unknown -> skip
    read build_id; != current -> skip
    read key_bytes; != key -> skip
    verify checksum
    if !quota_fits(budget, file): continue
    if !replay_observations(ctx, file.observations): continue
    output = decode_output(file.output)   // bounded, validated
    validate_output(output)
    return Some(output)
negative.add(key)
return None
```

- 每个变体一个文件；读取时**列 `key16` 目录**。写路径保证每键最多 16 个文件；若目录
  条目 **>64**，整个目录视为损坏/不可用（直接 miss、计入 `disk_corrupt`），不挑选
  子集。否则 stat 全部（≤64）并按 mtime 从新到旧最多尝试 16 个。
- `variant16` 只用于写入去重，**不用于查找**：读路径在重放前不知道观察结果，必须列
  目录并逐个重放。
- 一个变体不匹配（quota/观察/校验）不会阻止同键的其他变体；全部不匹配才 miss。
- 负缓存记录“目录不存在”与“16 个候选全部失败”，同一次编译内不再重复列目录。

- 任何 IO/格式/校验/解码错误都视为 miss。**损坏条目的删除只在 `write` 模式**；
  `readonly` 下只返回 miss，不修改、不删除任何文件。删除前用**文件标识**确认是
  校验时的同一个文件：Unix 比较 `dev + inode`，Windows 比较卷序列号 + 文件索引；
  标识不可用时退回 size + mtime。已变化或无法确认则**不删除**，只返回 miss。检查与
  删除之间仍有极短竞争，接受“最多多一次 miss”的语义。
- **负缓存**：目录不存在，或最多 16 个候选全部失败时记录 key；同一次编译内再次调用
  不再列举目录/读取文件，避免重复 miss 的 I/O。
- 命中后把条目放入进程内 `MacroCache`，后续调用不再读盘。
- 输出 AST 的 span 做**基本合理性校验**：`start <= end`、
  `end <= max(定义模块源长, 当前模块源长)`。这只是拒绝明显越界的值，不证明 span 在
  语义上正确；正确性仍由完整键、观察重放与构建标识保证。
- 命中后按现有逻辑计入 quota；解码失败不得部分使用。
- 读路径只列目标键目录并读取最多 16 个变体文件，不进行其他 I/O/网络/进程调用；
  写例外仅限 `write` 模式的 §4.4 `last-used` 标记（每 `MacroCache` 实例最多一次）
  与损坏条目删除，`readonly` 下两者都不发生。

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
dir = entry_dir(build_id, compile_date, key)
final = dir / <sha256(observation_bytes)[..16]>.mc
mkdir -p dir (0700 on Unix)
prune_variants(dir, keep = 15, newest by mtime)  // then write the 16th
tmp = dir / .<variant>.<pid>.<rand>.tmp
write tmp; sync_all (best effort)
rename tmp -> final
```

- 每个变体独立文件；写入不会覆盖/挤出同键的其他观察组合。同一观察组合映射到同一
  文件；计费确定时字节相同，rename 幂等；计费不确定时该宏**不可缓存**（不写不读），
  不能存最大/偏低的用量。
- **计费确定性前提**：同一实现/输入/观察下，解释器的 `step_used` / `memory_used` /
  `depth_used` 必须确定；否则不能用历史用量放行命中。测试见 §7；违反时该宏不可缓存
  （内存与磁盘都不读写）。**不采用“存最大值”**：写入只执行一次，无法知道最大值。
- `prune_variants` 只在 `write` 模式执行；`readonly` 在函数开头已返回。
- 写入是**尽力而为**：磁盘满、权限不足、只读文件系统、rename 失败都静默跳过。
- **Windows**：`std::fs::rename` 在目标被另一个进程打开（未带 `FILE_SHARE_DELETE`）
  时可能失败。此时**跳过写入**，不删除目标文件（删除也会失败，且会破坏并发读者）。
  计数 `disk_write_skipped`。
- Unix：rename 原子替换；读者只看到完整旧文件或完整新文件。
- 不写“未命中”标记；负缓存只在进程内。
- 同键多观察变体：每个变体独立文件，互不覆盖；每键最多 16 个，按写入时间 FIFO 淘汰最旧。
  丢失变体只导致 miss，不影响正确性。
- 失败展开不写入（规范）。

### 4.9 并发

- 读者只看到完整文件：写入先落到同目录临时文件，再原子 rename。
- 两个进程同时写同一键的**不同**变体：各自写各自的文件，互不覆盖；同一变体最后
  rename 者胜出，内容确定相同。读者只看到完整文件，不会交错。
- Windows 上“读者持有文件 + 写者 rename”只导致写者跳过；读取方仍得到完整文件。
- 清理与写入并发：清理只删除旧日期/旧构建目录；删除正在写的临时文件最多让该次写
  失败，不影响编译。
- 不引入全局锁；缓存正确性不依赖跨进程协调。

### 4.10 安全

磁盘缓存是**未信任输入**，但先说清信任边界：

- **缓存目录的写权限等价于控制该用户的编译输入**。这与 `build.rs`、`PATH`、编译器
  可执行文件本身是同一类本地信任根；不是“最多导致 miss”。
- 校验和是**无密钥 SHA-256**，只用于检测损坏/截断，**不防伪造**。能写缓存目录的人
  可以重新计算校验和，构造一个通过键比较与观察重放的条目，从而把错误 AST 注入
  编译结果；这会产生错误的编译输出，而不是 miss。
- 因此，**缓存目录必须是用户私有、其他用户不可写**（Unix `0700`/`0600`，Windows
  用户缓存目录默认 ACL）。编译器不得使用可被其他用户写入的缓存目录；权限不足时
  禁用磁盘层。C1 不做加密签名：密钥与缓存同在一个用户账户内，收益有限；共享/跨用户
  存储需要单独的密钥管理与提案。
- 在该权限边界内，以下检查负责“损坏/陈旧数据不误用”，而不是“防伪造”：
  - **绝不执行缓存内容**：只反序列化为 `Value`/AST 并交回展开器；没有 `eval`、没有
    路径/命令/网络调用。**缓存模块内不使用 `unsafe`**（解释器 FFI 的其他 `unsafe`
    不受此限制）。
  - **有界解码**：先看文件长度，上限 8 MiB；所有长度字段在读取前与剩余字节比较；
    递归深度/节点数/字符串长度都有限制。
  - **校验和**：SHA-256 覆盖条目全部字节；不匹配即丢弃（仅表示损坏，不表示可信）。
  - **键隔离**：build id、format version、编译日期、完整键字节逐项比较；旧版本/
    旧日期/旧构建不可达。
  - **路径安全**：
    - Unix：用 `O_NOFOLLOW` 打开（通过 `OpenOptionsExt::custom_flags` + `libc`），
      避免 `symlink_metadata` 与 open 之间的 TOCTOU；
    - Windows：用 `OpenOptionsExt::custom_flags` 传
      `FILE_FLAG_OPEN_REPARSE_POINT`（`0x0020_0000`）打开，再用
      `MetadataExt::file_attributes()` 检查 `FILE_ATTRIBUTE_REPARSE_POINT`
      （`0x0000_0400`）；标准库即可，不需要 `windows-sys`。只做“打开前检查”仍有
      TOCTOU，按句柄检查才是可靠的。
    - 若平台无法可靠检查，TOCTOU 的后果最多是 miss 或读取一个攻击者本就可读的
      文件；内容仍要过键、校验和与解码检查。
    - **路径长度**：build 目录名只取 32 个十六进制字符；缓存根先转绝对路径，默认
      不加 `\\?\`，用 >260 字符测试路径验证标准库的长路径支持；失败再按测试结果
      决定。打开失败按 miss 处理，不 panic。
  - **权限**：Unix 上目录 `0700`、文件 `0600`，并检查不是其他用户可写；Windows
    **只使用默认用户缓存根**（依赖用户 profile 的 ACL），`XULO_MACRO_CACHE_DIR`
    在 Windows 被拒绝并禁用磁盘层；不做无法验证的 ACL 猜测。
  - **拒绝路径**：任何解析失败都返回 miss，不 panic、不部分信任。损坏条目的删除只在
    `write` 模式执行；`readonly` 下保持文件不变。
- **威胁模型**：在用户私有的缓存目录内，损坏/陈旧数据最多导致 miss；若攻击者能写
  该目录，则视为能控制编译输入，缓存无法提供真实性保证。评审必须把“目录权限”
  作为前提，而不是把校验和当作安全边界。

### 4.11 度量

在现有 `MacroCacheReport` 上增加（仅诊断，不进入语言输出）：

```text
disk_hits, disk_misses, disk_writes, disk_write_skipped, disk_corrupt,
disk_disabled, disk_bytes_read, disk_bytes_written, disk_elapsed,
disk_build_id_elapsed, disk_replay_elapsed, disk_observations_replayed,
disk_variant_evictions, disk_uncacheable_total
disk_uncacheable{reason}:
  cross_module, unresolved_target, nondeterministic_billing,
  identity_value, cycle, encode_budget, other
```

- `disk_variant_evictions`：FIFO 淘汰的变体数，供 C4 判断是否要改成 LRU。
- `disk_uncacheable{reason}`：按原因统计成功但没有缓存的展开，用于评估 fail-closed
  守卫的命中面。`disk_uncacheable_total` 是各原因之和。
- `disk_replay_elapsed` / `disk_observations_replayed` 用于 C4 评估“观察很多的宏”是否
  把命中收益吃掉；只在诊断中输出。

- `XULO_MACRO_CACHE_REPORT=1` 时在 stderr 打印一行 JSON 摘要，供集成测试与用户观测。
- 默认静默；不影响诊断码或 stdout。

### 4.12 命中面与不可缓存原因测量

fail-closed 守卫可能让真实宏的磁盘命中面变得很小；测量分两步，避免“先有计数器还是先有
数据”的循环依赖：

1. **C0 spike（一次性，不合入）**：在现有代码上临时加分类计数（或写一次性分析脚本），
   对现有语料统计成功但未缓存的原因，填入下表；spike 不进入 `master`，也不新增正式 API。
2. **C1a 正式实现**：把同一分类实现为 `disk_uncacheable{reason}` 计数器，并在合入前
   复测；若与 C0 spike 偏差较大，说明原因。

- **原因**：`cross_module`、`unresolved_target`、`nondeterministic_billing`、
  `identity_value`、`cycle`、`encode_budget`、`other`。
- **语料**：仓库现有的宏测试与示例（`crates/xulo-runtime/tests/macro_system.rs`、
  `crates/xulo-compiler/tests/module_system.rs` 的宏夹具、`crates/xulo-examples` 中的
  derive/function/attribute 宏、spec conformance 中的 `// ok` 宏示例）。
- **填表责任人/阶段**：C0 spike 执行者已填写下表；C1a 未启动，不再复测。

| 原因 | 次数 | 占成功展开比例 |
|---|---:|---:|
| `cross_module` | 0 | 0% |
| `unresolved_target` | 0 | 0% |
| `nondeterministic_billing` | 0 | 0% |
| `identity_value` | 0 | 0% |
| `cycle` | 0 | 0% |
| `encode_budget` | 0 | 0% |
| `other`（嵌套调用） | 2 | 5.4% |
| **合计不可缓存** | **2** | **5.4%** |

**C0 spike 结果（2026-12-06，一次性分支，未合入）**：

- 语料：`cargo test --workspace --exclude xulo-analyzer`，包含 runtime/compiler 的宏
  测试、`xulo-cli` 的 examples 与 spec conformance、`xulo-examples`。spec 的 `.md`
  中约有 332 处 `#[macro]` 文本，但其中只有带 `// ok` 等注解的块会被 conformance
  harness 编译；其余多是说明性、拒绝示例或归档提案，不构成可执行语料。
- 成功展开 **37** 次；不可缓存 **2** 次（均为 `ast::call_*` 的父宏，归入 `other`，
  5.4%）。
- cross_module/unresolved/identity/cycle/budget 均为 0；这不代表真实项目中没有，
  而是测试语料没有覆盖。
- **复审线未触发**：5.4% 低于 25%，单因 2 次也低于 10%。**终止不是命中面不足，
  而是样本规模不足**（§10.1 的“语料不具代表性”条款）。
- **结论**：终止磁盘层项目，保留进程内缓存。若未来有更大的真实项目语料，可用新的
  提案重新评估；本表保留为记录。

- **复审与终止**：
  - 复审线（§10.1 已决定）：fail-closed 合计 >25% 或单因 >10% → 在 C1a 合入前
    由提案作者与评审者共同复审守卫范围。
  - 终止线（§10.1 已决定）：spike 合计不可缓存 >50%，或语料规模不足以代表真实
    使用 → 终止磁盘层项目，保留进程内缓存。
  - 复审可选方向：对**已解析**的跨模块目标实现跨模块可达哈希（把目标模块的可达
    函数并入实现指纹），然后放开 `cross_module`；不可解析目标仍 fail closed。
- 该测量只影响诊断与提案，不改变编译结果。

---

## 5. 与现有实现的关系

- `MacroCache` 仍是唯一入口；磁盘层作为它的后端，不改变 `invoke_macro` 的语义。
- `ExpansionWorld` 增加每模块 `source_len`（span 校验）、函数索引/可达图与 SHA-256
  函数指纹；现有 128 位路径迁移到 256 位。C1a 把实现哈希从整模块收紧到可达函数，
  并对定义模块外的已解析目标执行 fail-closed 守卫。
- `encode_value` 的环检测（`8fcdaa5`）与节点/字节预算（`0238422`）已落地；磁盘
  DTO 复用同样的路径栈与预算策略。
- 成功展开无诊断是当前前提；若新增 warning 通道，必须纳入输出/键或禁用缓存。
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
| 缓存目录被恶意写入 | 目录权限是信任边界；校验和只防损坏、不防伪造；不执行缓存内容；其他用户可写的目录禁用 |
| 并发写损坏 | 临时文件 + 原子 rename；Windows rename 失败跳过 |
| 读者/写者冲突（Windows） | 写者静默跳过；读者保留完整旧文件；专项测试 |
| 符号链接 TOCTOU | Unix `O_NOFOLLOW`；Windows 用 reparse 标志打开后按句柄检查；最坏是 miss |
| Windows 路径过长 | build 目录名取 32 hex；根转绝对路径；依赖标准库长路径；测试验证后再考虑 `\\?\`；失败即 miss |
| exe 哈希启动开销 | C1 计入 `disk_build_id_elapsed` 并基准；过高则 C0 重评退路 |
| 陈旧 build 目录累积 | `last-used` 标记/最新 mtime；自动删除超过 30 天的其他 build |
| 可达函数粒度 | 只哈希静态可达函数；不可解析目标或定义模块外的已解析目标 → 不缓存 |
| 跨模块静默漏算 | 静态分析发现定义模块外目标 → fail closed（`disk_uncacheable{cross_module}`） |
| Windows 自定义目录 ACL 无法验证 | C1 只接受默认用户缓存根；`DIR` 在 Windows 拒绝并禁用 |
| 绝对路径进入键 | 不同 worktree/checkout/移动目录不共享缓存；列为已知限制，不做路径归一化 |
| 多变体互相挤出 | 每变体独立文件；每键 16 个，按写入时间 FIFO 淘汰；`readonly` 不删除 |
| 计费不确定 | step/memory/depth 必须确定；否则该宏不可缓存（不读写） |
| 成功展开产生诊断 | 当前无 warning 通道；未来必须把诊断纳入输出/键，或禁用缓存 |
| 磁盘膨胀/互相清理 | 当前 build 限额 + 其他 build 按 last-used 清理；全局上限默认 1 GiB |
| 每日失效 | 规范要求日期在键里；接受同日内复用，跨日重算 |
| 小宏写入比执行更贵 | 度量后设最小条目阈值或按宏大小采样；默认关闭直到数据支持 |
| 编译日期与目录不一致 | 单一 `compile_date` 字段；`set_compile_date` 仅首次访问前允许 |

---

## 7. 测试计划

**规范编码 / 编解码**

1. 对宏测试语料中的所有输出形状做 `Value -> CachedValue -> bytes -> CachedValue -> Value`
   往返，断言结构相等、span 不变。
2. 实现指纹（可达函数粒度）：同一可达集合在独立编码器实例中产生相同 SHA-256；
   可达函数体/属性/span 变化产生不同值；**同一模块中无关函数**变化不改变指纹；
   不可解析目标 → 不可缓存（不回退整模块）；无 `Debug` 依赖。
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

7. 四类查询的返回值审计（§2.4）作为测试断言：结果只含允许的 `Value` 形状。
8. 在独立进程/独立解释器中执行同一查询，比较规范字节完全一致；若某结果含进程内
   标识，测试必须失败并促使把该宏标记为不可缓存。

**跨进程 / 跨构建**

9. 同一进程两次 `load` 同一包、同一缓存根（Unix 用 `XULO_MACRO_CACHE_DIR`；Windows
   用 feature-gated 的临时根 API）：第一次 `disk_writes > 0`，第二次 `disk_hits > 0`，
   两次 AST/诊断一致。
10. 子进程测试：启动两次编译器（同一可执行文件、同一缓存目录），第二次命中；模拟
    不同 build id/日期目录，确认不命中。Windows 用带测试 feature 的 helper 传递
    临时根，不使用生产环境变量。
11. build id：同一进程内重复读取得到相同哈希；`current_exe` 不可读时磁盘层禁用
    （注入失败路径）。
12. **build id 成本基准**：Debug/Release 二进制各测一次 `disk_build_id_elapsed`；
    若小项目总编译时间被明显抵消，C0 重评 §4.2 的退路。
13. `XULO_MACRO_CACHE_DISK=readonly` 不写文件；`write` 写入；`XULO_MACRO_CACHE=0`
    完全不读不写。

**多变体**

- 同一键、两个不同的观察组合 → 两个文件，均可命中，互不覆盖。
- 每键上限 16：写入第 17 个变体时，`write` 模式**按写入时间 FIFO**删除最旧；读取
  不更新 mtime，因此不是 LRU；`disk_variant_evictions` 递增。
- `readonly` 只读最新 16 个，不删除。
- 同一观察组合重写映射到同一文件；若计费确定，字节相同；若计费不确定，按 §4.8
  的规则处理（最后写入者胜出，usage 取保守值）。
- **负缓存**：目录不存在或最多 16 个候选全部失败时记录 key；同一次编译内再次调用
  不再列举目录/读取文件（用测试计数器验证）。

**诊断**

- 成功展开不产生诊断；缓存命中与 miss 的 AST、诊断集合一致。
- 若将来加入成功时的 warning 通道，测试必须保证 warning 参与输出/键，或该宏禁用
  缓存；否则命中会静默丢失诊断。

**计费确定性**

- 同一宏、输入、观察执行两次，`step_used`/`memory_used`/`depth_used` 完全一致；
  否则该宏不可缓存（内存与磁盘都不读写）；不采用“存最大值”的不可实现方案。

**多样本命中面**

- 为每种不可缓存原因各构造一个宏，断言对应 `disk_uncacheable{reason}` 加一，
  `disk_uncacheable_total` 为各原因之和。
- C0 spike 用现有宏语料填 §4.12 的占比表；C1a 用正式计数器复测并在合入前更新。
  若触发复审阈值，先评审守卫范围。

**失效**

- 改**可达** helper/宏定义 → 实现哈希不同 → miss。
- 宏的调用目标解析到定义模块之外 → **不缓存**（`disk_uncacheable{cross_module}`），第二次仍
  不命中；这是未来 `use`/跨模块调用的失败即关闭守卫。
- 改同一模块中**无关函数** → 仍命中（可达粒度）。
- 不可解析调用目标（函数值/方法派发/未知 callee）→ **不缓存**
  （`disk_uncacheable{unresolved_target}`），第二次仍不命中。
- 改导入模块中被 `ast::lookup_*` 查询的声明 → 观察重放不匹配 → miss。
- 改导入模块中未被查询的函数 → 仍命中。
- 改完全无关的模块 → 仍命中。
- 观察不匹配：篡改条目中的观察结果或构造不同上下文 → miss。
- quota 更低且记录用量超出 → miss。
- 编译日期不同 → 不同目录 → miss；`set_compile_date` 在首次磁盘访问后拒绝。
- 失败展开不写条目；下次仍执行并复现诊断。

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
26. 读路径除列出目标键目录、读取最多 16 个变体文件外无其他 I/O/网络/进程调用
    （审计 + 测试）；唯一例外是每 `MacroCache` 实例最多一次、仅 `write` 模式的
    `last-used` 刷新，以及 `write` 模式的损坏条目删除。

**配置与清理**

- `XULO_MACRO_CACHE_DISK=yes`（未知值）→ 关闭并只警告一次。
- 相对 `XULO_MACRO_CACHE_DIR` → 按当前工作目录转为绝对路径；根目录缺失/不可创建
  → `disk_disabled`，编译继续。
- **Windows**：设置 `XULO_MACRO_CACHE_DIR` → 禁用磁盘层并警告一次；默认用户缓存根
  可用；测试用 feature-gated 的临时根 API（不走环境变量）。
- `last-used` 通过临时文件 + rename 写入；rename 失败不影响编译。
- 损坏条目在“校验后、删除前”被替换（文件标识变化；不可用时 size/mtime）→ 不删除，
  只返回 miss。
- 键目录条目 >64 → 整个目录视为损坏（`disk_corrupt`）并 miss，不挑选子集/不 stat
  全部。
- 负缓存：目录缺失或 16 个候选全部失败后，同一编译内不重复列目录。

**性能**

27. 宏密集包冷/热两次装载，记录 `disk_hits`、`disk_elapsed`、
    `disk_build_id_elapsed`、`disk_replay_elapsed`、`disk_observations_replayed`、总
    墙钟；评估观察很多的宏是否把命中收益吃掉。只有达到约定阈值（例如热启动改善
    ≥ 10% 且无回归）才考虑默认开启。
28. 度量“仅注释/空白改动”导致**可达函数**指纹失效的比例，评估 span 过近似的成本。

---

## 8. 分阶段与评审门槛

- **C0（本提案）**：设计评审 + 安全评审；命中面 spike 已完成（§4.12），语料不足
  触发终止线；**项目终止**，不进入 C1a/C1b。`spec` 提案同步撤回。

> 以下 C1a/C1b/C2/C3/C4 保留为设计记录，**未启动**。
- **C1a `refactor/macro-cache-sha256-postcard`**：把**内存层**的模块/输入/观察/
  输出编码迁移到 SHA-256 + `postcard` + 结构化 AST；增加**可达函数静态索引/调用图**
  与**跨模块/不可解析目标的 fail-closed 守卫**，实现指纹改为可达函数粒度（span 包含
  在函数体内）；新增按原因统计的 `disk_uncacheable{reason}`，用正式计数器复测 §4.12
  的命中面表。不涉及磁盘、build id 或清理。`set_compile_date` 的签名变化、诊断约束
  与计费确定性测试在此落地。
- **C1b `feat/macro-cache-disk`**：可执行文件 build id、磁盘读/写、完整条目预算
  预检、原子写、多变体文件、FIFO 淘汰、`last-used` 清理、Windows 默认根限制、
  度量。依赖 C1a 合入。
- **C2 加固**：损坏处理、权限/符号链接/reparse、Windows 并发与长路径、fuzz、
  跨进程测试、陈旧 build 清理。
- **C3 安全签字**：威胁模型（目录权限是信任边界）、路径/解码审计、只读文件系统、
  伪造条目无法被校验和阻止的边界测试。
- **C4 评估**：性能数据 + 命中率 + exe 哈希开销 + 观察重放成本；决定是否默认开启。
  默认开启需要单独记录。
- 嵌套宏的磁盘条目（当前建议先只做进程内）留在 C4 之后单独评估。

**进入 C1a/C1b 的前置条件**

- 编解码方案（serde/postcard vs 手写）获批；
- SHA-256 迁移与**可达函数粒度**实现指纹获批（内部键格式变化，不影响语言）；
- 可执行文件 build id 方案获批（包括动态库/失败降级）；C0 的 spike 已给出成本
  结论，C1b 只做 `sha2` 复核，不再等待成本测量；
- 编码节点/字节预算值获批；
- 缓存根目录/清理策略（含 `last-used` 语义与其他 build 保留期）获批；
- `spec/builtins/cache.md` 的“单次编译作用域”澄清为允许可选持久化（或完成 spec
  变更）；
- 循环值检测（`8fcdaa5`）与编码预算（`0238422`）已合入；
- C0 命中面 spike 已填 §4.12，且复审阈值已确认；若触发，先评审守卫范围；
- C1a 用正式计数器复测 §4.12；若与 spike 偏差大或触发阈值，先复审；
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
| 规范 | **继续推进** spec 提案；接受后才能进入阶段 2；若拒绝，放弃磁盘层，保留进程内缓存 |
| 编解码 | `serde` + `postcard`；`xulo-core` 增加可选 `serde` feature |
| 哈希 | 全部迁移到 SHA-256 |
| 实现指纹 | **可达函数粒度**；span 包含在函数体内；定义模块外的已解析目标或不可解析目标 → **不缓存** |
| 信任边界 | 缓存目录写权限等价于控制编译输入；校验和只防损坏；目录必须用户私有 |
| Windows 根 | 只接受默认用户缓存根；`XULO_MACRO_CACHE_DIR` 在 Windows 拒绝并禁用；
  不引入 `windows-sys` ACL |
| 诊断 | 成功展开不得产生诊断；未来 warning 必须参与输出/键，或禁用缓存 |
| 多变体 | 每个观察组合一个文件；每键 16 个，`write` 按**写入时间 FIFO**淘汰（非 LRU） |
| 计费 | 同一输入两次执行的 step/memory/depth 必须确定；否则该宏不可缓存 |
| 命中面 | C0 一次性 spike 填 `disk_uncacheable{reason}` 表，C1a 复测；**采用 25%/10% 复审阈值**；由提案作者与评审者共同复审，结论写回 §10.1 |
| spike 终止线 | 合计不可缓存 **>50%**，或语料不具代表性 → 终止磁盘层项目 |
| C0 spike | 2026-12-06：37 次成功展开、2 次 nested（5.4%）；25%/10% 复审线未触发，终止因样本规模不足 → 终止磁盘层，保留进程内缓存 |
| 流程例外 | 接受本次决策记录之前的**所有纯文档提交**为例外，不改写历史；包括 `939c9bf`、`6b3bd64`、`5eb2171`、`34d2217`、`6b40974`、`e62bc69`、`a1d7aa9`、`b8b0fa4`、`2d82f09`、`1a5aef2`、`40695a6`。此后所有改动（含文档）严格先建分支 |
| 分支清理 | v11 rebase 到最新 `master` 后 `--ff-only` 合入，删除 v9/v10/v11（远端同样） |
| 绝对路径 | 进入键；不同 worktree/checkout/移动目录不共享（已知限制） |
| 可执行文件 | `xulo`/`xupm`/`xulo-analyzer` 各自独立 build id 与缓存；这是有意隔离 |
| 源码哈希 | 不加 |
| 编译日期 | 始终计入键 |
| 父宏/嵌套宏 | C1 不缓存磁盘条目（父宏仍按现有规则；子宏只在进程内） |
| build id | 可执行文件的 SHA-256；git/rustc 信息只作诊断 |
| 缓存目录 | 操作系统缓存目录 |
| 预算 | 200k 节点，单值 4 MiB，条目 8 MiB |
| 清理 | 当前 build 14 天 / 256 MiB；其他 build 30 天；全局 1 GiB 默认生效；提供 CLI |
| Windows | 依赖标准库长路径；build 目录名 32 位十六进制；reparse 用标准库常量；**自定义根仅 Unix**，Windows 只接受默认用户缓存根（不引入 `windows-sys` ACL） |
| 分支 | C1 拆为 `refactor/macro-cache-sha256-postcard` 与 `feat/macro-cache-disk` |

这些决定替代了前一版的开放问题（编解码、哈希、日期、目录、清理、父宏/嵌套、
源码哈希、build id、预算、`last-used`、Windows、span、C1 拆分）。

### 10.2 待明确规定（项目已终止；保留为未来重新提案的默认值）

> 磁盘层已按 C0 结论终止，以下 1–4 项不再需要当前决策；保留供未来重新提案参考。

1. **相对 `XULO_MACRO_CACHE_DIR` 的基准**：相对路径按**编译器进程的当前工作目录**
   解析，并在初始化时转为绝对路径；无法规范化时禁用磁盘层。非法值（例如
   `XULO_MACRO_CACHE_DISK=yes`）视为关闭，并每进程最多给一次警告。**Windows 上该
   变量本身不被接受**：禁用磁盘层并警告，避免无法验证的 ACL。
2. **根目录不可用**：`LOCALAPPDATA` / `XDG_CACHE_HOME` / 平台缓存目录缺失或不可
   创建时，禁用磁盘层并计入 `disk_disabled`（不 panic，不影响编译）。
3. **`last-used` 写入**：先写同目录临时文件，再原子 rename 到 `last-used`；失败
   静默跳过。该标记只在 `write` 模式、每 `MacroCache` 实例最多刷新一次。
4. **损坏条目的删除**：`write` 模式下删除前用**文件标识**确认是校验时的同一文件：
   Unix `dev + inode`，Windows 卷序列号 + 文件索引；标识不可用时退回 size + mtime。
   已变化或无法确认则**不删除**，只返回 miss。检查与删除之间仍有极短竞争；接受
   “最多多一次 miss”的语义。`readonly` 下从不删除。

### 10.3 外部提案状态

`spec` 的 `add-macro-cache-persistence` 提案（提案 `a7f9e9a`，信任边界修订
`bbe7667`）已按 C0 终止结论**撤回并归档为 rejected**（提交 `36ffee8`），目录移到
`changes/archive/add-macro-cache-persistence/`。已核实：`git -C spec cat-file -t
36ffee8` 返回 `commit`，`origin/main` 指向 `36ffee8`，归档目录在该提交中存在。
xulo 的 submodule pin 仍为 `d2ad42d`；阶段 2/3 已随项目终止。

---

## 11. 验收

- 跨进程热启动命中，AST/span/诊断与冷启动逐字节一致；
- 改**可达**函数/宏定义失效；改同一模块中无关函数仍命中；不可解析目标或定义模块外
  的已解析目标 → 不缓存；
- 改导入模块中被查询的声明 → 观察不匹配 → miss；未被查询的函数改动仍命中；
- 观察/quota/日期/build id/格式版本任一不匹配都不命中；
- 多个观察变体各自成文件、可同时命中；每键 16 个上限**按写入时间 FIFO** 淘汰
  （不是 LRU），`disk_variant_evictions` 记录；`readonly` 不淘汰；
- 成功展开无诊断；若未来增加 warning，测试保证其参与缓存或禁用缓存；
- 缓存目录权限是信任边界：其他用户可写的目录不得使用；校验和只声明为损坏检测；
- Unix 自定义根可用；Windows 只接受默认用户缓存根，设置 `DIR` 时禁用并警告；
- 宏的调用目标解析到定义模块之外或不可解析 → 不缓存；C0 spike 填 §4.12，C1a 用
  正式计数器复测；触发阈值时先复审；
- 计费（step/memory/depth）对同一输入确定；否则该宏不可缓存（不读写）；
- 循环值、共享 DAG、身份型值、未知 flags/kind、损坏、截断、超大、符号链接、
  reparse point、无权限目录都只导致 miss，不 panic、不改变编译结果；键目录 >64
  条目视为损坏并 miss；
- 预算内的大输出仍可编码；超预算不耗尽时间/内存；写成功的条目一定能读（同一组
  节点/字节上限），边界值有测试；
- 陈旧 build 目录按 `last-used` 自动清理，当前 build 不会被误删；`readonly` 不写
  标记也不自动删除；`last-used` 原子写入；
- 非法 `XULO_MACRO_CACHE_DISK` 值只关闭并警告一次；相对缓存目录按 CWD 解析；根目录
  不可用时 `disk_disabled` 且编译继续；
- 损坏条目在删除前被替换时不会被误删（用文件标识确认；不可用时 size/mtime；最多
  多一次 miss）；
- Windows 长路径与 reparse point 打开失败只导致 miss；
- 不同 worktree/checkout/移动目录因绝对路径进入键而不共享缓存（已知限制，文档记录）；
- 全局 1 GiB 上限默认生效；当前 build 与 `readonly` 不会被误删；
- 缓存读路径除目标键目录与最多 16 个变体文件、每 `MacroCache` 实例一次的
  `last-used` 外无其他 I/O，且不执行任何缓存内容，安全评审清单逐项通过；
- `MacroCacheReport` 提供磁盘命中/写入/跳过/损坏/禁用/字节/耗时、
  `disk_build_id_elapsed`、`disk_replay_elapsed`、`disk_observations_replayed`、
  `disk_variant_evictions`、`disk_uncacheable_total` 与按原因的
  `disk_uncacheable{reason}` 数据；
- 默认关闭；只有性能与安全数据都达标后才讨论默认开启。
