# 工具链与 edition 管理

**状态**：决策记录（xupm 侧行为）。语言的 edition 定义另行在 `xulo-lang/spec` 提案。
**影响范围**：`xupm` 的 manifest 解析、版本选择、错误与警告归属。
**归属**：`xupm`（本仓库）；edition 的规范语义归 `spec`，std 签名归 `std-spec`。

> 文中出现的 `2027`、`2029`、`2030` 等年份只用于示意格式与规则，不代表已经确定或
> 发布的 edition；第一个 edition 的年份见 4.3。

---

## 0. 决策摘要

1. **保留 Rust 写的 stage0 作为种子。** 自举稳定后它不再参与日常构建，但作为可复现的
   bootstrap 起点长期存在。
2. **`xupm` 是工具链管理器**：管理 toolchain 版本、std 签名集（记录而非选择）、
   以及项目依赖。
3. **开发者只感知两个版本**：`xulo x.y.z`（实现）和 `edition YYYY`（语言断代）。
   std 版本随实现出现，仅用于诊断，不是第三个需要选择的版本；manifest 里不出现
   toolchain、seed、std 版本。
4. **edition 是年份制**：每年最多一个，只装破坏性变更；与 1.0 发布无关。
5. **第一个 edition 的年份待定**：等第一个稳定版发布时再定；现在只确定机制。
6. **`edition` 字段可选**：缺省按当前实现支持的最新 edition 解释，并在构建时提醒。

---

## 1. 目标

- 开发者不必知道 seed、std、xuloc 的关系，只需要知道“我在用哪个语言版本”。
- 修 std 或换工具链不需要开发者改 `xupm.toml`。
- 同一个构建图只有一个实现版本，且该选择可复现。
- 破坏性语言变更按年发生，而不是随版本随时发生。

### 非目标

- 不让依赖图解析 std 版本。
- 不引入语言级 `no_std` 开关（hostless 仍用 `--profile`）。
- 不在本文档定义 edition 的语法差异清单。
- 不实现 registry 与网络下载（属后续阶段）。

---

## 2. 分层与版本单元

```
应用 / 第三方包
      │
    xupm                        —— 独立版本
      ├─ 读 [package] edition / [dependencies]
      ├─ 解析并选择 toolchain
      └─ 调用 toolchain
┌─────────────────────────────────────┐
│ toolchain（整体版本化）              │
│  - 编译器（首个稳定版后为 xuloc）    │
│  - std（签名集来自 std-spec）        │
│  - 运行时                            │
└─────────────────────────────────────┘
      │ 仅从源码构建时需要
    seed（Rust 写的 stage0 二进制）
```

| 单元 | 版本形式 | 谁选择 | 记录位置 |
|---|---|---|---|
| `edition` | 四位年份 | 开发者（通常用默认） | `xupm.toml` |
| toolchain | semver | `xupm` 解析 | `xupm.lock` |
| `std` | 跟随 toolchain | 无人选择 | `xupm.lock`（记录） |
| seed | semver | `xupm`（仅源码构建） | `xupm.lock` / release 元数据 |
| 依赖包 | semver | 开发者声明，`xupm` 解析 | `xupm.lock` |

规则：

- 一个构建图只有一个 toolchain；依赖只能通过 `edition` 约束语言版本。
- std 不单独选版本：它随 toolchain，签名集由 std-spec pin 住。
- seed 不写进用户 manifest；正常安装使用预编译 toolchain 时完全不涉及。

---

## 3. 开发者可见的版本

```console
$ xulo --version
xulo 0.3.1 (edition 2029, std 0.3.1)
```

- 第一个括号项是语言断代；没有 edition 时省略。
- 第二个是 std 版本，仅用于诊断，不可选择。

```toml
# xupm.toml
[package]
name = "demo"
version = "0.1.0"
edition = "2029"
entry = "main.xulo"
```

`[package].version` 是包自身的发布版本，与 `edition` 无关。

---

## 4. edition

### 4.1 定义

edition 是**语言规则的日历年快照**：`edition 2029` 表示“按 2029 年冻结的语法与
语义规则编译”。它不表示实现版本，也不承诺 1.0 级稳定性。

