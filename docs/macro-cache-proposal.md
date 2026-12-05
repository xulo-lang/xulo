# 宏展开缓存：实现提案

**状态**：提案（实现前评审）
**日期**：2026-12-05
**关联**：`spec/builtins/cache.md`（规范已接受）、`spec/builtins/execution.md`、
`docs/stdlib-layering.md` §7.2
**范围**：`xulo-runtime` 的宏展开器（`crates/xulo-runtime/src/macro_system.rs`）及其
在 `xulo-compiler` 的调用方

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
- `MacroDef`（`:48`）带 `exec_base: Option<Rc<Program>>`（定义模块的程序），
  `QuotaState`（`:422`）记录 step/memory/depth 用量；`compile_date()` 在 `:2369`。
- 规范要求缓存对语言透明；一个包树的一次编译内可以复用，跨编译不要求持久化。

## 2. 目标与非目标

**目标**

- 同一个宏、相同结构化输入、相同上下文回答、相同实现/编译器版本/编译日期时，
  复用一次成功的展开结果；命中与未命中的 AST、span、诊断完全一致。
- 不改变任何语言语义；可随时禁用。
- 先做**进程内、单次编译**的缓存；不做磁盘持久化。

**非目标**

- 跨进程/跨构建的磁盘缓存（后续可选阶段）。
- 缓存失败的展开（规范明确不缓存）。
- 缓存内建 `Debug`/`Display`/`ToString` 派生（它们由编译器直接生成，不经宏执行器），
  除非测量显示值得。
- 改变经验证的宏沙箱、quota 或诊断归属。

---

## 3. 规范的硬要求（摘要）

键是六元组：`(qualified macro name, structured input hash, context observation hash,
macro implementation hash, compiler version, compile date)`。

- **结构化输入**：节点种类、名字、书面类型、字段/变体顺序、属性及参数、泛型参数、
  记录中的每个 span 与字符串（含 `ast::ExpressionInfo.text`）；不整体哈希源码/注释。
- **上下文观察**：查询序列及每次的结果；经 `ast::call_*` 到达的宏所做的查询也算。
- **实现哈希**：宏的已检查定义，加上它**传递可达**的所有函数体（任意 module）与
  可达宏定义；可达关系是已检查实现的静态调用图；过近似只导致更早失效。
- **可缓存性**：可达代码中的每个 `ast::call_*` 目标都必须是字符串字面量；计算出的
  名字合法，但放弃复用。
- **quota**：条目记录创建时的 step/memory 用量；当前预算更低且会被超出时不得命中。
- **失效**：任一键分量变化、可达 module 变化、定义属性/参数变化、上下文回答变化、
  编译器版本变化、编译日期变化都失效。缓存作用域是一次包树编译。

---

## 4. 设计

### 4.1 缓存位置与生命周期

- 新增 `MacroCache`（`HashMap<CacheKey, CacheEntry>`），由**调用方**持有：
  `xulo-compiler` 在装载一个包树时创建一个，传给每个模块的
  `expand_program_with_imports`。这样满足规范“一次包树编译”的作用域。
- `MacroCtx`/`MacroCtxView` 拿到 `Rc<RefCell<MacroCache>>`；`invoke_macro` 在
  执行前后读写它。
- 编译结束即丢弃；不做全局静态，避免跨编译污染。

### 4.2 键的计算

`CacheKey` 由以下组成：

1. **限定宏名**：`module_path + "::" + name`。`MacroDef` 目前只有 `name`，需要
   增加定义 module 的标识（或在注册时把限定名写入 `MacroDef`）。
2. **结构化输入哈希**：对输入值做规范化编码后哈希：
   - 标签 + 字段名/顺序 + 长度 + 值；节点 span 的 `(file, start, end, line, column)`；
   - 字符串按字节；`List`/`Map`/`Set` 保持顺序/键顺序（按规范的“恰好相同值”语义，
     集合可用排序后的编码）；
   - 不使用进程随机化的 `DefaultHasher`（相位 A 可接受，但为将来磁盘缓存预留
     稳定哈希接口）。
3. **上下文观察哈希**：miss 时记录 `(查询标签, 参数, 结果)` 序列；命中候选必须
   **重放**该序列，逐个比较结果。命中判断因此是两步：
   - 按 `(name, input, implementation, version, date)` 找到候选；
   - 重放候选记录的查询序列，全部相等且 quota 允许才命中。
   这是规范“键含观察结果”与“先查后跑”的唯一自洽实现方式。
4. **实现哈希**：相位 A 采用**过近似**——宏体 + 定义 module 的全部函数 +
   `ast::call_*` 字面量目标递归；这会把无关函数也算进去，命中率略低但正确，
   规范允许。相位 B 再做静态调用图精确化。
5. **编译器版本**：`env!("CARGO_PKG_VERSION")`。
6. **编译日期**：`compile_date()` 的字符串（UTC 日期）。

### 4.3 条目

```text
CacheEntry {
  output: Value,          // invoke_macro 的成功返回（AST/records）
  observations: Vec<(Query, Value)>,
  step_used: u64,
  memory_used: u64,
  depth_used: usize,
}
```

命中时克隆 `output`（AST 节点按值返回；span 原样保留，无需重锚定）。
失败（`Err`）不写入。

### 4.4 可缓存性检查

在执行前扫描宏实现的**可达代码**（相位 A：宏体 + 定义 module 的函数体）：

