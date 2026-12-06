# 宏展开缓存：实现提案（v11）

**状态**：相位 B + 可达实现哈希 + 每次编译度量已实现；**相位 C 已终止**
**日期**：2026-12-06
**关联**：`spec/builtins/cache.md`（规范已接受）、`spec/builtins/execution.md`、
`docs/stdlib-layering.md` §5.4、§7.2
**范围**：`xulo-runtime` 的宏展开器（`crates/xulo-runtime/src/macro_system.rs`）及其
在 `xulo-compiler` 的调用方

> **v11 修订（相位 C 终止）**：C0 命中面 spike 在整个 workspace 测试语料上只有
> 37 次成功展开（2 次 nested，约 5.4%），语料规模不足；按预定终止线，磁盘层项目
> 终止，spec 提案 `add-macro-cache-persistence` 归档为 rejected。进程内缓存保持
> 不变；详见 `docs/macro-cache-phase-c.md`。

> **v10 修订（度量）**：`LoadedModules.macro_cache` 暴露本次装载的
> `MacroCacheReport { enabled, stats, elapsed }`，包含 hits/misses/uncacheable/
> evictions 与宏展开墙钟时间。它只用于诊断与测试，不进入语言输出；跨构建累计
> 仍留给相位 C。

> **v9 修订（可达实现哈希）**：实现哈希从“全部模块”收紧为“定义模块 + 导入/当前
> 模块”：`exec_base` 只注册定义模块，`ast::lookup_*` 只读 `ctx.base`，`use` 在运行时
> 是 no-op。无关模块变化不再使条目失效；定义模块缺失时回退到 world 指纹。

> **v8 修订（相位 B）**：加入上下文观察记录/重放/结构比较，查询过上下文的宏现在可
> 命中；嵌套 `ast::call_*` 的子宏可独立缓存（父宏因依赖调用结果仍不可缓存）；缓存
> 增加条目数/字节上限与 FIFO 淘汰。默认开启，`XULO_MACRO_CACHE=0` 关闭。

> **v7 修订（实现对齐）**：相位 A 只缓存**顶层**、未查询上下文、未经 `ast::call_*`
> 的展开；观察记录/重放与嵌套缓存移到相位 B。默认开启（`XULO_MACRO_CACHE=0` 关闭）。
> 条目不存 observations；quota 用剩余预算比较；`depth_used` 取调用链深度（相位 A
> 的保守下界）。带 imports 的兼容入口禁用缓存。

> **v6 修订**：写清 `ModuleMacros.raw` 从 `Program` 改为 `Rc<Program>` 的所有构造点
> （`module.rs:428`、`:459`、`:528`、`:551`、`:597`）；更正 `ModuleWorld` 的描述
> ——它同样在展开前构建并被 `expand_macros` 使用（`module.rs:175`、`:497`），与
> `ExpansionWorld` 用途不同、保持分离。

> **v3 修订（保留）**：`ExpansionWorld` 的完整性来自 `xulo-compiler::module::load` 在
> `expand_macros` 之前完成整棵模块树的解析（`module.rs:176`）；哈希基于
> **已解析**而非已检查的 AST，未解析的可达调用目标使宏不可缓存；实现哈希按模块
> 计算一次、按 world 快照合并；实现哈希碰撞的“无声错误复用”写进风险；身份型结果
> 动态标记不可缓存；用 `ExpansionContext` 收拢参数。

> **前置结论**：`spec/builtins/cache.md` 明确“编译器 MAY 禁用缓存而不改变语言”。
> 当前仓库没有任何缓存实现，因此现状是合规的；本提案是一个**可选优化**，不是
> 语义缺口。评审时应先确认收益是否值得复杂度。

---

## 1. 现状

- 每次宏调用都由 `invoke_macro`（`macro_system.rs:1175`）在解释器里重新执行：
  没有缓存、没有键、没有失效逻辑。
- 入口是 `expand_program`（`macro_system.rs:532`）与
  `expand_program_with_imports`（`:559`）；`xulo-compiler` 在装载每个模块时调用。
- 上下文查询（`ast::lookup_type`/`lookup_function`/`lookup_variable`/`fields_of`、
  `ast::current_span`/`span_of`）在 `MacroCtxView`（`:2330`）里实现，查询是只读的。
