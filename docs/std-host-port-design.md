# 宿主 std 的 platform port 设计（批次 4b）

**状态**：设计草案（待评审后进入 4c 实现）
**日期**：2026-12-05
**关联**：`docs/stdlib-layering.md` §4.7、`docs/stdlib-layering-impl-plan.md` 批次 4b
**范围**：`fs`、`io`、`os`、`net`、`process`、`http` 六个宿主模块的能力接口

> 批次 2 已经把 `entropy`/`clock` 走通（`xulo-port-api` + `xulo-port-host`）。
> 本文件把其余宿主能力按同一模型设计完，4c 再按 §9 的顺序实现。

---

## 1. 目标与非目标

**目标**

- 宿主 std 的每个成员只通过能力 trait 访问宿主；
- 纯 std 与 `math`/`time` 不依赖任何宿主实现（4a 的扫描已守住）；
- 解释器按实例注入能力（D8），AOT 走宿主 shim；
- 失败信息与现有 `Result<_, Error>` 的消息保持兼容。

**非目标**

- 不改变语言的 `Result`/`Error` 语义；
- 不引入异步 I/O；阻塞语义与当前一致；
- 不实现 hostless 入口/panic/分配（Phase 5）；
- 不重写纯函数（`path`、`json`、`regex`、`fmt`）。

---

## 2. 现状

`xulo-std` 的宿主模块直接调用 Rust `std`：

| 模块 | 直接依赖 |
|---|---|
| `fs.rs` | `std::fs`、`SystemTime`、`temp_dir` |
| `io.rs` | `std::io::{stdin, stdout, stderr}` |
| `os.rs` | `std::env`、`std::fs`、`std::process`、`std::thread` |
| `net.rs` | `std::net`、`Instant`、`thread::sleep` |
| `process.rs` | `std::process::Command`、`Instant`、`thread::sleep` |
| `http.rs` | 基于 `net` 的 socket；`SystemTime`（`Date` 头） |

`xulo-std/src/host.rs` 是唯一的 AOT shim，目前只处理 `Math::random` 与 `Time::*`。
`crates/xulo-std/tests/host_boundary.rs` 守住“纯模块不碰宿主、只有 `host.rs` 引用 port”的边界。

---

## 3. 分层与依赖

```
xulo-port-api   ←  traits + PortError + 数据记录（无依赖）
xulo-port-host  ←  HostFs/HostIo/HostOs/HostNet/HostProcess/HostHttp
xulo-std        ←  宿主模块的语义 + Result 包装（只依赖 port-api）
xulo-runtime    ←  Interpreter 持有 Capabilities；AOT 经 xulo-std::host
```

- 解释器：`Interpreter::with_capabilities` 注入；每个 native 从 `interp.capabilities()` 取 trait 对象。
- AOT：`xulo-std/src/host.rs` 持有一份宿主 `Capabilities` 静态实例（线程安全只读）。
- hostless：能力集为空；语义门控在编译期已经报 `capability-unavailable`，
  运行时不会走到宿主模块。

---

## 4. 公共类型

```rust
/// A port failure: the message becomes the language `Error.message`.
pub struct PortError {
    pub message: String,
}

pub type PortResult<T> = Result<T, PortError>;
```

不使用 `std::io::Error` 作为公共错误类型：语言侧只暴露 `Error(message)`，
而现有测试与示例依赖具体的消息文本。宿主实现负责把 `io::Error` 映射成 `PortError`。

数据记录放在 `xulo-port-api`，因为 trait 的签名需要它们：

```rust
pub struct FileStat {
    pub size: u64,
    pub modified_ms: i64,
    pub mode: u32,
    pub is_dir: bool,
}

pub struct RunOutput {
    pub status: i32,
    pub stdout: String,
    pub stderr: String,
}

pub struct ChildHandle { pub id: u64 }
```

`http` 的 `Request`/`Response`/`Header` 保持在 `xulo-std`（它们是 std 的类型，
trait 只传借用视图，见 §5.6）。

---

## 5. 能力 trait

> **实现注记（2026-12-05）**：实际定义以 `xulo-port-api` 为准。与下方设计初稿的差异：
> `net` 句柄沿用语言的数值类型 `i64`；`process` 句柄是 `u64`，超时放在
> `CommandSpec.timeout` 里，`launch` 返回 `LaunchResult { id, pid }`；
> `read` 返回 `PortResult<Option<String>>`（EOF 是 `None`），`write` 返回
> `PortResult<i64>`（写入字节数）。

签名以 `std-spec/signature-manifest.toml` 的成员为准；下面给出 trait 方法，
省略与语言成员同名但仅做类型转换的糖。

### 5.1 `Fs`

