# 宿主 std 的 platform port 设计（v3）

**状态**：与实现对齐（`xulo-port-api` / `xulo-port-host` 已落地；AOT 宿主端口改为运行时机注册）
**日期**：2026-12-06
**关联**：`docs/stdlib-layering.md` §4.7、`docs/stdlib-layering-impl-plan.md` 批次 4
**范围**：`fs`、`io`、`os`、`net`、`process`、`http` 六个宿主模块的能力接口

> v3 修正：AOT 默认路径不再让 `xulo-std` 直接依赖 `xulo-port-host`。`xulo-std/src/host.rs`
> 只保存运行时机注册的端口构造函数；`xulo-runtime::runtime::xulo_init_host` 在 JIT/AOT
> 入口注册 `HostClock`/`HostEntropy`。`xulo-port-host` 仅留在 `xulo-std` 的 dev-dependencies
> 供语义测试。

> v2 修正：迁移顺序、`Net` 的字节读取、线程/所有权模型、能力缺失的报告时机、
> `process` 超时与句柄类型、`FileStat` 数值类型、句柄回收策略、错误消息清单，
> 以及与实现的签名对齐。设计初稿的 `Http` trait 已废弃（见 §5.6）。

---

## 1. 目标与非目标

**目标**

- 宿主 std 的每个成员只通过能力 trait 访问宿主；
- 纯 std 与 `math`/`time` 不依赖任何宿主实现（4a 的源扫描守住）；
- 解释器按实例注入能力，AOT 通过运行时机注册的宿主端口；
- 失败信息与现有 `Result<_, Error>` 的消息保持兼容。

**非目标（当前阶段）**

- **不做路径沙箱**：`fs` 能力没有根目录限制，程序可读写进程有权限的任何路径；
- **不做命令白名单**：`CommandKind::Shell` 把字符串原样交给 `sh -c` / `cmd /C`；
- **不做异步 I/O**：所有宿主操作阻塞；
- 不改变语言的 `Result`/`Error` 语义；
- 不实现 hostless 入口/panic/分配（Phase 5）。

这些非目标若将来要收敛，属于单独的能力/port 提案，不在本文档内。

---

## 2. 实现现状

| 模块 | 状态 | 宿主实现 |
|---|---|---|
| `os` | 已完成 | `xulo-port-host::HostOs` |
| `io` | 已完成 | `xulo-port-host::HostIo` |
| `fs` | 已完成 | `xulo-port-host::HostFs` |
| `process` | 已完成 | `xulo-port-host::HostProcess`（进程级句柄注册表） |
| `net` | 已完成 | `xulo-port-host::HostNet`（进程级 socket 注册表） |
| `http` | 已完成 | **不新增 port**；通过 `Net` 的原始字节读写实现，协议层留在 `xulo-std` |
| `math`/`time`（确定性部分） | 已完成 | `xulo-std` 纯函数 |
| `math::random`、`time::*` | 已完成 | `Entropy` / `Clock` 能力 |

---

## 3. 所有权与线程模型

**能力集不是进程静态量。** `Capabilities` 持有 `Rc<dyn Clock>` 等 trait 对象，
不是 `Send`/`Sync`，因此：

- **解释器**：每个 `Interpreter` 实例持有 `Rc<Capabilities>`（`Interpreter::new` 取宿主集，
  `Interpreter::with_capabilities` 供测试注入）；子解释器/任务共享父实例的 `Rc`。
- **AOT/`ffi`**：没有解释器上下文，入口按调用构造轻量的端口句柄
  （`xulo_port_host::os()` 等返回 `Rc<...>`，都是零大小实现的 `Rc::new`）。
- **共享可变状态**：`net` 与 `process` 的句柄注册表是**进程级** `Mutex<HashMap<..>>`，
  不随 `Capabilities` 实例走；这样 AOT 每次新建端口句柄也能看到同一批句柄。
- **RNG**：`xulo-std/src/host.rs` 用 `thread_local!` 保存 AOT 默认随机流；
  解释器的随机流在 `Interpreter` 里（逐实例）。

**能力缺失的报告时机**

1. **编译期（正常路径）**：`xupm check/build --profile hostless` 与 checker 按清单的
   模块/成员能力表报 `capability-unavailable`，程序不会进入运行时；
2. **运行时（AOT/测试）**：只有显式构造 `Capabilities::empty()` 或缺少某项能力时，
   native 的 `require_*` 才返回同样的 `capability-unavailable` 工具链错误。
   解释器在 `new()` 里总是装宿主能力集，普通 `xulo run` 不会走到这一分支。

