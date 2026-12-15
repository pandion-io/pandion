# 运行时、I/O 与线程模型

- 状态：v1（2026-12-15，A-RT1 决策 C 已落账）
- 关联：[ARCH-TODO A-RT1/A-IO1/A-RT2/A-RT3](../ARCH-TODO.md)、[MEMORY.md](MEMORY.md)、[ARCHITECTURE.md](ARCHITECTURE.md)

## 1. 决策与约束

**决策：Tokio 每核独立 `current_thread` runtime + `LocalSet`/`LocalRuntime`，禁止 multi-thread work-stealing。**

选择理由：

- 复用成熟的 HTTP/TLS/timer/测试生态，避免自研整套 HTTP/1 服务端；
- 每核一个 runtime、热路径状态 `!Send`，从类型上阻止任务迁移与跨核释放；
- Windows 由 Tokio/mio 的 IOCP 支持覆盖，不需要把 io_uring 变成硬依赖；
- `LocalRuntime` 已在 Tokio 1.51 稳定，per-core 模型是受支持的官方路径。

同时满足：

- **常量内存**：所有队列/池/任务/连接有固定上限；阻塞工作不进入 reactor。
- **平台**：Linux（epoll，可选 io_uring 后端）、Windows（IOCP）、`sim`（测试）、实验性 wasm/wisp。
- **可观测**：每核队列深度、池占用、任务数、拒绝数、线程数。

## 2. 每核运行时模型

### 2.1 构造

每个 reactor 线程执行：

```rust
let rt = tokio::runtime::Builder::new_current_thread()
    .enable_all()
    .build_local(tokio::runtime::LocalOptions::default())?; // 或 build() + LocalSet
let local = tokio::task::LocalSet::new();
rt.block_on(local.run(async {
    // 本核的 listener、连接状态、池、任务
}))
```

- 一个 OS 线程 = 一个 runtime = 一个核；线程数在启动时固定。
- `pandion-runtime` 提供 `CorePool`（固定线程数、每个线程一个 `current_thread` runtime + `LocalSet`、共享 `Shutdown` 信号并 join）与 `serve_listener`（按连接上限背压、`JoinSet` 拥有处理器、关闭时取消并回收）。
- 每个核 `bind` + `SO_REUSEPORT`（Linux）或由 acceptor 按连接分派；连接生命周期不跨核。
- 所有热路径任务用 `spawn_local`，future 可以是 `!Send`；禁止 `tokio::spawn` 把 `Send` 的任务丢进多线程调度器。
- 不用 `#[tokio::main]`；不用 `Runtime::new()` 默认 multi-thread。

### 2.2 `!Send` 热路径状态

- 连接、HTTP 解析器、解压器、buffer 池、Arrow builders、批状态全部留在本核，类型上不实现 `Send`（`Rc`/`RefCell`/`Cell`/`LocalSet`）。
- 跨核只传**池化对象所有权**（slot id / pooled handle），不传 `Arc<Mutex<...>>` 包裹的热 buffer。
- 不可变的小元数据（配置快照、schema 版本、表名）可以 `Arc` 共享，但不得承载大 payload。

### 2.3 任务与取消

- 禁止每条消息/每个 span spawn 任务；连接拥有固定数量的请求任务，任务数有上限。
- 连接关闭 → 取消其子任务 → 归还 buffer → 减少计数；禁止 detached 任务永久等待 channel。
- 定时器/重试/退避有固定容量；禁止 timer 风暴。
- 每个核维护固定任务预算；超限时对入口施加背压，而不是继续 spawn。

### 2.4 关闭

- 收到 SIGTERM/CTRL-C：停止 accept → 每核排空有界队列（有截止时间）→ writer 提交已完成批次 → 退出。
- 关闭顺序与超时在 `pandion-server` 统一编排；单核不得自行无限等待。

## 3. 线程布局（数量固定）

| 线程类 | 标准画像（2 vCPU） | 运行时 | 职责 | 阻塞行为 |
|---|---:|---|---|---|
| Reactor | 2 | Tokio `current_thread` + `LocalSet` | 连接、HTTP/1 分帧、流式解压、路由、认证门面 | 非阻塞 |
| Parser | 0（内联）或按需固定 | 纯 CPU | OTLP/Datadog → canonical Arrow；受批大小上限约束 | 纯 CPU，有界 |
| Pipeline worker | 每信号 1（可合并） | 纯 CPU | processors、NestedBatch、fanout/ack | 纯 CPU，有界 |
| Storage writer | 1 | 专用 `std::thread` | Parquet 编码、临时文件、catalog 提交 | 阻塞 I/O |
| Object upload | 1 | 专用 `std::thread` | S3 multipart（有界并发） | 阻塞 I/O |
| Metadata | 1 | 专用 `std::thread` | Turso/`turso_core`、auth/settings/dashboard OLTP | 同步 DB |
| Query | 1 | 专用 `std::thread` | DuckDB/DuckLake 连接与查询 | 同步 DB |
| Maintenance | 1 | 专用 `std::thread` | retention、compaction、孤儿清理、备份 | 阻塞 I/O |

- 标准画像下线程总数约 7–9；所有线程启动时创建，运行期不创建线程。
- 阻塞线程使用有界 channel 与 reactor 通信；channel 容量按字节记账。
- 可选 CPU 亲和（`core_affinity`）先测量再启用；不要默认绑核导致 Windows/容器行为异常。
- 线程栈按需设置（如 2–4 MiB），避免 2 vCPU/1 GiB 环境下栈占用过大。