- 每个 `ast::call_function/call_derive/call_attribute` 的第一个实参必须是字符串
  字面量；否则该实现标记为“不可缓存”，既不查缓存也不写缓存。
- 目标名字面量指向的宏也会进入实现哈希与可达集合。

### 4.5 Quota

条目记录创建时的 step/memory 用量。命中前比较当前 `QuotaState` 的限制：

- 当前限制为 `None`（无限）或大于等于记录用量 → 可以命中；
- 当前限制更低且记录用量超出 → 视为 miss，重新执行（然后按当前预算决定成功/失败）。

### 4.6 透明性与诊断

- 命中不产生任何新诊断；失败不缓存，因此下一次仍会复现同样的 `E1005`/`E1007` 等。
- 输出 AST 与 miss 完全一致（同一 `Value` 克隆）；span 不重写。
- 缓存只影响性能，不影响 `E10xx` 的归属。

### 4.7 禁用与度量

- 环境变量 `XULO_MACRO_CACHE=0` 关闭（默认开；评审可决定默认关直到稳定）；
- 统计 `hits`/`misses`/`uncacheable`/`bytes`，由 `xupm` 在 `--verbose`（若将来存在）
  或测试中读取；不进入语言输出。

---

## 5. 备选方案

| 方案 | 结论 |
|---|---|
| 不做缓存（现状） | 合规、零风险；如果测量显示宏展开不是瓶颈，应保留 |
| 只缓存 derive | 覆盖面窄，仍要同样的键/失效机制，收益不成比例 |
| 磁盘内容寻址缓存 | 需要稳定哈希、版本/日期失效、清理策略；列为相位 C |
| 在解释器里做通用 memoization | 会把上下文查询与宏语义混在一起，难以保证透明性 |

---

## 6. 分阶段

**相位 A：键 + 观察记录 + 进程内缓存（本次提案的实现范围）**

- `CacheKey`/`CacheEntry`、稳定编码接口、观察记录与重放；
- 实现哈希用“定义 module 全量”的过近似；
- 可缓存性检查、quota、命中/未命中；
- 测试见 §7。

**相位 B：精确化与度量**

- 静态调用图可达集（只哈希可达函数）；
- 跨模块缓存共享（依赖定义的宏在调用方复用）；
- 内存上限与淘汰（LRU 或条目数上限）。

**相位 C（可选）：磁盘缓存**

- 稳定哈希算法、跨进程失效（编译器版本 + 编译日期 + 可达 module 哈希）；
- 缓存目录、并发写、损坏恢复；
- 规范已允许，但需要单独的提案与安全评审（缓存内容不执行，只复用 AST）。

---

## 7. 测试计划

放在 `crates/xulo-runtime/tests/`（宏语料）与 `crates/xulo-compiler/tests/`（包树）：

1. **命中等价**：同一宏同一输入调用两次；第二次命中，展开后的 AST/debug 表示与
   第一次逐字节一致；诊断集合一致。
2. **输入变化**：字段改名/改顺序/改 span/改字符串 → miss。
3. **实现变化**：改宏体、改它调用的 helper、改 `ast::call_*` 目标 → miss。
4. **上下文变化**：改被查询的类型/函数/变量/字段集合 → miss（构造能触达
   `lookup_*` 的宏）。
5. **计算名**：`ast::call_function(computed, ...)` → 不缓存、不命中，但结果仍正确。
6. **quota**：首次用高预算命中缓存；第二次用更低预算且记录用量超出 → miss 并按
   低预算执行（可能 `E1001`）。
7. **日期**：注入不同 `compile_date`（测试用可替换的时钟/日期钩子）→ 不同键。
8. **失败不缓存**：第一次 `E1008`，第二次仍执行并复现。
9. **禁用**：`XULO_MACRO_CACHE=0` 时行为与命中/未命中无关。

---

## 8. 风险与度量

- **正确性**：键漏项会导致错误复用；因此相位 A 的实现哈希取过近似，观察结果必须
  重放比较。评审时应逐项对照 `cache.md` §Key/§Invalidation。
- **性能**：对小宏，哈希/扫描可能比执行更贵；相位 A 先测量（命中率、耗时），
  再决定默认开关。
- **内存**：条目保存 AST；相位 B 加上限。
- **并发**：当前解释器单线程；缓存放在 `RefCell` 中即可，不引入锁。

---

## 9. 开放问题

1. **稳定哈希算法**：自实现 FNV-1a/xxhash，还是先只用 `std` hasher（相位 A）？
   后者不能跨进程，和相位 C 不兼容。
2. **module 标识**：限定名需要定义 module 的路径；`MacroDef` 增加字段，还是在
   `MacroRegistry` 的键里已有可用的限定名？
3. **内置 derive**：`Debug`/`Display`/`ToString` 目前由编译器直接生成，是否纳入
   同一缓存（需要不同的键路径）。
4. **默认开关**：相位 A 默认开还是默认关（先观测）？
5. **包树作用域**：`xulo-compiler::module::load` 在哪里创建并传递 `MacroCache`
   （单包 vs workspace）？

---

## 10. 验收

- 相位 A 的测试全绿；命中与未命中的 AST/诊断一致；
- 缓存禁用时行为与现状一致；
- 不改变宏沙箱、quota、诊断码或 std 分层；
- 有命中率/耗时数据，足以决定是否默认开启。