### 4.2 粒度与节奏

- 每年最多一个 edition；
- 只包含破坏性语言变更；
- 非破坏性变更（新 std 成员、新 API、修复）不产生新 edition；
- 编译器同时支持一个 edition 窗口（窗口长度见未决事项 2），源码按自己声明的
  edition 解析；
- 同一依赖图中允许不同 edition 的包共存。

### 4.3 第一个年份

待定。规则是：**在第一个稳定版发布时，取那一年的年份作为第一个 edition**。
预发布阶段不设置 edition，也不要求 manifest 写这个字段。

### 4.4 缺省与提醒

- `edition` 可选；缺省解释为**当前实现支持的最新 edition**。
- 当实现已支持至少一个 edition、而包没有声明时，`build`/`run`/`check`/`test`
  在 stderr 输出一次提醒：

  ```text
  warning: `xupm.toml` does not declare `edition`
    = note: assuming edition 2029 (the latest supported edition)
    = help: add `edition = "2029"` under `[package]`
  ```

- 提醒不改变退出码；一次调用最多一条，列出本次命令选中、且没有声明 edition 的包
  （根包、`-p` 选中的成员，或 `--workspace` 展开的成员）。只检查构建目标，不检查
  依赖包；项目外的显式源文件没有 manifest，不参与提醒。
- 没有 edition 的预发布阶段不输出提醒（此时字段没有合法值可写）。
- `xupm new` 在实现已支持至少一个 edition 时写入当时最新的 edition；预发布阶段
  （`SUPPORTED` 为空）省略该字段，因此正常项目不依赖缺省。

（当前输出使用 `warning:` 前缀；`missing-edition` 是第 7 节使用的文档名称。）

### 4.5 错误归属

| 情况 | 归属 | 形式 |
|---|---|---|
| 源码在自身 edition 内使用非法构造 | 语言诊断 | 常规 `E` 码 |
| 包要求的 edition 超出实现支持 | 工具链错误 | `edition-unsupported`，无代码 |
| `edition` 值格式非法（非四位年份、非字符串） | manifest 解析错误 | `xupm` 直接报错（普通错误，不属 `ErrorKind::Toolchain`） |

示例：

```text
error: edition-unsupported: demo requires edition 2030; xulo 0.3.1 supports 2027-2029
  = note: run `xupm xulo upgrade` to get a newer xulo
```

### 4.6 与 1.0 的关系

edition 与 1.0 相互独立：

- 1.0 是实现的成熟度承诺；
- edition 是语言规则的年度快照；
- 预发布阶段也可以冻结年度规则，只是第一个 edition 尚未出现。

两者只在时间点上相关：第一个 edition 的年份取第一个稳定版发布的那一年，但 edition
机制不依赖 1.0 的完成度。

---

## 5. manifest 与 lock

### 5.1 `xupm.toml`

```toml
[package]
name = "demo"
version = "0.1.0"
edition = "2029"          # 可选；四位年份字符串
entry = "main.xulo"

[workspace]
members = ["crates/*"]

[dependencies]
utils = { path = "../utils" }
```

### 5.2 `xupm.lock`（规划）

```toml
lockfile = 1

[impl]
version = "0.3.1"
std     = "0.3.1"
sha256  = "…"
seed    = "0.2.0"         # 仅从源码构建时存在

[[package]]
name = "utils"
source = "path+../utils"
```

- `edition` 不写入 lock：它是源码属性，变化必须来自开发者的编辑。
- `--locked` 要求 lock 与解析结果完全一致；`--offline` 禁止任何网络访问。

---

## 6. 命令面（规划）

```console
# 日常
xupm build | run | check | test

# 依赖
xupm update                     # 在 manifest 范围内更新依赖

# xulo 实现
xupm xulo upgrade               # 升级到项目 edition 允许的最新版本；项目外安装最新版
xupm xulo use <ver>             # 显式指定项目实现版本（含降级），校验 edition 支持，写入 lock
xupm xulo list                  # 已安装版本，以及各自被哪些项目使用
xupm xulo remove <ver>          # 清理

# xupm 自身
xupm upgrade

# 新建与临时版本
xupm new <path>                 # 写入当前最新 edition（尚无 edition 时省略）
xupm build --xulo-version <ver> # 临时指定实现版本，不写 lock
```