```rust
pub trait Fs {
    fn read(&self, path: &str) -> PortResult<String>;
    fn write(&self, path: &str, content: &str, append: bool) -> PortResult<()>;
    fn read_bytes(&self, path: &str) -> PortResult<Vec<u8>>;
    fn write_bytes(&self, path: &str, bytes: &[u8], append: bool) -> PortResult<()>;
    fn create_new(&self, path: &str, contents: &str) -> PortResult<()>;
    fn exists(&self, path: &str) -> bool;
    fn remove(&self, path: &str) -> PortResult<()>;
    fn mkdir(&self, path: &str) -> PortResult<()>;
    fn remove_dir(&self, path: &str) -> PortResult<()>;
    fn realpath(&self, path: &str) -> PortResult<String>;
    fn stat(&self, path: &str) -> PortResult<FileStat>;
    fn copy(&self, from: &str, to: &str) -> PortResult<()>;
    fn rename(&self, from: &str, to: &str) -> PortResult<()>;
    fn read_dir(&self, path: &str) -> PortResult<Vec<String>>;
    fn walk(&self, path: &str) -> PortResult<Vec<String>>;
    fn touch(&self, path: &str) -> PortResult<()>;
    fn set_times(&self, path: &str, modified_ms: u64) -> PortResult<()>;
    fn set_mode(&self, path: &str, mode: u64) -> PortResult<()>;
    fn temp_file(&self, dir: Option<&str>, prefix: Option<&str>) -> PortResult<String>;
    fn temp_dir(&self, dir: Option<&str>, prefix: Option<&str>) -> PortResult<String>;
}
```

### 5.2 `Io`

```rust
pub trait Io {
    fn write(&self, stream: Stream, text: &str, newline: bool) -> PortResult<()>;
    fn flush(&self, stream: Stream) -> PortResult<()>;
    fn read_stdin(&self, max: Option<usize>) -> PortResult<Option<String>>;
    fn read_line(&self) -> PortResult<Option<String>>;
    fn is_tty(&self, stream: Stream) -> bool;
}

pub enum Stream { Stdout, Stderr }
```

`std::io::read`（无参）与 `read_n(max)` 复用 `read_stdin`；`read_line` 保留独立方法，
因为它只读到换行。

### 5.3 `Os`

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

`std::os` 需要 `{os, fs}` 两个能力（`tmp_dir`/`home_dir`/`chdir` 依赖文件系统）；
`Capabilities::os()` 只在两者都在时返回 `Some`，与 `std-spec` 的模块门控一致。

### 5.4 `Net`

句柄是 port 拥有的 `u64` id（语言层已经是这个模型）：

```rust
pub trait Net {
    fn tcp_listen(&self, addr: &str) -> PortResult<u64>;
    fn tcp_accept(&self, listener: u64, timeout_ms: Option<u64>) -> PortResult<u64>;
    fn tcp_connect(&self, addr: &str, timeout_ms: Option<u64>) -> PortResult<u64>;
    fn read(&self, handle: u64, max: usize, timeout_ms: Option<u64>) -> PortResult<String>;
    fn write(&self, handle: u64, text: &str, timeout_ms: Option<u64>) -> PortResult<usize>;
    fn shutdown(&self, handle: u64) -> PortResult<()>;
    fn shutdown_write(&self, handle: u64) -> PortResult<()>;
    fn close(&self, handle: u64) -> PortResult<()>;
    fn local_addr(&self, handle: u64) -> PortResult<String>;
    fn peer_addr(&self, handle: u64) -> PortResult<String>;
}
```

### 5.5 `Process`

```rust
pub trait Process {
    fn exit(&self, code: i32) -> !;
    fn args(&self) -> Vec<String>;
    fn run(&self, spec: &CommandSpec, timeout_ms: Option<u64>) -> PortResult<RunOutput>;
    fn exec(&self, spec: &CommandSpec, timeout_ms: Option<u64>) -> PortResult<RunOutput>;
    fn launch(&self, spec: &CommandSpec) -> PortResult<u64>;
    fn wait(&self, child: u64, timeout_ms: Option<u64>) -> PortResult<RunOutput>;
    fn kill(&self, child: u64) -> PortResult<()>;
    fn pid(&self, child: u64) -> PortResult<i64>;
}

pub struct CommandSpec {
    pub shell: bool,
    pub program: String,
    pub args: Vec<String>,
    pub cwd: Option<String>,
    pub env: Vec<(String, String)>,
    pub input: Option<String>,
    pub timeout_ms: Option<u64>,
}
```

`Command`/`Child` 的语言类型在 `xulo-std`，trait 只接收 `CommandSpec` 与句柄 id。

