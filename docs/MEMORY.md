# 常量内存设计

- 状态：v1（2026-12-15，标准画像 2 vCPU / 1 GiB）
- 关联：[ARCH-TODO A-MEM1](../ARCH-TODO.md)、[RUNTIME.md](RUNTIME.md)、[ACCEPTANCE.md](ACCEPTANCE.md)

## 1. 定义

> **工作集内存 = 启动时按配置分配的固定池/队列/批缓冲 + 固定上限的查询内存，不随流量、消息数、并发或运行时长无界增长。**

严格“绝对不变”不现实（OS page cache、allocator、库内部缓存、查询排序/聚合会有波动），目标是：

- 所有可增长部分有**硬上限**；
- 稳态下热路径不调用全局分配器（或只做有界、可回收的小分配）；
- 超限行为明确：背压、拒绝（OTLP `RESOURCE_EXHAUSTED` / HTTP 429/503）或有界磁盘 spool；
- 通过长时间高压 soak 测试验证 RSS 稳定在预算附近。

**标准资源画像**：2 vCPU / 1 GiB RSS。所有默认值、soak 与基准以此为准；`small`（1 vCPU / 512 MiB）与 `dev`（不限，仅开发）为次要画像。

## 2. 为什么会长期涨（背景结论）

典型叠加因素：

1. Tokio multi-thread work-stealing：任务在 A 线程分配、被 B 线程执行/释放；
2. `Vec`/`Bytes`/`Arc` 最后引用在任意 worker 线程 drop；
3. glibc ptmalloc 多线程 arena 不把 free 页还给 OS，且跨 arena 释放形成碎片/空洞；
4. 未结构化任务泄漏：`JoinHandle` drop 仅 detach 不取消；无界 channel、全局缓存、基数爆炸的指标 series；
5. `spawn_blocking`/blocking 线程池按需增长、各自 arena。

**换 allocator（mimalloc/jemalloc）是辅助止损，不是根治；根治靠执行模型 + 有界设计 + 池化所有权。**

## 3. 强制规则

### 3.1 有界队列与字节账本

- 所有跨线程/跨阶段队列必须有界，容量按**字节数**记账（全局原子计数器或 `Semaphore` 表示可用字节），而不是只按消息条数。
- 单一全局预算，按阶段配额：ingest 请求 buffer、解析 builders、队列、batch 池、writer、S3 上传、查询、余量。
- 提供 `GlobalAlloc` 包装（或统计 allocator）统计 live bytes/峰值，暴露为内部指标；不得因监控本身无界增长。

### 3.2 固定池与热路径零分配

- 启动时预分配固定数量的 request/batch buffer slot；连接/请求从**本核池**借，批结束整块 reset 复用。
- 池对象跨线程移交时只传所有权（slot id / pooled buffer），处理完**归还到 owner 核的池**，不在消费者线程直接 `drop(Vec<String>)`。
- 热路径尽量避免 `String`/`Vec`/`Box<dyn ...>`/future boxing；解析直接写 pool 中的 Arrow builders；批内属性字符串做 interning，批结束释放。
- 批大小上限同时按字节与条数；Oversized 请求在 transport 层按 body limit 拒绝，单个巨大 batch 在 parser/pipeline 层按 scope/record 切分。

### 3.3 任务与线程

- 禁止每条消息/每个 span spawn 任务；使用固定数量长生命周期 worker。
- 用结构化并发（`TaskTracker`/`JoinSet` 或自定义）确保连接关闭/取消时任务被取消并释放；禁止 detached 任务永久等待 channel。
- 线程数固定：I/O reactor 每核固定、DuckDB/Parquet/S3 上传各自固定专用线程/线程池；禁止按请求创建线程或使用会无限增长的 blocking pool。
- 每核独立 runtime/事件循环（thread-per-core）；无 work-stealing（详见 `RUNTIME.md`）。
- Tokio 仅以每核 `current_thread` runtime + `LocalSet`/`LocalRuntime` 形式出现；热路径状态 `!Send`，从类型上阻止任务迁移。
- 禁止 `#[tokio::main]`、`new_multi_thread`、`worker_threads > 1`、`tokio::spawn` 承载热路径大对象。

### 3.4 同步阻塞工作

- Parquet 编码、S3 multipart、DuckDB 查询/写入全部在专用固定线程；通过有界 channel 传递池化 batch。
- 上传并发与 in-flight multipart 数固定；S3 上传分片大小/队列固定，不能把整个文件/整批数据缓存在内存。

