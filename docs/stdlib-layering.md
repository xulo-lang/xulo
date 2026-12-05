# 标准库分层与版本解耦

**状态**：已定稿 v1.0（架构决策记录，非规范）
**日期**：2026-12-04
**目标**：稳定的内核契约 + 独立演进的 std + 可替换的平台端口
**基线**：`spec` 0.2.0、`std-spec` 0.1.0（`std-spec` §2 的兼容表仍列 0.1.x；更新它需要
单独的 `std-spec` 变更，F4 只覆盖 platform profiles）
**影响范围**：语言内核、std、工具链、包管理
**读者**：编译器、运行时、工具链与包管理维护者
**修订**：v1.0（2026-12-04）定稿；v0.2 统一 kernel/std 分层并修正术语；v0.1 为初版

> 本文档是实现仓库的**架构决策记录**，不是语言规范。语言语义以 `spec` 为准，
> std 的成员与签名以 `std-spec` 为准；本文档不承载规范变更，跨仓库提案在各自
> 独立仓库的 `changes/` 下推进。

---

## 0. 决策摘要

1. **保留当前 GC。** 本文档不改变内存模型；分配与回收由内核负责。
2. **词汇类型归内核。** `string`、`List`、`Map`、`Set`、`StringBuilder`、
   `Result`、`Task`、`Error`、`Range`、`Array` 随编译器，不独立版本化。
3. **不设独立的分配层。** 内建集合和字符串是内核类型，不是可独立升级的库。
4. **std 分为纯 std 与宿主 std。** 纯 std 不依赖 OS；宿主 std 通过 kernel 的
   platform port 访问宿主能力。
5. **内核随编译器，std 独立版本。** 二者通过兼容矩阵约束；一个程序只允许
   一个 std 兼容版本。
6. **“无宿主”使用 hostless profile。** 不通过语言层的 `no_std` 开关实现。

> 本节只列核心决策；hostless 的能力裁剪、宏的沙箱约束、诊断归属分别见
> §6、§7、§9。

---

## 1. 动机

“标准库”把三种性质不同的东西混在一起：

- **语言内核**：类型、值表示、GC、内建集合、任务、panic、编译期宏执行；
- **纯库**：不需要操作系统，但属于库而不是语法（`json`、`regex`、`fmt`、
  `path` 等）；
- **宿主集成**：文件、网络、进程、系统时钟。

如果不把这条边界定清：

- 修一个 std 的 bug 可能被迫发新编译器；
- 内核换 GC 算法、调度器或平台时，std 会全部返工；
- 宏的编译期执行会被宿主 std 版本污染；
- 不用宿主能力的程序仍然被迫链接整个运行时。

本文档要建立的是：

> **稳定的内核契约 + 独立演进的 std + 可替换的平台端口。**

---

## 2. 范围

### 2.1 本文档定义

- 内核、纯 std、宿主 std 的职责边界与清单；
- 词汇类型与普通库类型的划分；
- 内核与 std 的版本关系、兼容矩阵、单版本规则；
- std 的 hostless 裁剪规则；
- 宏对内核/std 的依赖约束；
- 全局状态与初始化规则；
- 诊断归属（语言诊断 vs 工具诊断）。

### 2.2 非目标

- 不改变内存模型，不引入所有权/生命周期/析构模型；
- 不引入独立的分配层或智能指针层；
- 不定义裸机/实时目标；bare-metal port 与 hostless 的入口/panic/分配语义
  另行提案。本文档只定义 hostless 的**分层后果**（保留 kernel/纯 std，
  不链接宿主 std）。
- 不定义具体 std API 的函数清单；
- 不实现 `xupm` 的解析器/锁文件，只定义其行为边界；
- 不扩展跨语言 FFI 的词汇类型边界。

---

## 3. 设计目标

1. **内核稳定**：语言语义、词汇类型、GC、任务、宏执行接口不随 std 版本变化。
2. **std 可独立演进**：修 std 的 bug、加成员、发补丁不需要新编译器。
3. **可裁剪**：不用宿主能力的程序不链接宿主 std。
4. **无隐藏依赖**：宏的编译期执行不依赖宿主 std；宏缓存键覆盖实现**可传递
   到达的定义**（含确定性纯 std），不引入 std 专用版本组件，且不被宿主 std
   版本污染。