规则：

- **不带名词的 `upgrade` 指 xupm 自己；带名词的指那个组件**，与
  `deno upgrade`、`brew upgrade` 一致。
- **安装是隐式的**：缺少所需版本时自动安装，`--offline` 下改为报
  `toolchain-not-installed`；没有单独的 `install` 命令。
- 通过系统包管理器安装的 xupm，`xupm upgrade` 打印对应包管理器的升级命令，
  不自行替换二进制。
- `xupm xulo upgrade` 写入当前项目的 `[impl]`。
- `--xulo-version <ver>` 对 `build`/`run`/`check`/`test` 生效：只覆盖本次调用，
  不写 lock，并与 `--locked` 互斥。
- **版本的三个入口互不重叠**：`edition` 给范围，lock 记结果，`--xulo-version`
  做一次性覆盖。全局默认固定为“最新已安装版本”，不提供修改命令，避免全局状态
  与项目 lock 互相矛盾。
- `xupm xulo use` 校验目标版本支持项目的所有 edition；成功时写入 `xupm.lock` 的
  `[impl]`，不支持时报 `edition-unsupported`，不写 lock。
- **edition 没有子命令**：修改 edition 就是编辑 `xupm.toml`，然后 `xupm check`
  按新规则检查；差异清单与迁移说明由 `spec` 的 edition 文档发布，实现支持的
  窗口用 `xulo --version` 查看。将来若提供自动改写，命令应叫 `xupm edition
  migrate`，并真正修改代码。

---

## 7. 错误与警告名单

工具链错误统一走 `ErrorKind::Toolchain`，不带语言码（与 `capability-unavailable`
一致）：

| 名称 | 触发 |
|---|---|
| `edition-unsupported` | 包要求的 edition 超出实现支持 |
| `toolchain-not-installed` | 需要某个 toolchain，但本地没有且无法自动安装 |
| `toolchain-checksum-mismatch` | 下载或缓存的校验失败 |
| `seed-incompatible` | seed 太旧，无法构建目标版本的编译器源码 |

依赖不能约束 toolchain（第 2 节），且一个构建图只有一个 toolchain，因此不存在
依赖图级别的工具链版本冲突；版本不兼容统一报 `edition-unsupported`。`edition`
值格式错误在 manifest 解析阶段报出，属普通错误，也不在此表。

警告（stderr，不影响退出码）：

| 名称 | 触发 |
|---|---|
| `missing-edition` | 包未声明 edition，且实现已支持至少一个 |

---

## 8. 阶段与现状

| 阶段 | 内容 | 状态 |
|---|---|---|
| 0 | `edition` 字段解析与校验；缺省提醒骨架 | 已实现：解析与校验生效；提醒已接入 `build`/`run`/`check`/`test`，因 `edition::SUPPORTED` 为空而静默 |
| 1 | `xupm.lock` v1；`--locked` / `--offline` | 规划 |
| 2 | toolchain 安装/切换（本地目录与压缩包） | 规划 |
| 3 | release index、平台探测、下载与校验 | 规划 |
| 4 | `xupm` 从编译器解耦（子进程协议、独立发版） | 规划 |
| 5 | 第三方依赖 registry 与传递解析 | 规划 |
| 6 | std 成为可替换产物 | 需要 platform port |

阶段 0 只引入用户可见的字段与提醒，不改变构建行为。

---

## 9. 未决事项

1. 第一个 edition 的年份（稳定版发布时确定）。
2. 编译器支持的 edition 窗口长度与弃用周期。
3. “缺省 = 最新”在第一个公开稳定版发布时复核；此后修改属破坏性变更。
4. `xupm` 与 toolchain 之间的稳定接口形式（子进程 JSON 或 C ABI）。
5. edition 是否也约束 prelude 变更（当前只约束语法与语义规则）。

---

## 10. 参考

- `docs/stdlib-layering.md`：kernel/std 分层、hostless 能力模型。
- `docs/std-signature-manifest.md`：std 表面单一来源。
- `spec` 仓库：语言规范。
- `std-spec` 仓库：std 签名清单与版本政策。