- `MacroDef`（`:52`）有 `exec_base: Option<Rc<Program>>`，**只指向定义模块**；
  跨 module 的 helper 程序目前拿不到——这是本提案要补的前置能力。
- `QuotaState`（`:465`）记录 step/memory/depth 用量；`compile_date()` 在
  `macro_cache.rs`。
- **装载顺序**：`load_with_capabilities` 先 `walk` 完整个模块树（`module.rs:127-164`），
  再调用 `expand_macros`（`module.rs:176`）。因此展开开始时 `ExpansionWorld` 可以
  包含**全部**模块；此时模块是**已解析、未做类型检查**的 AST（检查在 `analyze` 里，
  晚于展开）。
- **快照一致性**：执行与哈希都必须取**展开前**快照。`expand_with_registry` 在模块
  展开前用 `prepare_exec_program(program)` 克隆（`macro_system.rs:706`）；导入宏的
  `exec_base` 来自 `module.rs:459` 的 `raw` 快照。实现时**只保留这一份快照**：
  `ExpansionWorld` 直接复用这些 `Rc<Program>`，`exec_base` 也指向它，不再另克隆。
- 规范要求缓存对语言透明；一个包树的一次编译内可以复用，跨编译不要求持久化。

## 2. 目标与非目标

**目标**

- 同一个宏、相同结构化输入、相同上下文回答、相同实现/编译器版本/编译日期时，
  复用一次成功的展开结果；命中与未命中的 AST、span、诊断完全一致。
- 不改变任何语言语义；可随时禁用。
- 先做**进程内、单次包树编译**的缓存；不做磁盘持久化。

**非目标**

- 跨进程/跨构建的磁盘缓存（相位 C）。
- 缓存失败的展开（规范明确不缓存）。
- 缓存内建 `Debug`/`Display`/`ToString` 派生（它们由编译器直接生成，不经宏执行器）。
- 改变宏沙箱、quota 或诊断归属。

---

## 3. 规范的硬要求（摘要）

键是六元组：`(qualified macro name, structured input hash, context observation hash,
macro implementation hash, compiler version, compile date)`。

- **结构化输入**：节点种类、名字、书面类型、字段/变体顺序、属性及参数、泛型参数、
  记录中的每个 span 与字符串（含 `ast::ExpressionInfo.text`）；不整体哈希源码/注释。
- **上下文观察**：查询序列及每次的结果；经 `ast::call_*` 到达的宏所做的查询也算。
- **实现哈希**：宏的已检查定义，加上它**传递可达**的所有函数体（**任意 module**）与
  可达宏定义；可达关系是已检查实现的静态调用图；过近似只导致更早失效。
- **实现变化**还包括定义属性名（`#[macro]`/`#[macro_attr]`/`#[macro_derive]`）、
  宏名（函数标识符或 derive 的 `Target`）与 quota 键。
- **可缓存性**：可达代码中的每个 `ast::call_*` 目标都必须是字符串字面量；计算出的
  名字合法，但放弃复用。
- **quota**：条目记录创建时的 step/memory/depth 用量；当前预算更低且任一维度会被
  超出时不得命中。
- **失效**：任一键分量变化、可达 module 变化、定义属性/参数变化、上下文回答变化、
  编译器版本变化、编译日期变化都失效。缓存作用域是一次包树编译。

---

## 4. 设计

### 4.1 缓存位置、作用域与 API

`xulo-compiler` 在一次包树装载时创建：

```rust
pub struct ModuleProgram {
    pub path: String,              // 限定 module 路径
    pub program: Rc<Program>,      // 展开前的解析程序快照
}

pub struct ExpansionWorld {
    pub modules: Vec<ModuleProgram>, // 本次编译装载的全部模块
}

pub struct MacroCache {
    entries: HashMap<Key, Entry>,
    // 统计：hits/misses/uncacheable/bytes
}
```

新入口收拢参数，避免 8 个位置参数：