### 5.6 `Http`

`Http` 组合 `Net`，不重复 socket 原语：

```rust
pub trait Http {
    fn fetch(&self, url: &str, timeout_ms: Option<u64>) -> PortResult<HttpResponse>;
    fn request(
        &self,
        method: &str,
        url: &str,
        headers: &[(String, String)],
        body: Option<&str>,
        timeout_ms: Option<u64>,
    ) -> PortResult<HttpResponse>;
    fn listen(&self, addr: &str) -> PortResult<u64>;
    fn accept(&self, listener: u64) -> PortResult<(u64, HttpRequest)>;
    fn respond(&self, conn: u64, response: &HttpResponse) -> PortResult<()>;
}

pub struct HttpRequest {
    pub method: String,
    pub path: String,
    pub query: String,
    pub form: String,
    pub headers: Vec<(String, String)>,
    pub body: String,
    pub version: String,
    pub remote_addr: String,
}

pub struct HttpResponse {
    pub status: i64,
    pub headers: Vec<(String, String)>,
    pub body: String,
}
```

`Date` 头由 `Clock` 提供（可选能力）；缺失时不写该头，与 `std-spec` 的可选 `clock` 一致。

---

## 6. 错误模型

- 宿主失败 → `PortError { message }` → `xulo-std` 包装成语言的 `Result::Err(Error(message: ...))`。
- 能力缺失 → 在调用宿主 trait 之前由 `Capabilities::require_*` 返回
  `MissingCapability` → 运行时/工具链报 `capability-unavailable`（无诊断码）。
- `PortError` 不携带 span；span 由解释器的 native 调用点补上（当前多数 native 用 `0..0`）。

---

## 7. 阻塞与并发

- 所有 trait 方法按当前语义阻塞；`timeout_ms` 原样下传。
- `std::time::sleep` 留在解释器的任务调度器（`timer` 条目），不进入 port。
- `process` 的超时轮询目前在 `process.rs` 用 `Instant` + `sleep`；迁移后由 host 实现负责，
  `Clock` 仍可用于可测试的轮询。
- 取消/中断不引入；`Child::kill` 保持显式。

---

## 8. 句柄生命周期

- `net` 与 `process` 的句柄由 port 内部注册表持有，语言层只看到 `u64`。
- `sock_close`/`Child::kill`+`wait` 显式释放；迁移期间保持与现有测试一致。
- port 被替换或丢弃时释放全部句柄；解释器退出时同样。
- 跨句柄的 `Rc` 不进入语言值，避免泄漏到 GC。

---

## 9. 迁移顺序与每步清单

按依赖从少到多：

1. `os`（无句柄）
2. `io`（标准流）
3. `fs`（无句柄，但成员最多）
4. `process`（子进程句柄）
5. `net`（socket 句柄）
6. `http`（组合 `net` + 可选 `clock`）

每一步：

1. 在 `xulo-port-api` 加 trait 与数据记录；
2. 在 `xulo-port-host` 加宿主实现；
3. `xulo-std` 的函数改成接收 `&dyn Trait`（或 `&Capabilities`），语义不变；
4. 解释器的 native 从 `interp.capabilities()` 取能力；
5. `xulo-std/src/host.rs` 的 AOT 路径接同一实现；
6. 语义测试保持通过，新增“能力缺失 → capability-unavailable”用例；
7. `host_boundary` 扫描扩到该模块：不得再出现直接宿主调用。

---

## 10. 测试

- 每个宿主模块至少一个 port 测试替身（内存文件系统、假环境、假进程/网络）；
- 保留现有 `tests/{fs,io,os,net,process,http}_semantics.rs` 作为端到端语义；
- 新增能力缺失用例（`Capabilities::empty()` → `capability-unavailable`）；
- AOT differential 与 drift gate 必须保持绿色；
- 源扫描：宿主模块只出现 trait 调用，不出现 `std::fs`/`std::process` 等。

---

## 11. 开放问题

1. `FileStat`/`HttpRequest` 等数据记录放 `xulo-port-api` 还是 `xulo-std`？本稿放在 API，
   只有 `http` 的借用视图留在 std。
2. `Http` 是否直接复用 `Net` 的句柄，还是完全独立？本稿独立，宿主实现可内部复用。
3. `process::exit` 返回 `!` 在 trait 中是否可行？Rust 允许，宿主实现直接调用 `std::process::exit`。
4. 超时轮询是否改用 `Clock`（可测试）还是保留 `Instant`？倾向 `Clock`，但会多一次动态分派。
5. 迁移期 `xulo-std` 是否允许同时保留旧签名（默认宿主）与能力参数版本？倾向不保留，
   一次性改完一个模块，避免双份语义。
