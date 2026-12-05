# 宏展开缓存：实现提案（v2）

**状态**：提案（实现前评审）
**日期**：2026-12-05
**关联**：`spec/builtins/cache.md`（规范已接受）、`spec/builtins/execution.md`、
`docs/stdlib-layering.md` §7.2
**范围**：`xulo-runtime` 的宏展开器（`crates/xulo-runtime/src/macro_system.rs`）及其
在 `xulo-compiler` 的调用方

> **v2 修订**：实现哈希改为覆盖**整个已装载包树**（跨 module 的超集），并新增
> `MacroWorld` 提供跨 module 程序；实现键加入定义属性/宏名/quota 键；输入改为
> “128 位哈希 + 完整规范字节比较”；统一使用自实现的稳定 128 位哈希；quota 比较
> 覆盖 step/memory/depth；观察比较定义为结构相等；补充 API 签名、相位 C 的构建标识
> 与跨 module 测试。

> **前置结论**：`spec/builtins/cache.md` 明确“编译器 MAY 禁用缓存而不改变语言”。
> 当前仓库没有任何缓存实现，因此现状是合规的；本提案是一个**可选优化**，不是
> 语义缺口。评审时应先确认收益是否值得复杂度。

---

## 1. 现状

- 每次宏调用都由 `invoke_macro`（`macro_system.rs:1024`）在解释器里重新执行：
  没有缓存、没有键、没有失效逻辑。
- 入口是 `expand_program`（`macro_system.rs:461`）与
  `expand_program_with_imports`（`:469`）；`xulo-compiler` 在装载每个模块时调用。
- 上下文查询（`ast::lookup_type`/`lookup_function`/`lookup_variable`/`fields_of`、
  `ast::current_span`/`span_of`）在 `MacroCtxView`（`:2103`）里实现，查询是只读的。
- `MacroDef`（`:48`）有 `exec_base: Option<Rc<Program>>`，**只指向定义模块**；
  跨 module 的 helper 程序目前拿不到——这是本提案要补的前置能力。
- `QuotaState`（`:422`）记录 step/memory/depth 用量；`compile_date()` 在 `:2369`。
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
    pub program: Rc<Program>,      // 已检查的模块程序
}

pub struct MacroWorld {
    pub modules: Vec<ModuleProgram>, // 本次编译装载的全部模块
}

pub struct MacroCache {
    entries: HashMap<Key, Entry>,
    // 统计：hits/misses/uncacheable/bytes
}
```

新入口（旧签名保留为“空 world + 一次性 cache”的包装，避免破坏调用方）：

```rust
pub fn expand_program_with_cache(
    program: &mut Program,
    source: &str,
    file: &str,
    world: &MacroWorld,
    cache: &Rc<RefCell<MacroCache>>,
) -> Result<(), XuloError>;

pub fn expand_program_with_imports_and_cache(
    program: &mut Program,
    source: &str,
    file: &str,
    imports: &[(String, MacroDef)],
    qualified: &[(String, MacroDef)],
    private_qualified: &HashSet<String>,
    world: &MacroWorld,
    cache: &Rc<RefCell<MacroCache>>,
) -> Result<(), XuloError>;
```

`expand_program`/`expand_program_with_imports` 保留原签名，内部构造
`MacroWorld { modules: vec![本模块] }` 和一个不共享的 `MacroCache`，因此不改变现有
调用方的行为。

`MacroDef` 增加 `module: String`（定义 module 的限定路径）；限定宏名由
`module + "::" + name` 组成。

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
4. **实现哈希**：相位 A 对 `MacroWorld` 中**全部已装载模块**做规范化编码并哈希——
   这是“传递可达 module”的**超集**，因此跨 module 的 helper 改动一定失效；代价是
   命中率降低，相位 B 再按静态调用图/import 闭包收紧。编码包含：
   - 所有模块的已检查声明与函数体（含 span 与字符串）；
   - 宏定义属性名、宏名/`Target`、`option` 的 quota 键（`max_steps`/`max_memory`/
     `max_depth`）；
   - `ast::call_*` 字面量目标（已在函数体中，重复包含无害）。
5. **编译器版本**：`env!("CARGO_PKG_VERSION")`。
6. **编译日期**：`compile_date()` 的字符串（UTC 日期）。

实现哈希使用**自实现的稳定 128 位哈希**（相位 A 起就用，见 §4.8），不使用
`std::collections::hash_map::DefaultHasher`。实现哈希的 128 位碰撞风险记录在案
（~2^-128）；输入另有逐字节比较，不依赖哈希无碰撞。

### 4.3 条目

```text
Entry {
  key: Key,                    // 各分量哈希 + 限定名
  input_bytes: Vec<u8>,        // 规范编码，命中时逐字节比较
  output: Value,               // invoke_macro 的成功返回
  observations: Vec<(Query, Value)>,
  step_used: u64,
  memory_used: u64,
  depth_used: usize,
}
```

命中时克隆 `output`（AST 节点按值返回；span 原样保留，无需重锚定）。失败（`Err`）
不写入。

### 4.4 可缓存性检查

在执行前扫描宏实现的**可达代码**（相位 A：`MacroWorld` 的全部模块——同样取超集）：

- 每个 `ast::call_function/call_derive/call_attribute` 的第一个实参必须是字符串
  字面量；否则该实现标记为“不可缓存”，既不查缓存也不写缓存。
- 计算名仍合法，只是放弃复用。

### 4.5 Quota

条目记录 step/memory/depth 三个维度的用量。命中前逐项比较当前 `QuotaState` 的限制：

- 任一维度当前限制为 `Some(n)` 且 `recorded > n` → **miss**，重新执行；
- 限制为 `None` 或 `recorded <= n` → 该维度允许命中；
- 三个维度都允许才命中。

### 4.6 透明性与诊断

- 命中不产生新诊断；失败不缓存，下一次仍复现同样的 `E1001`（quota）/`E1005`
  （找不到宏）/`E1007`（沙箱）/`E1008`（作者失败）等。
- 输出 AST 与 miss 完全一致（同一 `Value` 克隆）；span 不重写。
- 缓存只影响性能，不影响诊断归属。

### 4.7 禁用与度量

- 环境变量 `XULO_MACRO_CACHE=0` 关闭（相位 A 默认关，先收集数据；评审可改）；
- 统计 `hits`/`misses`/`uncacheable`/`bytes`，供测试和将来的 `--verbose` 读取；
  不进入语言输出。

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

**相位 A：键 + 观察记录 + 进程内缓存（本次提案的实现范围）**

- `MacroWorld`、`MacroDef.module`、`MacroCache`、稳定 128 位哈希；
- 输入规范编码 + 逐字节比较；
- 实现哈希取“全部已装载模块”的超集；
- 观察记录/重放/结构比较、可缓存性、quota（三维）；
- 旧 API 包装保持行为；
- 默认关闭，收集命中率与耗时。

**相位 B：精确化与度量**

- 按静态调用图/import 闭包收紧实现哈希的 module 集合；
- 跨模块缓存共享的命中率数据；
- 内存上限与淘汰（条目数或字节上限）。

**相位 C（可选）：磁盘缓存**

- 稳定哈希 + 强构建标识（git 提交哈希或构建 ID，**不能只用 crate version**）、
  编译日期、可达 module 哈希；
- 缓存目录、并发写、损坏恢复；
- 单独的提案与安全评审（只复用 AST，不执行缓存内容）。

---

## 7. 测试计划

放在 `crates/xulo-runtime/tests/`（宏语料）与 `crates/xulo-compiler/tests/`（包树）：

1. **命中等价**：同一宏同一输入调用两次；第二次命中，展开后的 AST/debug 表示与
   第一次逐字节一致；诊断集合一致。
2. **输入变化**：字段改名/改顺序/改 span/改字符串 → miss；规范字节不同。
3. **实现变化**：
   - 改宏体 → miss；
   - 改**同一 module** 的 helper → miss；
   - 改**另一个 module** 的 helper → miss（新增用例，验证 `MacroWorld` 覆盖）；
   - 改 `ast::call_*` 字面量目标 → miss；
   - 改 `#[macro]`/`#[macro_attr]`/`#[macro_derive]` 属性名、宏名/`Target`、
     quota 键 → miss。