5. **全局状态显式化**：不引入 `static`，共享可变状态写进绑定与 `lock`。
6. **迁移可控**：先收拢内核，再拆 std；不先冻结 std API 再改内核。

---

## 4. 分层

### 4.1 结构

```
应用 / 第三方包
      │
    std（纯 std + 宿主 std）              —— 独立版本
      │  只依赖 kernel 公共接口
┌───────────────────────────────────┐
│  kernel（语言 + 运行时 + 编译期）    │  —— 随编译器，单一版本
│  - 类型系统 / prelude              │
│  - 值表示 / GC / copy / move        │
│  - 内建集合 / string / Result / Task│
│  - 任务调度 / shared / lock / panic │
│  - AST / 宏 sandbox / 常量求值       │
│  - 平台能力接口（声明）             │
└───────────────────────────────────┘
      │
  platform port（host / 未来 bare-metal；提供能力实现）
```

### 4.2 归属矩阵

| 层 | 版本 | 需要 OS | 需要堆/GC | 可被 `hostless` 裁剪 |
|---|---|---|:---:|:---:|
| `kernel` | 随编译器 | 否 | 是（当前 GC） | 否 |
| `std`（纯） | 独立 | 否 | 是 | 否 |
| `std`（宿主） | 独立 | 是 | 是 | 是 |
| 第三方包 | 独立 | 由包决定 | 由包决定 | 由包决定 |

> 注：当前 `string`/`List`/`Map`/`Set`/`StringBuilder` 都是内核类型，
> 因此“纯 std”仍然可以使用堆和 GC，只是不依赖 OS。
>
> 表里的“需要 OS”指该层的**实现**：内核只声明平台能力接口，实现由
> platform port 提供，因此内核本身不要求 OS。hostless 下内核堆与 GC 仍保留，
> 缺失的只是宿主能力。
>
> “纯 std”也不等于“零能力”：`std::math` 的 `random`/`random_int` 依赖
> `entropy` 能力；该能力缺失时这两个成员不可用，模块的确定性成员仍可用。

### 4.3 内核（kernel）

本文档的 `kernel` 是语言内核、运行时内核与编译期内核的合称；三者随编译器
同一版本，共享同一套公开接口。

内核是**唯一**知道以下事情的层：

- 值的表示、`copy`/`move`、引用语义、GC/内存回收；
- 内建类型与 prelude：`bool`、`string`、`int`、`float`、`number`、定宽数值、
  `unit`、`null`、`unknown`、`List`、`Array`、`Map`、`Set`、`StringBuilder`、
  `Task<T>`、`Range`、`Result`、`Error`、`Format`；
- 内建协议：`Display`、`Debug`、`ToString`（`to_string` 是派生动作）；
- 内建函数/命名空间：`print`、`println`、`str`、`assert`、
  `Task`（命名空间 `all`/`race`/`resolve`/`timeout`；`Task` 既是类型
  `Task<T>` 又是命名空间，见 `spec/builtins/prelude.md`）、`ast`；
  `panic` 是内核的失败构造，不属于 prelude 函数表；
- 并发：`spawn`、`Task`、`shared`、`lock`、任务生命周期；
- 编译期：AST/`ast::`、宏 sandbox、常量求值；
- 平台能力**接口**：原始内存来源、时钟、熵源、文件/IO、网络、进程的最小能力
  声明（实现见 §4.7）；GC 堆管理属于内核，不在此列。

> `Math`/`Time` 按 `std-spec` §1.3 第 1 项正从 prelude 移入 `std`；本文档按
> 移出后的内核清单书写。在语言规范落地前，二者仍是 prelude 命名空间。

内核约束：