```rust
pub struct ExpansionContext<'a> {
    pub imports: &'a [(String, MacroDef)],
    pub qualified: &'a [(String, MacroDef)],
    pub private_qualified: &'a HashSet<String>,
    pub world: &'a ExpansionWorld,
    pub cache: &'a Rc<RefCell<MacroCache>>,
}

pub fn expand_program_in(
    program: &mut Program,
    source: &str,
    file: &str,
    ctx: &ExpansionContext<'_>,
) -> Result<(), XuloError>;
```

`expand_program`/`expand_program_with_imports` 保留原签名：

- `expand_program`：单文件入口，构造 `ExpansionWorld { modules: vec![本模块] }` 和一次性
  `MacroCache`（不共享，等价于“不缓存”）；
- `expand_program_with_imports`：构造单模块 world + **禁用缓存**的一次性实例，内部调用
  `expand_program_in`（它看不到导入模块的完整 world），行为与现状一致。

`ExpansionWorld` 由 `xulo-compiler::module::expand_macros` 创建一次，并且**复用**
现有 `ModuleMacros.raw`（`module.rs:428` 的类型、`:459` 的 `module.program.clone()`）：
全系统只有**一份**展开前快照，`raw` 改为指向 `ExpansionWorld` 中同一个
`Rc<Program>`（不再另克隆）。内容与边界：

- **类型改动清单**：`ModuleMacros.raw: Program` → `Rc<Program>`（`module.rs:428`）；
  构造点 `:459` 只做一次 `Rc::new(module.program.clone())` 并由 `ExpansionWorld`
  复用；三处 `exec_base`（`:528`、`:551`、`:597`）从 `Rc::new(raw.clone())` 改为
  `Rc::clone(&raw)`；`push_qualified`（`:594`）的参数改为 `&Rc<Program>`。
- **包含依赖包**：`load` 先 `walk` 声明依赖的根模块（`module.rs:127-155`），再装载
  入口（`:158-164`）；它们都在 `loader.modules` 里，宏可导入依赖包的宏/helper。
- **不含 std**：依据 `docs/stdlib-layering.md` §5.4，`std` 是 Rust 实现
  （`crates/xulo-std`），`stdlib/` 只是尚未接入编译器的 Xulo 源码占位；`std` 不在
  `loader.modules` 里。它的实现随编译器发布，因此由键里的**编译器版本**覆盖。
- **只有外部 face 的依赖**（无源码）没有 AST、也没有宏，不参与哈希。
- **与 `ModuleWorld` 的关系**：`ModuleWorld` 由 `build_world(&loader)` 在
  `module.rs:175` **展开前**构建（preliminary faces），并在 `expand_macros` 里用于
  解析宏 `use`（`:497`）；`ExpansionWorld` 是同一时刻的程序快照。两者都在展开前
  存在、用途不同（faces vs programs），保持分离；若未来要合并必须显式做，不能隐式
  替换。

`MacroDef` 增加 `module: String`（定义 module 的限定路径），限定宏名由
`module + "::" + name` 组成。所有 `exec_base`（同 module 与导入宏）都指向
`ExpansionWorld` 中对应模块的快照，保证“执行的就是哈希的那份 AST”。

### 4.2 键的计算

`Key` 由以下组成：

1. **限定宏名**：`MacroDef.module + "::" + MacroDef.name`。
2. **结构化输入**：规范化编码（标签/长度/顺序/字段名/span/字符串），
   **保存完整字节**并计算 128 位稳定哈希。命中时先比哈希，再**逐字节比较**规范
   编码，消除输入碰撞。
3. **上下文观察**：miss 时记录 `(查询标签, 参数, 结果)` 序列；命中候选必须**重放**
   该序列并逐个比较。这是规范约束下的**可行方案**（不是唯一方案）：观察结果只有
   执行后才知道，所以只能“候选 + 重放”。
   - **比较规则**：结果按 `ast::Value` 的**结构相等**比较（节点 kind/字段/span、
     列表/映射/集合按内容），不使用 `Rc::ptr_eq`；若某个结果含无法结构比较的
     身份型值（函数、宿主句柄、`Ptr`），该宏标记为不可缓存。