4. **上下文变化**：改被查询的类型/函数/变量/字段集合 → miss。
5. **计算名**：`ast::call_function(computed, ...)` → 不缓存、不命中，结果仍正确。
6. **quota**：第一次（低预算）执行并写入；第二次用**更高**预算 → 命中；再用**更低**
   预算且记录用量超出（任一维度）→ miss 并按低预算执行（可能 `E1001`）。
7. **日期**：注入不同 `compile_date`（测试用可替换的日期钩子）→ 不同键。
8. **失败不缓存**：第一次 `E1008`，第二次仍执行并复现。
9. **禁用**：`XULO_MACRO_CACHE=0` 时行为与命中/未命中无关。
10. **结构比较**：观察结果相同的不同 `Rc` 实例视为相等；含函数/句柄的结果使宏
    不可缓存。

---

## 8. 风险与度量

- **正确性**：键漏项会导致错误复用；因此相位 A 的实现哈希取“全部模块”的超集，
  观察结果必须重放并结构比较。评审时应逐项对照 `cache.md` §Key/§Invalidation。
- **性能**：哈希整棵包树可能比执行更贵；相位 A 先测量命中率/耗时，再决定默认开关。
- **内存**：条目保存 AST 与输入字节；相位 B 加上限。
- **并发**：`Rc<RefCell<MacroCache>>` 只适用于单线程解释器；若将来并行编译，
  需改成 `Arc` + 锁或线程本地缓存。

---

## 9. 已决定与开放问题

**已决定**

1. **哈希算法**：自实现稳定 128 位（FNV-1a 128 或等价），相位 A/C 共用；不用
   `DefaultHasher`。
2. **跨 module 程序来源**：`MacroWorld` 由编译器在包树装载时提供；`MacroDef` 增加
   `module` 字段。`exec_base` 只能覆盖定义模块，不足以解决跨 module 可达。
3. **碰撞**：输入保存完整规范字节并逐字节比较；实现哈希接受 128 位残余风险。

**开放问题**

1. **内置 derive**：`Debug`/`Display`/`ToString` 目前由编译器直接生成，是否纳入
   同一缓存（需要不同的键路径）？
2. **默认开关**：相位 A 默认关（先观测），是否在相位 B 改为默认开？
3. **包树作用域**：`xulo-compiler::module::load` 在单包/workspace 下各创建一个
   `MacroCache`，还是 workspace 全局共享？（规范只要求“一次编译”，两者都可）
4. **内存上限**：条目数上限还是字节上限；淘汰策略（LRU/直接清空）。

---

## 10. 验收

- 相位 A 的测试全绿，包含**跨 module helper 改动**的失效用例；
- 命中与未命中的 AST/诊断一致；输入碰撞不会误命中（逐字节比较）；
- 缓存禁用时行为与现状一致；
- 不改变宏沙箱、quota、诊断码或 std 分层；
- 有命中率/耗时数据，足以决定是否默认开启。