1. std 只能依赖内核的**公开接口**，不得直接使用运行时内部表示。
2. 内核不包含 `std::fs`、`std::net` 这类完整 API；它只提供原语。
3. 内核不提供 `static` 声明；全局绑定仍用 `const`/`let` + `shared`/`lock`。
4. 内核实现可以替换（GC 算法、调度器、分配器），但对外语义必须保持。
5. 内核只声明平台能力接口，不包含宿主实现；宿主实现属于 platform port。

### 4.4 纯 std

不依赖操作系统、但仍属于库的模块：

| 模块 | 说明 |
|---|---|
| `std::math` | 数学常量与函数；确定性成员纯，`random`/`random_int` 依赖 `entropy` |
| `std::json` | JSON 解析/序列化 |
| `std::regex` | `RegExp`、匹配、替换、切分 |
| `std::fmt` | 模板格式化、动词、宽度、精度 |
| `std::path` | 可移植路径字符串操作；不读文件系统、不解析/规范化；真实解析/规范化在 `std::fs` |
| `std::hint` | 恒等、分支提示、自旋提示 |

这些模块可以依赖内核的 `List`/`Map`/`string` 等类型，但不能直接调用宿主
文件/网络/进程。`std::math` 的 `random`/`random_int` 在进程启动时通过
`entropy` 能力取种子；`entropy` 缺失时这两个成员不可用，模块的其他成员
不受影响。

### 4.5 宿主 std

需要操作系统或宿主能力的模块：

| 模块 | 说明 |
|---|---|
| `std::time` | 系统时钟、单调时钟、sleep；ISO 解析可纯实现 |
| `std::io` | 进程标准流、flush、终端探测 |
| `std::fs` | 文件读写、时间戳、权限、目录、临时文件 |
| `std::os` | 环境变量、工作目录、宿主目录、进程身份 |
| `std::net` | TCP socket |
| `std::http` | HTTP/1.1 客户端与服务端 |
| `std::process` | 退出码、argv、子进程 |

宿主 std 通过 **platform port**（内核的移植层，见 §4.7）访问宿主能力。
platform port 既不是 std 模块，也不是普通用户包；它由实现注册，用户代码
接触不到。跨语言边界以 `spec/ffi.md` 为准，本文档不扩展它。

### 4.6 词汇类型

以下类型是跨库 API 的词汇类型，必须由内核提供、随编译器单版本：

```
string, List<T>, Array<T, N>, Map<K, V>, Set<T>, StringBuilder,
Result<T, E>, Task<T>, Error, Range<T>, Format
```

规则：

- 不在 std 中定义与内核同名的替代类型；
- 保留 `string`（不可变值）与 `StringBuilder`（可变堆缓冲区）的现有分工；
- `List` 是 Xulo 的词汇类型，不引入其他同义容器作为其替代；
- `HashMap`/`BTreeMap` 等如未来进入 std，属于 `std::collections` 的普通库类型，
  不替代内建 `Map`。

### 4.7 platform port

platform port 是内核的移植层：**能力接口由内核声明，实现由 port 提供**。
它既不是 std 模块，也不是普通用户包。

- **host port**：当前 Windows/Linux/macOS 的宿主实现；
- **bare-metal port**（未来）：无 OS、无宿主 std；纯 std 是否可用取决于
  该端口是否提供必要的能力。

能力清单（初稿；接口在 kernel，实现在 port）：

| 能力 | 提供者 | hostless |
|---|---|---|
| `memory`（原始内存来源） | port | 由 port 定义（arena/链接器段）；内核堆与 GC 仍保留 |
| `clock` | port | 缺失，或由 port 提供单调计数 |
| `entropy`（随机种子） | port | 缺失，或由 port 提供（固定种子/硬件源） |
| `os`（环境、工作目录、身份） | port | 缺失 |
| `fs` | port | 缺失 |
| `io` | port | 可保留标准流的一个子集 |
| `net` | port | 缺失 |
| `process` | port | 缺失 |

std 中依赖某能力的成员在该能力缺失时不可用：宿主 std 模块通常整体不可用，
纯 std 的个别成员（如 `std::math::random`）按能力裁剪。纯 std 的不可用成员由
工具链在构建期报告（见 §9）；这是工具链错误，不占语言诊断码。这些都不通过在
语言里写 `#![no_std]` 分支实现。