4. **实现哈希**：对**定义模块**与**导入（当前）模块**的解析程序各算一次指纹，再合并
   成实现哈希。原因是宏执行只会注册 `exec_base`（定义模块的快照），而 `ast::lookup_*`
   只查询 `ctx.base`（当前模块的快照）；这两份程序就是展开结果能到达的全部代码。
   其他模块的改动不再使条目失效。
   - **完整性前提**：`load` 在展开前已 `walk` 完整个模块树（`module.rs:127-164`），
     随后在 `:176` 调用展开；模块此时是**已解析** AST（类型检查在展开之后）。
     world 含依赖包、**不含 std**（std 是 Rust 实现，见 §4.1）；std 的实现随编译器
     发布，由键里的编译器版本覆盖。实现哈希基于语法树而不是 checked body：规范说的
     “checked definition” 在此架构下用解析 AST 近似——任何改变函数体的编辑都会改变
     解析 AST（只改空白/注释才可能共享，与规范的输入规则一致）。
   - **可达性依据**：当前宏执行器不解析 `use`（运行时是 no-op），跨 module helper 不
     参与执行；`exec_base` 只注册定义模块，查询只看当前模块。因此“定义 + 当前”是
     精确可达集合。若将来支持跨 module helper，需要把那些模块也加入实现哈希（或记录
     实际执行的模块）。
   - **保守回退**：若定义模块不在 world 中（例如旧 API 或测试构造的 `MacroDef`），
     使用整个 world 指纹，宁可更早失效。
   - **不可解析的可达目标**：只要展开实际执行了 `ast::call_*`，该次父展开就不可缓存
     （见 §4.4）；子宏按自己的定义/当前模块独立计价。
   - **成本**：`ExpansionWorld::new` 对每个模块的 `Debug` AST 计算一次模块指纹并保存；
     `invoke_macro` 只做一次合并哈希，不重新编码模块。后续可把 `Debug` 换成与输入
     共享的结构化编码。
   - 编码内容：模块的声明与函数体（含 span 与字符串）；宏定义属性名、宏名/
     `Target`、quota 键（`max_steps`/`max_memory`/`max_depth`）；字面量
     `ast::call_*` 目标（已在函数体中，重复包含无害）。
5. **编译器版本**：`env!("CARGO_PKG_VERSION")`。
6. **编译日期**：`compile_date()` 的字符串（UTC 日期）。

实现哈希使用**自实现的稳定 128 位哈希**（相位 A 起就用，见 §4.8），不使用
`std::collections::hash_map::DefaultHasher`。实现哈希的 128 位碰撞风险记录在案
（~2^-128）；输入另有逐字节比较，不依赖哈希无碰撞。

### 4.3 条目

```text
Entry {
  key: Vec<u8>,                // 完整键材料（用于消除摘要碰撞）
  input_bytes: Vec<u8>,        // 规范编码，命中时逐字节比较
  output: Value,               // invoke_macro 的成功返回
  observations: Vec<(Query, arg, Value)>, // 执行期的上下文回答，按顺序重放
  step_used: u64,              // 本次调用自身的增量（嵌套时为 delta）
  memory_used: u64,
  depth_used: usize,
  bytes: usize,                // 近似占用，用于容量上限
}
```

命中时克隆 `output`（AST 节点按值返回；span 原样保留，无需重锚定）。失败（`Err`）
不写入。同一键/输入下若观察序列不同，保留多个候选，重放时选择匹配的那个。

### 4.4 可缓存性检查

相位 B 在执行期记录并重放上下文观察：

- 顶层或嵌套展开期间调用 `ast::lookup_type/lookup_function/lookup_variable/
  fields_of` → 记录 `(查询种类, 参数, 结果)`；查询本身不再阻止缓存；
- 命中候选必须按顺序**重放**这些查询，并用**结构相等**（不是 `Rc::ptr_eq`）比较
  结果；任一不相等则换下一个候选或 miss；
- 调用了 `ast::call_*` 的宏**父级**不缓存（其结果依赖子宏输出）；被调用的子宏按
  自己的键独立缓存，配额按增量计入；
- 输入、输出或观察结果含无法结构比较的身份型值（函数、宿主句柄、`Ptr` 等）→ 不写
  缓存；
- 计算名仍合法（`ast::call_function(computed, ...)`），父级照常不可缓存。

### 4.5 Quota

条目记录 step/memory/depth 三个维度的**本次调用增量**。命中前用**剩余预算**逐项
比较：