---

## 4. 公共类型

```rust
pub struct PortError { pub message: String }
pub type PortResult<T> = Result<T, PortError>;

pub struct FileStat {
    pub kind: String,   // "file" | "directory"
    pub size: u64,
    pub modified: u64,  // ms since the Unix epoch, 0 when the host will not say
    pub mode: u64,      // POSIX permission bits, low 12 bits
}

pub enum CommandKind {
    Shell(String),
    Direct { program: String, args: Vec<String> },
}

pub struct CommandSpec {
    pub kind: CommandKind,
    pub input: Option<String>,
    pub cwd: Option<String>,
    pub envs: Vec<(String, String)>,
    pub timeout: Option<u64>, // ms; the only timeout source for a child
}
pub struct RunOutput { pub stdout: String, pub stderr: String, pub code: i64 }
pub struct LaunchResult { pub id: u64, pub pid: u64 }
```

- **没有 `ChildHandle` 这个 API 类型**：`launch` 返回 `LaunchResult`，语言侧的
  `Child` 由 `xulo-std::process::ChildHandle { id, pid }` 持有（pid 在 launch 时确定，
  `Child::pid` 永远可答，句柄消耗后也是事实）。
- **数值类型统一为 `u64`**：`FileStat.size/modified/mode` 与
  `Fs::set_times(u64)`、`Fs::set_mode(u64)` 一致；`modified` 用毫秒。
- **句柄类型**：`net` 句柄是 `i64`（沿用语言的数值类型，语言侧传入前已收窄）；
  `process` 句柄是 `u64`。两者都由 port 分配，语言层只透传。

---

## 5. 能力 trait（与实现一致）

### 5.1 `Clock` / `Entropy`

```rust
pub trait Clock {
    fn wall_nanos(&self) -> i128;
    fn monotonic_nanos(&self) -> u128;
}
pub trait Entropy {
    fn fill(&self, buf: &mut [u8]) -> Result<(), MissingCapability>;
}
```

`Rng::from_entropy` 在实例构造时取一次种子；`std::time` 的四个读时钟函数接收
`&dyn Clock`。

### 5.2 `Os`

```rust
pub trait Os {
    fn getenv(&self, name: &str) -> PortResult<Option<String>>;
    fn setenv(&self, name: &str, value: &str) -> PortResult<()>;
    fn unsetenv(&self, name: &str) -> PortResult<()>;
    fn cwd(&self) -> PortResult<String>;
    fn chdir(&self, path: &str) -> PortResult<()>;
    fn home_dir(&self) -> PortResult<String>;
    fn tmp_dir(&self) -> String;
    fn pid(&self) -> i64;
    fn platform(&self) -> &'static str;
    fn arch(&self) -> &'static str;
    fn cpu_count(&self) -> i64;
    fn host_name(&self) -> PortResult<String>;
    fn user_name(&self) -> PortResult<String>;
    fn exec_path(&self) -> PortResult<String>;
}
```

**依赖关系**：trait 本身不依赖 `Fs`；`tmp_dir`/`home_dir`/`chdir` 在宿主实现里
直接用 OS 文件系统 API。清单把 `std::os` 声明为需要 `{os, fs}`，因此编译期门控
要求两个能力都在；迁移顺序里 `os` 可以先行，不受该门控影响（门控是编译期事实，
不是 trait 的构造依赖）。

`setenv`/`unsetenv` 的**名称合法性**（非空、不含 `=`、不含 NUL）在 `xulo-std` 校验，
port 只负责调用；`getenv` 的非法 UTF-8 由 port 报错。

### 5.3 `Io`

```rust
pub enum Stream { Stdin, Stdout, Stderr }
pub trait Io {
    fn write(&self, stream: Stream, text: &str, newline: bool) -> PortResult<()>;
    fn flush(&self, stream: Stream) -> PortResult<()>;
    fn read_line(&self) -> PortResult<Option<String>>;
    fn read_all(&self) -> PortResult<String>;
    fn read_bytes(&self, max: usize) -> PortResult<Option<Vec<u8>>>;
    fn is_tty(&self, stream: Stream) -> bool;
}
```

- `read_line`：读到 `\n`（去掉 `\r\n`），`None` 是 EOF；
- `read_all`：读到 EOF，按 UTF-8 解码；
- `read_bytes(max)`：最多 `max` 个**原始字节**，`None` 是 EOF。这是 `std::io::read_n`
  的底层；未完成的 UTF-8 序列由 `xulo-std` 的 `PENDING` 缓冲保留到下一次调用，
  不会读一行，也不会把 `max` 当行边界。