---

## 5. 版本策略

### 5.1 版本轴

| 组件 | 版本策略 | 稳定性承诺 |
|---|---|---|
| `kernel` | 随编译器版本 | 语言语义与词汇类型稳定；破坏性变更走大版本 |
| `std` | 独立语义化版本 | 弱于内核；允许更快的成员增补与修复 |
| 第三方包 | 独立版本 | 由作者决定 |

### 5.2 兼容矩阵

```text
compiler / kernel 0.x  ──兼容──  std 0.y
        │                          │
        └──── platform port ───────┘
```

- 每个 `std` 版本声明自己兼容的 `kernel` 范围；
- 每个编译器 release 固定一个默认 `std` 版本；
- 一个程序内只允许一条 `std` 兼容线（如 `0.1.x`），不混合不兼容线；
- 跨不兼容区间时，包管理器报错，而不是静默混合。

### 5.3 单版本规则的精确含义

- **词汇类型**来自内核，天然单版本；
- **std** 允许在兼容区间内取最高补丁版本；
- **不允许多个不兼容 std 版本**同时链接；
- “单一版本”是对**程序**的保证，“取最高补丁”是**解析器**的行为，二者不矛盾；
- 由于没有独立的分配层，“分配类型单版本”不适用。

### 5.4 std 的定位

- **今天**：`std` 是编译器内置命名空间，没有 Xulo 源文件、manifest 或包初始化；
  checker 以合成模块 id 解析它。
- **解析来源**：`std` 的命名空间与成员解析由 `std-spec/modules/README.md`
  定义；语言规范的 `spec/modules/import-export.md` 只定义普通包/模块路径，
  不定义 `std`。
- **实现现状**：语言层没有 Xulo 源文件；当前实现是 `crates/xulo-std`（Rust
  原生实现，拥有 `Math`/`Time`/`Fs` 等命名空间的运行时语义）；`stdlib/` 是
  未来 Xulo 源码的占位，尚未接入编译器。
- **目标**：`std` 成为真正的 Xulo 包（纯 std 用 Xulo 写，宿主 std 用 Xulo +
  platform port），由包管理器解析和版本化。
- **前提**：checker 不再硬编码 std 面，而是从 `std-spec/signature-index.md`
  或机器可读签名清单读取。
- **保留根名**：`std` 是保留的包根名。manifest 的依赖 path name、root module
  名称、以及 `use … as std` 别名都不得使用 `std`；工具链在解析/构建期报错。
  `std` 始终解析到标准库包，用户包不得遮蔽。该规则先由 `xupm` 作为
  manifest/解析错误实现；若语言规范需要承载保留包名，再在 `xulo-lang/spec`
  提案（归 `E0104` 名称冲突或专用 manifest 错误）。

### 5.5 当前阶段的落地方式

在 `xupm` 具备真正的依赖解析/锁文件之前：

- 版本解耦只做到**兼容矩阵 + release 固定**；
- 不承诺多 std 版本共存；
- 没有 lockfile 时，“取最高补丁”由编译器 release 固定，不动态解析；
  “单一兼容线”此时是文档约定而非强制；
- 不把版本冲突塞进语言诊断码；版本错误归 `xupm`。

---

## 6. 裁剪与 hostless

### 6.1 默认裁剪

- 静态库 + 从 `main` 出发的可达性分析；不新增语言级“按需链接”机制。
- 体积走编译选项，不走进语言语法。

### 6.2 hostless profile

当目标不需要宿主能力时，使用内核的 **hostless profile**：

- 保留内核、prelude、纯 std；
- 不链接宿主 std；
- 不提供宿主能力；具体可用能力以 §4.7 的能力表为准
  （例如 `clock` 可能保留单调计数、`entropy` 可能缺失或由 port 提供、
  `io` 可能保留标准流子集）；
- 入口与 panic 行为的具体语义由该 port 的 RFC 定义；分配/回收策略仍属内核，
  port 只提供原始内存来源（§4.7 的 `memory` 能力）。