- 任一维度 `recorded > limit - used` → **miss**，重新执行（条目不删除）；
- 限制为 `None` 视为无限；
- 三个维度都允许才命中。命中后把条目的 step/memory 计入当前预算。

相位 B 的 `depth_used` 仍是宏调用链深度（顶层为 1）；解释器峰值调用深度未保留，
因此它只是保守下界。顶层展开的预算来自同一 `MacroDef`，正常命中不会被这一项误拒。

### 4.6 透明性与诊断

- 命中不产生新诊断；失败不缓存，下一次仍复现同样的 `E1001`（quota）/`E1005`
  （找不到宏）/`E1007`（沙箱）/`E1008`（作者失败）等。
- 输出 AST 与 miss 完全一致（同一 `Value` 克隆）；span 不重写。
- 缓存只影响性能，不影响诊断归属。

### 4.7 禁用、容量与度量

- 环境变量 `XULO_MACRO_CACHE=0`（或 `false`）关闭；默认开启；
- 默认上限 4096 条目 / 64 MiB（按近似字节）；超出时按插入顺序 FIFO 淘汰；
- 统计 `hits`/`misses`/`uncacheable`/`evictions` 与宏展开墙钟时间，通过
  `LoadedModules.macro_cache`（`MacroCacheReport`）提供给调用方与测试；不进入语言
  输出。跨构建累计/报告留给相位 C。

### 4.8 稳定哈希

在 `xulo-runtime` 内实现一个无依赖的 128 位哈希（FNV-1a 128 或等价），提供
`MacroHasher { write(bytes), finish128() }`。相位 A 与相位 C 共用，避免
`DefaultHasher` 的跨 Rust 版本不稳定问题。

---

## 5. 备选方案

| 方案 | 结论 |
|---|---|
| 不做缓存（现状） | 合规、零风险；若测量显示宏展开不是瓶颈，应保留 |
| 只缓存 derive | 覆盖面窄，仍要同样的键/失效机制，收益不成比例 |
| 只哈希定义 module（v1） | **不正确**：跨 module helper 改动不会失效，已放弃 |
| 磁盘内容寻址缓存 | 需要稳定哈希、强构建标识、清理策略；列为相位 C |
| 通用解释器 memoization | 会把上下文查询与宏语义混在一起，难以保证透明性 |

---

## 6. 分阶段

**相位 A：键 + 进程内缓存（已实现）**

- `ExpansionWorld`、`MacroDef.module`、`MacroCache`、`ExpansionContext`、稳定 128 位
  哈希；
- world 指纹在 `expand_macros` 开始时合并一次，所有模块共享同一份展开前快照；
- 输入规范编码 + 逐字节比较；
- 实现哈希（相位 A 取“全部已装载模块”的超集；v9 收紧为定义模块 + 导入/当前模块）；
- 可缓存性与 quota（三维）；相位 A 只缓存不查询上下文、也不经 `ast::call_*` 的顶层
  展开；其余成功展开标记为不可缓存，仍然执行且结果正确；
- 旧 API 包装保持行为（`expand_program` 单模块 world；带 imports 的兼容入口禁用缓存，
  因为它看不到导入模块的完整 world）；
- 默认**开启**（`XULO_MACRO_CACHE=0` 关闭）。

**相位 B：观察重放、嵌套缓存与容量（已实现）**

- 上下文观察记录/重放/结构比较，查询过上下文的宏可以命中；
- 嵌套 `ast::call_*` 的子宏独立缓存（父宏依赖调用结果，仍不可缓存）；
- 缓存条目 4096 / 64 MiB 上限与 FIFO 淘汰；
- 统计 `hits`/`misses`/`uncacheable`/`evictions` 与展开耗时，并经
  `LoadedModules.macro_cache` 暴露。

**后续（可选）：跨构建度量与磁盘缓存**

- 多次编译/磁盘缓存的累计命中率与耗时；
- **相位 C：磁盘缓存（已终止）**：设计见 `docs/macro-cache-phase-c.md`；C0 命中面
  spike 在现有语料上只有 37 次成功展开，语料不足，按终止线放弃磁盘层；spec 提案
  归档为 rejected。进程内缓存保持。