## 4. I/O 抽象与平台后端（A-IO1）

### 4.1 原则

- **io_uring 是设计目标，不是硬依赖**。传输层不得直接调用 epoll/io_uring/IOCP。
- 平台差异收敛在 `pandion-runtime`；`pandion-ingest` 只依赖抽象 trait。
- 同一套协议/解析/管线测试必须能在 `sim` 后端运行，无需真实网络。
- 平台支持级别与 Windows 注意事项见 [PLATFORMS.md](PLATFORMS.md)。

### 4.2 后端矩阵

| 后端 | 平台 | 机制 | 状态 |
|---|---|---|---|
| `native` | Linux | Tokio/mio（epoll） | v1 默认 |
| `native` | Windows | Tokio/mio（IOCP） | v1 默认 |
| `uring` | Linux | io_uring（独立驱动/线程） | 可选优化，v1 不阻塞 |
| `sim` | 所有 | 内存 duplex + 确定性调度 | v1 测试必需 |
| `wasi-http` | `wasm32-wasip2` | `wasi:http/incoming-handler`（`wstd`） | Tier 2 实验 |
| `wisp` | 浏览器 wasm | WebSocket 代理 TCP/UDP | Tier 2 实验 |

### 4.3 抽象形状（草案）

```rust
// pandion-runtime：只做 I/O 与调度原语，不含协议/业务。
pub trait Listener {
    type Conn: Connection;
    fn poll_accept(&mut self, cx: &mut Context<'_>) -> Poll<io::Result<Self::Conn>>;
}

pub trait Connection: AsyncRead + AsyncWrite {
    fn peer(&self) -> PeerInfo;
    fn set_limits(&mut self, limits: &ConnLimits) -> io::Result<()>;
}

pub trait RuntimeBuilder {
    fn build_core(&self, id: CoreId) -> io::Result<CoreHandle>;
}
```

- `native` 后端实现 `Listener`/`Connection`，底层 Tokio net；
- `sim` 后端实现同一 trait，测试可直接注入字节流、慢消费者、断连；
- wasm/wisp 若无法提供字节流语义，另设 `HttpRequestHandler` 适配层，不强行套 `Connection`。
- `pandion-runtime` 是**基础设施 crate**，不得依赖 `pandion-ingest`/`pandion-pipeline`/storage。

### 4.4 平台注意事项

- **Windows**：Tokio/mio 提供 socket IOCP；文件 I/O 不走异步，统一在专用线程用 `std::fs`；路径/换行/信号/控制台处理需 `cfg(windows)` 测试。
- **Linux**：io_uring 在容器/seccomp 下可能不可用；`native` 必须始终可用，`uring` 失败时回退或启动报错可配置。
- **wasm/wasip2**：Tokio 1.51 已支持 wasm32-wasip2 网络；但 DuckDB/Turso/DuckLake 不在 wasm 目标内，wasm 只承载 transport/ingest 子集或客户端。
- **Wisp**：浏览器无法直接开 TCP；Wisp 通过 WebSocket 代理多路 TCP/UDP，仅作为实验性边缘后端，不进入原生路径。

## 5. 通用内存与所有权规则

1. **池化**：每个核/每个阻塞线程有固定 slot 池；请求/批次从本核池借，结束整块 reset。
2. **原核归还**：池对象带 owner；跨核只移交所有权，处理完通过回收队列归还 owner；大对象不得在非 owner 线程 drop。
3. **预算**：所有队列/池/缓存先申请 `BudgetLedger` permit；无 permit 即背压。
4. **有界**：禁止 `unbounded_channel`、无界 `HashMap` 缓存、按请求创建线程、无界任务。
5. **流式**：查询结果/上传/解压都按块处理，禁止整体 `collect()` 或完整对象拼接。
6. **allocator**：mimalloc/jemalloc 是辅助层；核心证据是池化 + 原核归还 + 有界队列。

## 6. 禁止模式（review 必查）

- `#[tokio::main]`、`Builder::new_multi_thread()`、`worker_threads > 1`；
- `tokio::spawn` 承载热路径/大 payload；
- `spawn_blocking` 承载常驻 writer/query/upload；
- `block_in_place`；
- 在 reactor 中调用 DuckDB/Parquet/S3/Turso/大块解压；
- 用 `Arc<Mutex<Vec<u8>>>` 共享热 buffer；
- 无界 channel/队列/任务/timer；
- 在非 owner 线程 `drop` 池化大对象；
- 无条件 `io_uring`/epoll/Linux 专有调用泄漏到 `pandion-ingest`。

perf-lint/CI 应尽量以规则拦截上述模式；无法静态拦截的，在 code review checklist 与测试中断言。

## 7. 可观测与验证

- 指标：每核队列深度/字节、池使用/等待、任务数、连接数、拒绝数、线程数、allocator live vs RSS。
- 测试：
  - `sim` 后端跑协议/背压/断连/慢消费者；
  - Linux 与 Windows 各跑基础 e2e；
  - 2 vCPU/1 GiB 下 24h soak（MEM-01）；
  - 分配探针证明稳态热路径无未计数分配、无跨核大对象释放（MEM-02/MEM-03）。