hostless 不是“去掉堆/GC”：prelude、`List`/`Map`/`string` 仍然存在，
只是没有完整的宿主能力。

### 6.3 初始化

- 初始化顺序与全局状态规则以 §8.2 为唯一权威描述；
- 不新增 `init()`、空白导入或包级自动注册；
- hostless 同样不引入 `static` 或隐藏全局可变别名。

> 若未来要禁止模块级初始化，属于单独的语言变更，不在本文档内。

---

## 7. 宏的依赖约束

### 7.1 基本规则

- 宏是普通 Xulo 函数，编译期执行；值模型是 `ast::Value`（包含
  `List`/`Map`/`string`）。
- sandbox 是**资源边界，不是模块白名单**：宏可以调用任何函数，只要该调用的
  **传递效果**不触达禁止资源。确定性纯 std 因此可用；宿主 std 不可用。
- 允许：
  - 内核类型与 prelude 中不触达禁止资源的部分（`str`、`assert`；不含
    `print`/`println`、`Time`、`Task`）；
  - `ast::` 命名空间；
  - **确定性纯 std**：`std::json`、`std::regex`、`std::fmt`、`std::path`、
    `std::hint`，以及 `std::math` 的确定性函数（不含 `random`/`random_int`）；
  - 纯计算、普通函数、闭包、结构体/枚举。
- 宏不可以访问：
  - 输出（`print`/`println`）、文件、网络、环境、进程、并发、系统时钟、
    随机数（现行 sandbox）；
  - 宿主 std 模块；
  - 平台 port 的私有能力。
- 禁止资源的判定是**传递的**：宏调用的普通函数（无论在本 module 还是其他
  module）最终触达禁止资源，该次展开仍是 `E1007`。

### 7.2 与 std 的关系

- 宏**不依赖宿主 std**（sandbox 禁止）；因此缓存键不包含宿主 std 版本组件。
  若将来可达，通用可达哈希也会覆盖其定义。
- 宏可以使用内核的 `List`/`Map`/`string`，不因它们在堆上而禁止。
- 若宏调用确定性纯 std，其**可达定义**已由宏缓存键的 “macro implementation”
  组件覆盖：`spec/builtins/cache.md` 的 `change-macro-cache-key` 已接受并合并
  （归档见 §13 的 F1），key 哈希实现**可传递到达**的函数体（在任意 module，
  含纯 std），Invalidation 也改为“任何可达 module 变化都失效”。规范层
  **不引入 std 专用的版本/实现组件**；若将来 std 版本化进入规范，由可达
  定义哈希覆盖。见 §13 的 F1。
- 若需要更严格的静态检查，检查“宏调用图不可达宿主 std 模块与平台 port”，
  而不是“只允许语言内建项”。

### 7.3 诊断

- 宏相关错误继续使用现有宏诊断段；
- 宿主模块可达性若新增诊断，使用空闲诊断段。

---

## 8. 全局状态

### 8.1 不引入 `static`

- 不可变全局：模块级 `const` 或 `let`；
- 可变共享全局：`shared` 绑定 + `lock`；
- 禁止“全局可变别名”语义；
- 本文档不引入延迟初始化类型。

> `std` 的内部实现可以持有不暴露的可变状态（如 `std::math` 的随机流）；
> 它不构成语言级全局，也不违反本节规则。其线程与生命周期语义由
> `std-spec` 定义。

### 8.2 初始化顺序

（本节为初始化顺序与全局状态的唯一权威描述；§6.3 引用本节。）

- 模块级 `let`/`const` 按声明顺序初始化；
- 依赖包先于本包初始化；
- 不新增 `init()` 或空白导入副作用。

> 如果未来要引入延迟初始化，应作为内核/prelude 类型 + 运行时支持来提案。

---

## 9. 诊断归属