### 5.4 `Fs`

```rust
pub trait Fs {
    fn read(&self, path: &str) -> PortResult<String>;
    fn write(&self, path: &str, content: &str) -> PortResult<()>;
    fn append(&self, path: &str, content: &str) -> PortResult<()>;
    fn exists(&self, path: &str) -> bool;
    fn create_new(&self, path: &str, contents: &str) -> PortResult<()>;
    fn touch(&self, path: &str) -> PortResult<()>;
    fn set_times(&self, path: &str, modified_ms: u64) -> PortResult<()>;
    fn set_mode(&self, path: &str, mode: u64) -> PortResult<()>;
    fn remove(&self, path: &str) -> PortResult<()>;
    fn mkdir(&self, path: &str) -> PortResult<()>;
    fn realpath(&self, path: &str) -> PortResult<String>;
    fn stat(&self, path: &str) -> PortResult<FileStat>;
    fn copy(&self, from: &str, to: &str) -> PortResult<()>;
    fn rename(&self, from: &str, to: &str) -> PortResult<()>;
    fn remove_dir(&self, path: &str) -> PortResult<()>;
    fn read_dir(&self, path: &str) -> PortResult<Vec<String>>;
    fn walk(&self, path: &str) -> PortResult<Vec<String>>;
    fn read_bytes(&self, path: &str) -> PortResult<Vec<u8>>;
    fn write_bytes(&self, path: &str, bytes: &[u8]) -> PortResult<()>;
    fn append_bytes(&self, path: &str, bytes: &[u8]) -> PortResult<()>;
    fn temp_file(&self, dir: Option<&str>, prefix: Option<&str>) -> PortResult<String>;
    fn temp_dir(&self, dir: Option<&str>, prefix: Option<&str>) -> PortResult<String>;
}
```

**目录语义**（跨平台一致）：

- `read_dir` 返回目录项的**裸文件名**（不含父路径），排序后返回；
- `walk` 返回起始路径本身 + 其下所有路径，目录先于其内容；符号链接只列出、
  不向下遍历（避免环和越界）；每一层都排序；
- `temp_file`/`temp_dir` 在 `dir`（`None` 用宿主临时目录）下创建唯一空条目，
  **不会自动清理**，调用方负责删除；`dir` 不存在或不是目录是 `Err`。

### 5.5 `Net`

```rust
pub trait Net {
    fn tcp_listen(&self, addr: &str) -> PortResult<i64>;
    fn tcp_accept(&self, listener: i64, timeout_ms: Option<u64>) -> PortResult<i64>;
    fn tcp_connect(&self, addr: &str, timeout_ms: Option<u64>) -> PortResult<i64>;
    fn read(&self, handle: i64, max: usize, timeout_ms: Option<u64>)
        -> PortResult<Option<String>>;          // lossy UTF-8
    fn read_bytes(&self, handle: i64, max: usize, timeout_ms: Option<u64>)
        -> PortResult<Option<Vec<u8>>>;         // raw bytes
    fn write(&self, handle: i64, text: &str, timeout_ms: Option<u64>) -> PortResult<i64>;
    fn shutdown(&self, handle: i64) -> PortResult<()>;
    fn shutdown_write(&self, handle: i64) -> PortResult<()>;
    fn close(&self, handle: i64) -> PortResult<()>;
    fn local_addr(&self, handle: i64) -> PortResult<String>;
    fn peer_addr(&self, handle: i64) -> PortResult<String>;
}
```

- `read` 与 `read_bytes` 分工：语言 `std::net::sock_read` 用 `read`（按 UTF-8 lossy 解码，
  与历史行为一致）；`std::http` 用 `read_bytes` 做字节级协议解析，避免多字节字符被
  read 边界截断。
- **句柄类型**：语言侧是 `number`，到 port 收窄为 `i64`；负数和未知句柄都按
  “socket handle N is not open” 处理。
- 句柄 id **单调递增、永不复用**（`AtomicI64`），关闭后的旧 id 不会误操作新连接。

### 5.6 `Process`

```rust
pub trait Process {
    fn exit(&self, code: i32) -> !;
    fn args(&self) -> Vec<String>;
    fn run(&self, spec: &CommandSpec) -> PortResult<RunOutput>;
    fn launch(&self, spec: &CommandSpec) -> PortResult<LaunchResult>;
    fn wait(&self, child: u64) -> PortResult<RunOutput>;
    fn kill(&self, child: u64) -> PortResult<()>;
}
```

