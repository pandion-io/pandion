# 运行时与线程模型

## 1. 约束与背景

- 观测到的长期 RSS 不回落：Tokio multi-thread work-stealing + 跨线程释放 + glibc ptmalloc arena 不还页叠加。
- 结论：默认**不使用 Tokio multi-thread work-stealing**；设计目标为 thread-per-core、共享无关、任务不迁移、所有内存在 owner 线程释放/入池。
- 是否彻底不用 Tokio（连 `current_thread`/Tokio 依赖都不用）仍是一个待拍板项，见 `OPEN_QUESTIONS.md`。本文档记录两条路线的设计要求。

## 2. 首选路线：无 Tokio / thread-per-core

### A. 同步状态机 + epoll（`mio`）+ std 线程

- 推荐给“极致常量内存”：每个核一个 OS 线程/一个 epoll；无 future、无 boxed task、无 work-stealing。
- 连接、HTTP/1 解析状态机、buffer 全部固定在核内；跨核只通过固定容量 ring/channel 传池化 batch。
- `mio` 仅提供事件通知，不提供异步执行器/task 分配。
- 代价：HTTP/1 服务端、定时器、连接管理等需要自己实现（可控范围：HTTP/1.1 keep-alive、chunked、限流、超时）。

### B. `compio`（io_uring，thread-per-core）

- 无 Tokio 的异步运行时：io_uring 驱动、每核独立 executor、无 work-stealing；Apache Iggy 2026 迁移评估后采用 compio（此前评估 monoio/glommio）。
- 注意：
  - compio 每个 I/O 请求会 box 分配（需要池化/mimalloc 抑制分配开销）；
  - 容器/沙箱可能因 seccomp 禁止 `io_uring`；要求有 epoll 回退或部署环境确认；
  - HTTP/OTLP/对象存储生态远少于 Tokio，需要更多自研或适配。
- 其他无 Tokio thread-per-core 选项：`monoio`（维护偏慢，有 epoll/kqueue 回退）、`glommio`（社区 fork，Linux io_uring）、`nuclei` / `giong`（较新，需评估成熟度）。

## 3. 回退路线：保留 Tokio 但禁止 work-stealing

如果最终必须复用 Tokio 生态（HTTP/tonic/reqwest 等），只允许：

- **每核一个独立 `current_thread` runtime**（N 个 OS 线程各自 `Builder::new_current_thread().enable_all().build()`，`rt.block_on(...)` 驱动）。
- 需要 `!Send` 状态用 `LocalSet` + `spawn_local`，或使用 Tokio `LocalRuntime`（`Builder::build_local(LocalOptions)`）。
- 任务不迁移：连接/批处理状态留在本核；不要使用 `#[tokio::main]` 默认 multi-thread runtime，不要 `worker_threads` 多 worker。
- 重同步工作（DuckDB、Parquet 编码、S3 上传、gzip/zstd 大块解压）放固定专用 `std::thread`，不使用 `spawn_blocking` 常驻任务，不调用 `block_in_place`。
- 若无法满足，明确记录与 `MEMORY.md` 冲突。

**先例/参考实现：**

- Pingora（Cloudflare，`pingora-runtime`）：`Runtime::new_no_steal(threads, name)` / `work_stealing: false`，底层多个 `current_thread` Tokio runtime；offload 用固定 current-thread runtime 池。注意 Pingora 是代理框架（HTTP/1/2、gRPC/WS 代理、LB、缓存、TLS、优雅升级），不是 collector；其 runtime 思路/`pingora-runtime` 可参考或复用，但仍是基于 Tokio。
- Actix Web / actix-server / actix-rt：每个 worker 一个单线程 Tokio runtime（`new_current_thread` + `LocalSet`，新版 worker 用 `LocalRuntime`）；`!Send`、无 work-stealing；代价是负载不均时空闲核不帮忙。
- Tokio 官方：`current_thread` + `LocalSet` / `LocalRuntime`。
- 小型示例：`thread-per-core` crate（core_affinity + 每核 current_thread runtime）。

## 4. 通用规则（两条路线都适用）

1. **线程布局**：N 个固定 I/O reactor/核线程 + 固定 writer 线程（Parquet/catalog）+ 固定上传线程/S3 + 固定查询线程（DuckDB）+ 元数据/认证访问。线程总数固定，不按请求创建。
2. **连接分配**：每核 `bind` + `SO_REUSEPORT`，或 acceptor 按连接分派到固定核的队列；连接/请求状态不跨核。
3. **负载不均**：thread-per-core 无 stealing 的代价；需要按连接/hash 均匀分布或预留溢出策略（可观测每核队列深度；不要用 steal 补救）。
4. **内存所有权**：每核固定池；跨核只移交池 slot 所有权；消费者处理完归还 owner 核（不能跨线程 drop 非池化大对象）。若无法回原核，由接收核接管并明确预算。
5. **阻塞/CPU 工作**：绝不放在单线程 reactor；用固定专用线程 + 有界 channel。
6. **避免运行时隐式分配**：不使用无界任务、定时器风暴、每消息 `String`/`Box`；Tokio 路线使用 `TaskTracker`/`JoinSet` 等确保取消与回收。
7. **监控**：每核队列深度/池等待、线程数、任务数（若有）、allocator live vs RSS；soak 测试验证。
8. **ABI/部署**：CPU 亲和（`core_affinity`/`sched_setaffinity`）可选，先测量再启用；io_uring 在 Lambda/gVisor/seccomp 环境可能不可用，需要回退或避免依赖。