---

## 7. 测试计划

放在 `crates/xulo-runtime/tests/`（宏语料）与 `crates/xulo-compiler/tests/`（包树）：

1. **命中等价**：同一宏同一输入调用两次；第二次命中，展开后的 AST/debug 表示与
   第一次逐字节一致；诊断集合一致。
2. **输入变化**：字段改名/改顺序/改 span/改字符串 → miss；规范字节不同。
3. **实现变化**：
   - 改宏体 → miss；
   - 改**定义 module** 的 helper → miss；
   - 改**导入 module**（`ctx.base`）→ miss；
   - 改**无关 module** → 仍命中（证明实现哈希只覆盖可达的定义/导入模块）；
   - 改 `ast::call_*` 字面量目标 → miss；
   - 改 `#[macro]`/`#[macro_attr]`/`#[macro_derive]` 属性名、宏名/`Target`、
     quota 键 → miss。
4. **上下文变化**：改被查询的类型/函数/变量/字段集合 → 重放的观察结果不同 → miss；
   相同上下文则命中。
5. **计算名**：`ast::call_function(computed, ...)` → 父宏不缓存、不命中，结果仍正确；
   被调用的子宏仍可独立命中。
6. **quota**：第一次（低预算）执行并写入；第二次用**更高**预算 → 命中；再用**更低**
   预算且记录用量超出（任一维度）→ miss 并按低预算执行（可能 `E1001`）。
7. **日期**：注入不同 `compile_date`（测试用可替换的日期钩子）→ 不同键。
8. **失败不缓存**：第一次 `E1008`，第二次仍执行并复现。
9. **禁用**：`XULO_MACRO_CACHE=0` 时行为与命中/未命中无关。
10. **结构比较**：观察结果相同的不同 `Rc` 实例视为相等；含函数/句柄的结果使宏
    不可缓存。
11. **展开顺序与快照**：模块 B 先于 A 展开（B 的宏生成一个声明）；A 的宏调用
    B 中**生成的**名字时，必须按展开前快照解析——即得到确定的“找不到/未定义”
    结果（与现状一致），而不是因为在 B 展开后执行才发现。缓存开/关结果相同；
    若实现误用展开后的程序，这个测试会失败。A 的宏在**定义模块**内调用 helper 时，
    结果正常，且 helper 改动仍使 A 的条目失效（与测试 3 联动）。
12. **观察重放**：缓存候选的观察序列与当前上下文不一致时不得命中；相同结果的
    不同 `Rc` 实例视为一致。
13. **嵌套缓存**：父宏调用 `ast::call_*` 时父宏不可缓存，子宏第二次命中，AST 不变。
14. **容量**：上限为 1 时写入两条，最旧条目被淘汰，另一条仍命中；`evictions` 递增。
15. **度量**：`LoadedModules.macro_cache` 报告 `enabled`、hits/misses/uncacheable/
    evictions 与展开耗时；禁用时计数为零。

---

## 8. 风险与度量

- **正确性**：键漏项会导致错误复用；实现哈希取“定义模块 + 当前模块”，依据是执行器
  只注册 `exec_base`、查询只读 `ctx.base`（`use` 运行时不解析）。若将来支持跨 module
  helper，必须同步扩大哈希范围。观察结果必须重放并结构比较。评审时应逐项对照
  `cache.md` §Key/§Invalidation。
- **实现哈希碰撞**：128 位碰撞会产生**无声的错误复用**（不是像输入那样退化成
  miss）。接受该残余风险（~2^-128）；若相位 B/C 需要更强保证，可保存实现编码的
  完整字节做命中比较，或升到 256 位。
- **性能**：每个模块只哈希一次；`invoke_macro` 只合并两个 u128（定义模块 + 当前
  模块），不重新编码模块。命中率/耗时数据用于评估后续是否进入磁盘缓存。
- **内存**：条目保存 AST、输入字节与观察结果；已有 4096 条目 / 64 MiB 上限与 FIFO
  淘汰。
- **并发**：`Rc<RefCell<MacroCache>>` 只适用于单线程解释器；若将来并行编译，
  需改成 `Arc` + 锁或线程本地缓存。

---

## 9. 已决定与开放问题

**已决定**