- **超时只有一处**：`CommandSpec.timeout`；`std::process::run`/`launch` 的简写把参数写进
  spec，trait 方法不再另收 `timeout_ms`。`exec` 是 `std` 层的简写，构造 `Direct` spec 后
  走同一个 `run`。
- **超时的执行时机**：`run` 在调用期间按 deadline 轮询，过期就 kill + reap 并返回超时错误。
  `launch` 只把 `started` 与 `timeout` 记在 port 状态里，**没有后台定时器**；deadline 只在
  `wait(child)` 期间检查（`wait_until`）。因此：不调用 `wait` 就不会因超时被杀；子进程在
  deadline 之前已经退出时，即使 `wait` 调用得很晚，也返回它的记录而不是超时错误。
- `launch` 返回 `LaunchResult { id, pid }`；语言 `Child::pid` 用保存的 `pid`，句柄消耗后
  仍是事实。port 状态里不再重复存 pid。
- `exit` 在宿主实现里先 flush stdout/stderr，再 `std::process::exit`；解释器在调用前
  先把缓冲的 `print` 行写到 stdout。
- 句柄 id 单调递增、永不复用；`wait` 后句柄标记为 spent，`kill`/`wait` 再调用都报
  “child handle is spent”。

### 5.7 `Http`（不是能力）

`std::http` 的清单声明是 `capabilities = ["net"]`，因此**不新增 `Http` trait**。
实现方式：

- `xulo-std::http::fetch/request` 接收 `&dyn Net`，用 `read_bytes` 做字节级解析；
- `Server` 只是 `net` 监听器句柄 + 绑定地址；`serve(&dyn Net, handler)` 循环
  `tcp_accept`，交给语言 handler，写回响应后关闭连接；
- `Date` 头仍由宿主时钟生成（可选 `clock` 能力），缺失时不写。

设想过但**不采用**的 `Http` trait（`fetch`/`request`/`accept`/`respond`）会把 HTTP
协议拆到 port，和清单的能力划分不一致。

---

## 6. 错误语义

宿主失败 → `PortError { message }` → `xulo-std` 包装成 `Result::Err(Error(message: ...))`。
能力缺失 → `require_*` 返回 `MissingCapability` → `capability-unavailable`（无诊断码）。

**需要保持的消息文本**（语言侧测试与示例依赖）：

| 模块 | 文本（模板） |
|---|---|
| `fs` | ``cannot {op} `{path}`: {os error}``；``cannot stat `{path}`: not a file or directory``；``cannot copy `{from}` onto its own source``；``cannot rename `{from}` onto itself``；``cannot walk `{path}`: not a directory``；``cannot remove directory `{path}`: not a directory (it is a symbolic link)``；``cannot set mode `{path}`: mode {mode} outside 0 …= 4095`` |
| `os` | ``cannot read environment variable `{name}`: value is not valid UTF-8``；``cannot get current directory: {e}``；``cannot change directory to `{path}`: {e}``；``cannot determine the home directory: `{var}` is not set``；``cannot determine the host name``；``cannot determine the user name: `{var}` is not set``；``cannot determine the executable path: {e}`` |
| `os`（std 校验） | ``cannot set environment variable: name is empty``；``cannot set environment variable `{name}`: name contains '='``；``... contains a NUL byte``；``unset`` 同理 |
| `io` | ``cannot write to stdout/stderr: {e}``；``cannot flush stdout/stderr: {e}``；``cannot read from stdin: {e}``；``cannot read from stdin: invalid UTF-8 at byte N``；``std::io::read_n: max must be in 1..=16777216, found {max}`` |
| `net` | ``socket handle {h} is not open``；``socket handle {h} is a listener, not a stream``；``socket handle {h} is a stream, not a listener``；``cannot resolve `{addr}`: {e}``；``cannot listen on `{addr}`: {e}``；``accept failed: {e}``；``accept timed out after {timeout:?} ms``；``cannot connect to `{addr}`: {e}``；``read size must be between 1 and 16777216, found {max}``；``read timed out after {timeout:?} ms``；``read failed: {e}``；``write timed out after {timeout:?} ms``；``write failed: {e}``；``shutdown failed: {e}``；``local_addr failed: {e}``；``peer_addr failed: {e}`` |
| `process` | ``cannot run `{display}`: {e}``；`` `{display}` child handle is spent ``；`` `{display}` child has already exited ``；``cannot kill `{display}`: {e}``；``cannot wait for `{display}`: {e}``；`` `{display}` timed out after {ms} ms ``；`` `{display}` output exceeds 16777216 bytes per stream `` |