| 失败 | 归属 | 处理 |
|---|---|---|
| hostless profile 下使用宿主 std | 工具/构建 | 优先由 `xupm`/构建报错；若进入语言，使用新段 `E11xx`（`E0701`–`E0799` 已退役保留） |
| 纯 std 成员依赖的能力缺失（如 `std::math::random`） | 工具/构建 | 由 `xupm`/构建报错；不占语言诊断码（见 F8） |
| 宏可达宿主 std | 宏诊断 | `E1007`（sandbox）；不新增段 |
| std 版本跨不兼容区间 | 包管理器 | `xupm` 错误，不占语言诊断码 |
| std 包名遮蔽/保留根冲突 | 包管理器/语言 | `xupm` 报错；若进入语言，归 `E01xx` 名称段（见 F7） |
| 词汇类型跨版本不匹配 | 不应发生 | 词汇类型随内核单版本 |

诊断码是稳定标识。已分配段：`E0701`–`E0799` 已退役保留、不可复用；
`E0901`–`E0999` 是 FFI 段；`E1001`–`E1099` 是宏段。新段建议从 `E11xx`
开始。

> **能力缺失的工具链错误（F8）**：能力缺失的 std 成员由工具链以稳定名称
> `capability-unavailable` 报告，消息形如
> `error: capability-unavailable: std::math::random requires the entropy capability`，
> 并附 `= note: this target does not provide the entropy capability`。
> 它不占语言诊断码；数字代码由 `xupm`/编译器的错误目录另行分配。

---

## 10. 迁移路线

### Phase 0：内核边界 RFC

- 列出 kernel 公开接口、std 可依赖面、platform 能力；
- 明确“std 不直接依赖 runtime 内部”的规则；
- 产出配套文档。

**验收**：边界清单评审通过；无代码改动。

### Phase 1：收拢内核

- 把 `xulo-runtime`、`xulo-std`、`xulo-compiler` 的 IR/AOT、`xuloc/runtime`
  中事实上的内核集中到一套接口后面；
- std 不再直接调用运行时内部；
- 先解决 stage0/stage1 两套运行时的问题。

> 这里的 IR/AOT 指 `xulo-compiler` 的 Cranelift/LLVM 路径
> （`crates/xulo-compiler/src/irgen/`、`.../llvm/`、`aot.rs`），不涉及任何
> 已移除的 JS `bundle`/`build` 后端。按 `AGENTS.md` 的约定，本文档不改动
> `crates/xulo-codegen`。

**验收**：std 只依赖内核公开接口；stage0/stage1 的 drift gate 保持绿色。

### Phase 2：checker 从接口读取 std 面

- 以 `std-spec/signature-index.md` 或机器可读签名清单为单一来源；
- 生成/校验 `xulo-semantic` 的 std 表；
- 移除硬编码的模块/成员表。

**验收**：改一个 std 签名只需改一处；checker 与 std-spec 不漂移。

### Phase 3：拆纯 std / 宿主 std

- 纯 std 先用 Xulo 写；
- 宿主 std 用 Xulo + platform port；
- `std::math`/`json`/`regex`/`fmt`/`path`/`hint` 先行；
- 宿主模块按能力迁移。

**验收**：纯 std 不依赖 OS；宿主 std 不直接碰 runtime 内部。

### Phase 4：版本化

- 先做 compiler ↔ std 兼容矩阵；
- 再实现 `xupm` 的 resolver/lockfile；
- 最后启用单 std 版本强制。

**验收**：std 补丁版本可独立发布；不兼容版本有明确报错。

### Phase 5：hostless / 裸机（可选，另行提案）

- 内核 hostless profile；
- bare-metal platform port；
- 纯 std 的可用性按能力裁剪。

**验收**：不修改 std 源码即可在 hostless port 上运行纯 std。

---

## 11. 决策与延后事项

### 11.1 已决（指向本文档的决策）

1. **std 的实现形态**：目标是纯 std 用 Xulo 写；迁移期允许保留原生实现；
   Phase 3 的验收标准是“纯 std 不依赖 OS”，不是“必须用 Xulo 写”。
   见 §5.4、§10 Phase 3。
2. **checker 的单一来源**：要求 checker 从机器可读签名清单读取 std 面；
   `signature-index.md` 是人类文档/可由清单生成；具体格式留给 F3。