1. **哈希算法**：自实现稳定 128 位（FNV-1a 128 或等价），相位 A/C 共用；不用
   `DefaultHasher`。
2. **跨 module 程序来源**：`ExpansionWorld` 由编译器在包树装载时提供；`MacroDef` 增加
   `module` 字段。`exec_base` 只能覆盖定义模块，不足以解决跨 module 可达。
3. **完整性**：`load` 在 `expand_macros` 之前已解析整棵模块树；宏执行只注册定义
   模块的 `exec_base`，上下文查询只看当前模块的 `ctx.base`（`use` 在运行时是 no-op），
   所以实现哈希取“定义模块 + 当前模块”即可，无关模块变化不失效。定义模块缺失时回退
   到整个 world 指纹。执行了 `ast::call_*` 的父宏不缓存；子宏按自己的定义/当前模块
   独立计价。
4. **碰撞**：输入保存完整规范字节并逐字节比较；实现哈希接受 128 位残余风险
   （会表现为无声的错误复用，见 §8）。
5. **参数收拢**：`ExpansionContext` 持有 imports/qualified/private/world/cache；旧
   `expand_program` 保留为“单模块 world + 一次性 cache”的包装；带 imports 的兼容入口
   用禁用缓存的一次性实例（它看不到导入模块的完整 world）。
6. **观察重放与嵌套缓存**：执行期按顺序记录上下文回答；命中候选必须重放并结构
   比较。调用 `ast::call_*` 的父宏因依赖子宏输出而不缓存，子宏按自己的键独立缓存。
   输入/输出/观察含身份型值时整条不缓存。
7. **容量**：默认 4096 条目 / 64 MiB 近似字节，FIFO 淘汰；命中/未命中/不可缓存/
   淘汰计数可通过 `MacroCache::stats()` 读取。
8. **快照一致性**：哈希与执行都用 `ExpansionWorld` 的展开前快照；导入宏的
   `exec_base` 也指向该快照，不使用展开后的 `loader.modules[idx].program`。全系统
   只有**一份**快照：`ModuleMacros.raw` 从 `Program` 改为 `Rc<Program>`
   （`module.rs:428`、构造 `:459`），三处 `exec_base`（`:528`、`:551`、`:597`）与
   `push_qualified`（`:594`）改成 `Rc::clone`。
9. **world 边界**：含依赖包（`walk` 先装载），不含 std（依据 ADR §5.4：std 是 Rust
   实现、`stdlib/` 未接入；std 由编译器版本键覆盖）。
   `ModuleWorld`（`:175` 构建的 preliminary faces，`:497` 用于解析宏 `use`）与
   `ExpansionWorld`（程序快照）都在展开前存在、用途不同，保持分离，不隐式替换。

**开放问题**

1. **内置 derive**：`Debug`/`Display`/`ToString` 目前由编译器直接生成，是否纳入
   同一缓存（需要不同的键路径）？
2. **默认开关**：相位 A 起默认开启（`XULO_MACRO_CACHE=0` 关闭）；后续用命中率数据
   决定是否调整。
3. **包树作用域**：`xulo-compiler::module::load` 在单包/workspace 下各创建一个
   `MacroCache`，还是 workspace 全局共享？（规范只要求“一次编译”，两者都可）
4. **容量策略**：当前是条目数 + 近似字节的 FIFO；是否需要 LRU 或按字节精确计量
   （`Value` 堆占用）。

---

## 10. 验收

- 相位 A/B 与可达实现哈希的测试全绿：改定义模块 → 失效；改无关模块 → 仍命中；
  改导入模块 → 失效；
- 命中与未命中的 AST/诊断一致；输入碰撞不会误命中（逐字节比较）；观察不匹配不会
  误命中（重放 + 结构比较）；
- 嵌套子宏可独立命中，父宏不因缓存改变结果；
- 容量上限生效，淘汰后可继续正确展开；
- 缓存禁用时行为与现状一致；
- `LoadedModules.macro_cache` 提供命中/未命中/不可缓存/淘汰计数与展开耗时；
- 不改变宏沙箱、quota、诊断码或 std 分层；
- 有命中率/淘汰/耗时数据，足以评估后续是否进入磁盘缓存。