`PortError` 不携带 span；span 由解释器的 native 调用点补（多数为 `0..0`）。

---

## 7. 阻塞、超时与时钟

- 所有宿主操作阻塞；`net`/`http` 的调用级超时通过 trait 参数下传。
- 子进程超时在 `HostProcess` 里用 `Instant` + 1 ms 轮询；`run` 在调用内检查，`launch`
  只在 `wait` 时检查（§5.6），没有后台定时器。**不注入 `Clock`**，因为超时是 port 的内部
  实现细节，且 `Clock` 的测试替身会改变 `Instant` 语义。
- `std::time::sleep` 留在解释器的任务调度器（timer 条目），不进入 port。
- 取消/中断不引入；`Child::kill` 与 `sock_shutdown*` 是显式操作。

---

## 8. 句柄生命周期

- `net` 与 `process` 的注册表是进程级 `Mutex<HashMap<..>>`；`Capabilities` 的
  端口句柄本身是零大小包装，不持有状态。
- id 由 `AtomicI64` / `AtomicU64` 单调分配，**永不复用**；关闭后的旧 id 不会
  命中新连接/新子进程。
- `net` 的释放是 `sock_close`；子进程的释放是 `wait`（reap、排空管道、标记 spent）。
  `kill` 只发信号，不 reap、不释放；`kill` 之后仍需 `wait` 才能收尸并进入 spent 状态。
- `wait` 后 port 保留该子进程的状态（`spent` 标记、已结束状态、display/timeout），
  但不再接受第二次 `wait`；**pid 不在 port 里**，它由
  `xulo-std::process::ChildHandle { id, pid }` 持有，launch 后一直可答。
- **没有“port 被丢弃时自动释放”**：注册表不随 `Rc` 析构清空，也不在 `wait` 后删除
  （保留 spent 诊断，并保证 id 不复用）；进程退出时由 OS 回收。
  因此“释放”指子进程被 reap / socket 被关闭，不表示注册表条目消失。
- 解释器/测试若需要批量清理，应显式 `sock_close`；进程句柄没有批量清理 API。

---

## 9. 迁移状态与验收

六个宿主模块全部完成；每步都保持：

- 解释器 native 从 `interp.capabilities()`（`Rc<Capabilities>`）按模块取
  `Capabilities::os()`/`io()`/`fs()`/`process()`/`net()`，缺失时 `require_*` 报
  `capability-unavailable`；AOT 经 `xulo_port_host::{os,io,fs,process,net}()` 构造端口句柄；
- `xulo-std/tests/host_boundary.rs` 守住：纯模块不碰宿主；已迁移模块不再直接调用
  宿主 API；`src/host.rs` 只依赖 `xulo-port-api`，宿主端口由 runtime 注册；
- 每个模块有“能力缺失 → `capability-unavailable`”测试与至少一个能力替身测试；
- 现有语义测试的消息断言保持不变；
- AOT differential 与 drift gate 全绿。

---

## 10. 已决定事项（原开放问题）

1. **`FileStat`/`CommandSpec` 等数据记录放 `xulo-port-api`**；HTTP 的
   `Request`/`Response` 留在 `xulo-std`（它们是语言类型，port 不感知协议）。
2. **不引入 `Http` 能力**：`std::http` 通过 `net` 实现（§5.7）。
3. **`exit` 返回 `!`**：宿主实现先 flush stdout/stderr；解释器额外先输出缓冲的
   `print` 行。trait 对象上的 `!` 返回合法。
4. **`process` 不使用 `Clock`**：超时用 `Instant` 轮询（§7）。
5. **句柄类型**：`net` 用 `i64`（语言数值），`process` 用 `u64`；都单调递增、不复用。
6. **数值类型**：`FileStat` 与 `set_times`/`set_mode` 统一为 `u64`（§4）。
7. **pid 不再有第二个来源**：`LaunchResult.pid` 是唯一来源，trait 不提供
   `pid(child)`，`Child::pid` 返回 launch 时保存的值。

---

## 11. 剩余开放项

1. **hostless/bare-metal port**（ADR Phase 5）：`memory`/`clock`/`entropy` 的实现与
   入口/panic 语义，另行提案。
2. **路径沙箱**：`fs` 的根目录限制、`process` 的命令白名单；当前明确为非目标。
3. **异步 I/O**：阻塞模型下的 `timeout` 轮询是否有更高效实现。
4. **句柄表增长**：`process` 保留 spent 状态（用于 spent 诊断与 id 不复用）会让表随
   launch 次数增长；若将来需要，可加“已收集句柄”的压缩策略，但不得复用 id。