3. **std 保留根**：`std` 是保留根，用户包不可遮蔽，解析优先；具体机制
   留给 F7。
4. **版本政策**：std 的 minor/major 边界由 `std-spec` §2 定义；本文档只补
   兼容矩阵与单版本规则。弃用周期与补丁承诺见 11.2。
5. **`std::collections`**：0.x 不加入；若未来加入，属普通库类型，不替代
   内建 `Map`。候选状态见 `std-spec` §1.2。
6. **未来内存模型**：std 只依赖 kernel 公开接口；换 GC/内存模型属于 kernel
   内部或大版本，不额外承诺 std 的移植边界。
7. **stage1 一致性**：每个 Phase 的改动要么在 `xuloc` 落地，要么在
   `docs/drift-governance.md` 的 drift ledger 显式记录拒绝；drift gate
   保持绿色。
8. **宏的静态可达性**：sandbox 是强制边界；静态可达性只用于缓存键与可选
   诊断，不作为访问控制的强制项。见 §7.1、F1、F5。

### 11.2 延后（触发条件与归属）

1. **platform port 的 ABI**：能力接口的暴露方式、错误模型、线程/时钟语义；
   触发条件是 Phase 3 宿主模块落地前；归属 kernel RFC。
2. **hostless profile 的入口/panic/分配语义**：是否要单独的 `main` 形式；
   触发条件是 Phase 5；归属 hostless RFC。
3. **版本弃用周期/补丁承诺**：std 的弃用窗口与补丁兼容承诺；归属
   `std-spec` 的版本政策变更。
4. **`entropy` 与 `std::math` 随机成员的 hostless 行为**：固定种子还是缺失；
   见 F6，归属 `std-spec`。

---

## 12. 参考

- Xulo 语言规范：`spec/README.md`、`spec/memory-and-runtime.md`、
  `spec/builtins/prelude.md`、`spec/builtins/cache.md`、
  `spec/builtins/sandbox.md`、`spec/modules/import-export.md`、
  `spec/type-system/errors.md`、`spec/ffi.md`
- Xulo 标准库规范：`std-spec/README.md`、`std-spec/modules/README.md`、
  `std-spec/signature-index.md`
- 实现：`crates/xulo-runtime`、`crates/xulo-std`、`crates/xulo-semantic`、
  `crates/xupm`
- 工程约束：`docs/drift-governance.md`、`docs/stage1-readiness.md`
- F3 设计：`docs/std-signature-manifest.md`

---

## 13. 待办与跨仓库修改（跟踪）

本节的条目是**跨仓库的后续动作或已完成记录**，不是本文档的决策本身。每条都有稳定 ID，
便于在 issue 或 `xulo-lang/spec`、`xulo-lang/std-spec` 的 `changes/` 提案中引用。

- [x] **F1（spec 独立仓库）**：已接受、合并到 `main` 并推送，归档在
      `xulo-lang/spec` 的 `changes/archive/change-macro-cache-key/`（`cfe348f`）：
      宏缓存键覆盖实现**可传递到达**的函数体（任意 module）与可达宏定义，
      不引入 std 专用组件；非字面量 `ast::call_*` 目标名的展开不缓存。
      已折叠进 `builtins/cache.md`；type/const 定义未纳入，另开变更。
      xulo 的 `spec` submodule 已更新到 `21cf03f`。关联 §7.1、§7.2。
- [x] **F2（docs，可选）**：已完成。`AGENTS.md` 的标题从“不得修改
      xulo-codegen”改为“已移除：xulo-codegen”，明确该 crate 与 JS
      `bundle`/`build` 后端已不存在、勿重新引入；Phase 1 的内核收拢仍只
      针对 `xulo-compiler` 的 Cranelift/LLVM 路径。关联 §10 Phase 1。