### 3.5 状态与缓存上限

- 指标聚合的 series/label 基数必须有硬上限（分片 LRU、超限拒绝/降级或 spill），不允许无界 HashMap 随唯一 label 增长。
- 不做全局永久字符串/对象缓存；只做批内 interning 或有界 LRU。
- HTTP 连接 keep-alive、超时、最大 header/body、并发连接数均有上限。
- 定时器/重试/退避队列固定容量；查询结果分块流式输出，禁止一次性 `collect()` 全部结果。

### 3.6 查询内存

- DuckDB：设置 `memory_limit`、`threads`、`temp_directory` 允许 spill；查询并发用信号量限制；超时/客户端断开时取消。
- DataFusion（v1 不采用，若未来采用）：必须配置固定 memory pool（如 `FairSpillPool`/`GreedyMemoryPool` 等价物）+ DiskManager spill + 固定 target partitions；注意 DataFusion 当前依赖 Tokio 异步执行，需隔离/评估（见 `STORAGE.md`）。
- 结果序列化按批流式写出；避免中间 JSON 字符串整体分配，可用 `serde_json`/`simd-json` 流式写。

### 3.7 分配器（辅助层）

- 全局 allocator 建议 `mimalloc` 或 `tikv-jemallocator`，并调低回收延迟（如 jemalloc `dirty_decay_ms:0` / `muzzy_decay_ms:0`，mimalloc purge delay），避免 glibc arena 滞留。
- 可配合 glibc 应急参数（若不换 allocator）：`MALLOC_ARENA_MAX=2`、`mallopt(M_MMAP_THRESHOLD/M_TRIM_THRESHOLD)`、定期 `malloc_trim(0)`；这些只是止损且效果依 glibc 版本，不是设计依赖。
- 关键仍是：**池化 + 原核归还 + 有界队列**，不能只靠换 allocator。

## 4. 预算表（标准画像：2 vCPU / 1 GiB）

`BudgetLedger` 管理 768 MiB，预留 256 MiB 给非账本开销（线程栈、allocator 保留、库内部、OS 页表等）：

| 阶段 | 预算（MiB） | 说明 |
|---|---:|---|
| Ingest 请求/连接 buffer | 64 | 固定连接上限 × 每连接读写 buffer 上限 |
| 解析/Arrow builders | 128 | 每核/每批固定 slot |
| 跨阶段队列 | 96 | 按字节 semaphore |
| Pipeline processors | 64 | 批内处理、聚合有界基数 |
| Parquet writer + 上传 staging | 96 | 固定 row group / multipart part buffer |
| DuckDB 查询 | 256 + temp spill | `memory_limit` 硬限制 |
| Metadata/Turso | 16 | 单写者、小事务 |
| Runtime/库/余量（账本内） | 48 | 小结构、配置快照、指标 |
| **账本合计** | **768** | |
| 非账本预留 | 256 | 线程栈、allocator、OS/lib |
| **总画像** | **1024** | RSS 目标 ≤ 1 GiB × 1.10（MEM-01） |

`small` 画像（1 vCPU / 512 MiB）按比例缩减：查询 128 MiB、解析 64 MiB、队列 48 MiB、writer 48 MiB、ingest 32 MiB、pipeline 32 MiB、metadata 8 MiB、账本内余量 24 MiB，合计 384 MiB + 非账本 128 MiB。

实际预算应以压测和部署 RAM 配置为准；总 budget 通过配置暴露，但必须有上限校验。任何预算调整都要记录在 ARCH-TODO 并跑 MEM-01/MEM-04。

## 5. 可观测与验证

- 指标：各阶段队列字节/深度、池使用/等待、拒绝计数、解析批大小分布、DuckDB 内存、allocator live bytes 与 RSS、线程数、任务数（若用 Tokio）。
- 堆诊断：`mallinfo2` / `malloc_info(0, stderr)` 区分 live vs retained；长跑对比 RSS 与 live。
- 测试：
  - 24h+ 持续高压 + 突发流量 + 慢消费者/慢 S3/慢查询，验证 RSS plateau 在预算内；
  - 拒绝路径（429/RESOURCE_EXHAUSTED）与恢复；
  - 内存泄漏回归：任务数、队列字节、池 slot 全部归位；
  - 解析器 fuzz/超大 payload/畸形输入。