- [x] **F3（compiler）**：已完成。`std-spec` 的 `signature-manifest.toml` +
      `tools/check-signature-manifest.py`（`00e7cdf`）覆盖 13 模块常量/函数
      并与 `signature-index.md` 校验；`xulo-semantic` 的 `std_face_members`
      与 `builtin_member` 均从清单生成（`8203652`、`804fdd6`），硬编码大表
      已删除；类型成员清单随后加入（std-spec `f322fec`），
      `std_type_entry` 与 `std_inherent_sig` 也由清单生成，静态调用的签名同样
      取自清单。residual：静态调用的分模块消息措辞仍手写。设计见
      `docs/std-signature-manifest.md`。关联 §5.4、§10 Phase 2。
- [x] **F4（std-spec 独立仓库）**：已接受、合并到 `main` 并推送，归档在
      `xulo-lang/std-spec` 的 `changes/archive/change-platform-profiles/`
      （`a3ecbe6`）：纯/宿主分类、能力表（含新增 `os`）、host 模块整体
      门控、`std::http` 可选 `clock`、§5.5 区分可移植性与可用性；
      `os.md`/`time.md` 的 total 声明按能力可用性限定。关联 §4.4–§4.7。
- [x] **F5（spec 独立仓库）**：已接受、合并到 `main` 并推送，归档在
      `xulo-lang/spec` 的 `changes/archive/change-sandbox-resource-boundary/`
      （`21cf03f`）：sandbox 明确为**传递资源边界**，允许不触达禁止资源的纯
      std；输出列入禁止资源；未知调用目标保守处理；并同步
      `builtins/execution.md` 与 `type-system/errors.md` 的资源列表。
      关联 §7.1。
- [x] **F6（std-spec 独立仓库）**：已接受、合并到 `main` 并推送，归档在
      `xulo-lang/std-spec` 的 `changes/archive/change-math-entropy/`
      （`3bdb6f9`）：`std::math::random`/`random_int` 的种子来自 `entropy`
      能力；host 用系统熵，port 可提供固定种子或硬件熵源；两者都没有时
      成员不可用，由工具链在构建期报告（§9、F8）。关联 §4.4、§4.7、§8.1。
- [x] **F7（language/xupm）**：规则已接受。`xulo-lang/spec` 的
      `add-reserved-std-root`（`E0114`、manifest path-name 规则）与
      `change-reserved-std-precedence`（`use std;` 仍为 `E0607`）已合入
      `spec@d2ad42d`；`xulo-lang/std-spec` 的 `change-reserved-std-root`
      已合入 `std-spec@ab087df`，删除 `std` 可被遮蔽的表述。实现已落地
      （`4caad5f`）：`xupm` 校验 `[dependencies]` 的 path name，检查器对根级
      `mod std` 与局部名为 `std` 的 `use` 绑定报 `E0114`，`use std;` 保持
      `E0607`，parser 接受头-only `use PathHead;`。关联 §5.4、§9、§11.1。
- [x] **F8（toolchain）**：已约定能力缺失的稳定工具链错误名
      `capability-unavailable`，消息形如
      `error: capability-unavailable: <member> requires the <capability> capability`，
      并附 `= note: this target does not provide the <capability> capability`；
      不占语言诊断码。实现：`xupm build/run/check/test --profile host|hostless`
      在编译前按清单的模块/成员能力表检查；`host` 为默认，`hostless` 只提供
      纯模块。能力集也进入 `ModuleWorld`/`Analyzer`：宿主模块在 import 与
      限定调用处报 `capability-unavailable`，`std::math` 的 glob face 会
      过滤掉 `random`/`random_int`，`use std::math::random` 报 capability
      错误。关联 §4.7、§9、F4、F6。

> **外部依赖（不重复跟踪）**：`std-spec` §1.3 列出五项语言规范依赖——
> `Math`/`Time` 移出 prelude、`any` 类型、`string.replace`/`split`、
> never-returning 调用、structural record。第 1 项已在 §4.3 注明；其余是
> `std-spec` ↔ `spec` 的既有待办，本文档不重复提案。

> `docs/tasks.md` 只跟踪 stage1 bootstrap，故不使用；本清单随文档一起评审，
> 文档定稿后在对应的**独立仓库**（`xulo-lang/spec`、`xulo-lang/std-spec`）
> 的 `changes/` 下推进。本仓库只保留跟踪条目，不承载规范变更。
