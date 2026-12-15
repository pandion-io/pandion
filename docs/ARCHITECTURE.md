# 系统架构

- 状态：v0 设计基线（2026-12-15）
- 上级目标：[GOAL.md](../GOAL.md)；验收：[ACCEPTANCE.md](ACCEPTANCE.md)；任务：[TODO.md](../TODO.md) / [ARCH-TODO.md](../ARCH-TODO.md)
- 命名：项目名 **Pandion**（鹗/鱼鹰，*Pandion haliaetus*）；组织 `pandion-io`。

---

## 1. 范围

Pandion 是 `duckparq` 的 Rust 重写：一个面向个人开发者和小部署的可观测性平台。它接收 OTLP 与 Datadog 遥测，经过有界流水线写入 Parquet + DuckLake catalog（本地或 S3 兼容存储），并提供 REST API、Web 仪表盘与只读 MCP 访问。

本文描述**模块划分、职责、接口、运行时/线程模型、内存与数据流**。性能/内存数字与验收方法在 `ACCEPTANCE.md`；具体任务在 `TODO.md`。

### 非目标

- 通用 OTel Collector 或分布式数据湖/数据库。
- 跨机消息总线（Zenoh 等）默认不引入。
- 多租户大规模集群、强一致跨区域复制。

---

## 2. 系统上下文

```
外部发送方                         Pandion 进程                         外部依赖
─────────────────              ────────────────────────              ─────────────────
OTLP SDK / Collector  ──HTTP──▶  ingest → parse → pipeline → storage ──▶ 本地磁盘 / S3 兼容
Datadog Agent         ──HTTP──▶         │                              ──▶  Turso（元数据文件）
Web UI / REST 客户端  ──HTTP──▶  server（REST/UI）─▶ gateway ──▶ query ──▶  DuckDB + DuckLake
MCP 客户端            ──stdio─▶  pandion-mcp ──HTTP──▶ REST
管理员/Agent           ──HTTP──▶  auth / settings / dashboards
```

信任边界：

- 所有 HTTP 入口必须认证（ingest key `dpq_`、agent key `dpqa_`、管理员 session）。
- MCP 只通过 REST 访问，以 bearer token 重新进入 REST 鉴权；不直接接触存储。
- SQL 只通过 `pandion-gateway`（`dendro-parse`）进入数据库；任何引擎连接不暴露给上层。
- 文件/S3/路径访问只由配置和受控代码决定，不接受客户端任意路径。

---

## 3. 质量属性（架构驱动力）

| 属性 | 要求 | 架构手段 |
|---|---|---|
| 常量内存 | 工作集有硬上限；稳态热路径零/低分配 | 字节预算、固定池、有界队列、背压、批处理 reset（§9） |
| 低延迟/高吞吐 | ingest 不因存储/查询阻塞；单核有效 | thread-per-core、专用 writer/query 线程、列式一次解析 |
| 可预测调度 | 无 work-stealing、无跨线程释放、无阻塞混入 | 每核独立事件循环、池对象原核归还、固定阻塞线程（§5） |
| 正确性 | OTLP/Datadog 语义、REST 契约、DuckLake 兼容 | 解析分离、canonical schema、差分测试、fuzz |
| 可维护性 | 单 Cargo workspace、submodule crate、清晰边界 | §6 crate 地图、依赖规则、perf-lint |
| 安全 | 最小权限、输入上限、SQL 策略 | 双密钥模型、gateway 策略、body/time/row 上限 |
| 可观测/可验证 | 自身指标、可复现验收 | `ACCEPTANCE.md`、分配探针、soak、基准棘轮 |

---

## 4. 进程与部署形态

### 4.1 进程

| 进程 | 职责 | 是否必需 |
|---|---|---|
| `pandion-server` | 全部服务端：ingest、pipeline、storage、query、REST、UI | 是 |
| `pandion-mcp` | stdio MCP 代理，经 REST 访问实例 | 可选（agent 客户端本地） |

默认**单进程**：ingest、存储、查询在同一进程内以固定线程和字节预算隔离；不引入外部 IPC 库。若未来需要崩溃隔离/独立扩缩，再按 `IPC.md` 评估 UDS / iceoryx2（多进程时）。

### 4.2 部署

- 单二进制（可含嵌入静态 UI）或容器；本地盘或 S3 兼容对象存储。Linux x86_64 与 Windows x86_64 为 Tier 1；wasm/wisp 仅实验性 transport。
- 元数据（用户、会话、key 哈希、设置、仪表盘、服务标签）存本地 Turso 数据库文件。
- 不需要外部数据库/消息队列；OTel Collector 不再是必需组件（可选地作为兼容前端）。

---

## 5. 运行时与线程模型

### 5.1 原则

- **运行时：Tokio 每核独立 `current_thread` runtime + `LocalSet`/`LocalRuntime`**（A-RT1 决策 C）。禁止 multi-thread work-stealing，禁止任务在核间迁移。
- 每核固定线程，各自拥有 runtime、任务队列、buffer 池；跨核只传固定大小池化对象的所有权。
- 热路径状态 `!Send`；连接/请求/批次不跨核。
- 不调用 `block_in_place`，不用 `spawn_blocking` 承载常驻工作。
- 阻塞/同步工作（Parquet、S3、Turso、DuckDB）一律在**专用固定线程**，通过有界 channel 通信。
- **I/O 后端可插拔**：io_uring 是设计目标但不是硬依赖；Linux/Windows/wasm/sim 通过 `pandion-runtime` 的抽象接入（§5.5）。

### 5.2 线程类别（数量固定，可配置上限）

| 线程类 | 默认数量 | 运行时 | 拥有/职责 | 阻塞行为 |
|---|---:|---|---|---|
| Reactor（ingest + REST I/O） | 每核 1（标准 2） | Tokio `current_thread` + `LocalSet` | 连接、HTTP/1 分帧、流式解压、路由、认证门面；把解析/查询请求投递给对应阶段 | 非阻塞 |
| Parser | 0（内联）或每信号 1 | 同上/纯 CPU | OTLP/Datadog → canonical Arrow（见 §8）；内联时受批大小硬上限约束 | 纯 CPU，有界 |
| Pipeline worker | 每信号 1 | 纯 CPU | processors、NestedBatch、fanout/ack | 纯 CPU，有界 |
| Storage writer | 1 | 专用 std 线程 | Parquet 编码、临时文件、catalog 提交 | 阻塞 I/O |
| Object upload | 1–2 | 专用 std 线程 | S3 multipart（有界并发） | 阻塞 I/O |
| Metadata | 1 | 专用 std 线程 | Turso 连接、auth/settings/dashboard OLTP 查询 | 同步 DB |
| Query | 1–2 | 专用 std 线程 | DuckDB/DuckLake 连接与查询 | 同步 DB |
| Maintenance | 1 | 专用 std 线程 | retention、compaction、孤儿文件清理、catalog 备份 | 阻塞 I/O |

- 所有线程在启动时创建并绑定（可选 `sched_setaffinity`），运行期不创建线程。
- 每线程有自己的固定池和预算配额；禁止线程间共享可变 buffer。
- 线程间通道：固定容量 SPSC/MPSC 环形队列，槽位在启动时分配；队列按字节记账。

### 5.3 所有权与释放

- 池对象（request/batch slot）带 owner id；消费者处理完必须归还 owner 池（通过回收入口），不得在消费者线程直接 `drop` 非池化的大对象。
- 跨线程消息只传池化句柄/所有权；`Arc` 只用于不可变的小元数据，不用于大 payload 的生命周期。
- 禁止 detached 任务；使用结构化并发（连接拥有其请求任务；关闭连接即取消）。

### 5.4 运行时决策（A-RT1）

**已选 C：Tokio 每核 `current_thread` runtime + `LocalSet`/`LocalRuntime`。**

- 理由：复用成熟 HTTP/TLS/timer 生态；`!Send` 热路径状态从类型上阻止任务迁移；Windows IOCP 由 Tokio/mio 覆盖；`LocalRuntime` 已稳定。
- 硬约束：禁止 `#[tokio::main]`/`new_multi_thread`/`worker_threads > 1`；热路径用 `spawn_local`；阻塞工作走固定 `std::thread`。
- 验证：M1 原型在 2 vCPU/1 GiB 下跑 24h soak，分配探针证明稳态无跨核大对象释放。

### 5.5 I/O 抽象（A-IO1）

- `pandion-runtime` 暴露 `Listener`/`Connection`/`RuntimeBuilder` 等小 trait；`pandion-ingest` 不直接依赖 epoll/io_uring/IOCP。
- 后端：
  - `native`：Linux epoll、Windows IOCP（Tokio/mio），v1 默认；
  - `uring`：Linux io_uring，可选优化，不阻塞 v1；
  - `sim`：内存通道 + 确定性调度，测试必需；
  - `wasi-http`/`wisp`：wasm transport 实验后端，不覆盖 DuckDB/Turso 查询引擎。
- 平台差异只允许出现在 `pandion-runtime`；协议/管线测试必须能在 `sim` 上运行。

---

## 6. Crate 架构

每个 crate 是独立仓库（`pandion-io/<name>`）并由根仓库以 submodule 固定。

```
pandion-core
 ├── pandion-runtime（每核 Tokio、I/O 后端、固定线程原语）
 ├── pandion-parse-otlp
 ├── pandion-parse-datadog
 ├── pandion-pipeline
 ├── pandion-storage ── pandion-query ── pandion-gateway
 ├── pandion-ingest（依赖 pandion-runtime）
 ├── pandion-mcp
 └── pandion-server（组合根，依赖以上全部）
```

**依赖规则**

- `pandion-core` 不依赖其他 pandion crate、协议库、运行时、网络或存储。
- `pandion-runtime` 只依赖 Tokio/平台库与 `pandion-core` 的最小类型；不依赖 ingest/pipeline/storage/query。
- `pandion-parse-*` 只依赖 `pandion-core` 与纯解析库；协议类型不得越界。
- `pandion-gateway` 依赖 `pandion-query`（OLAP）与 Turso（OLTP），不依赖 ingest/pipeline。
- `pandion-mcp` 不依赖 storage/ingest/query 内部，只经 REST。
- 依赖图无环；跨层通过 `pandion-core` 的 trait/类型或显式参数。

### 6.1 `pandion-core`

**职责**：协议无关契约。
- `Signal`、资源/scope/记录标识、canonical Arrow schema（v1）与版本常量。
- `ByteBudget`/预算账本原语、池句柄 trait、错误分类（parse/limit/internal/auth）。
- 不包含：具体协议、I/O、数据库、运行时。

**接口**：`Signal`、`CanonicalBatch`、`BatchMeta`、`BudgetLedger`、`PoolSlot`、`PandionError`。

### 6.1.1 `pandion-runtime`

**职责**：每核运行时与 I/O 基础设施。
- 构造 Tokio `current_thread` runtime + `LocalSet`/`LocalRuntime`；固定线程注册/关闭。
- `Listener`/`Connection`/`RuntimeBuilder` trait；`native`（epoll/IOCP）、`sim`、可选 `uring`、实验性 wasm/wisp 后端。
- 有界 channel / 回收队列 / 池化原语（与 `pandion-core` 的预算类型配合）。
- 不包含：OTLP/Datadog 协议、SQL、存储、查询、业务配置。

**接口**：`CoreId`、`CoreHandle`、`RuntimeBuilder`、`Listener`、`Connection`、`TransportKind`。

### 6.2 `pandion-parse-otlp`

**职责**：纯同步、有界 OTLP protobuf/JSON → canonical Arrow batch。
- 使用 `prost` 生成 OTLP 消息类型（仅消息，不引入 tonic transport）。
- 单请求可含多个 Resource/Scope；按 `max_batch_bytes/records` 拆分。
- 无 I/O、无 runtime、无配置/存储；错误带 offset/原因，不 panic。

**非目标**：HTTP/gRPC、认证、压缩、存储。

### 6.3 `pandion-parse-datadog`

**职责**：纯同步 Datadog HTTP payload（JSON/MsgPack，traces/metrics/logs）→ canonical Arrow。
- Datadog wire 类型只在本 crate 内；不依赖 ingest/storage。

### 6.4 `pandion-ingest`

**职责**：HTTP/1 transport 与入口策略。
- 通过 `pandion-runtime` 的 `Listener`/`Connection` 接收连接（不直接依赖 epoll/io_uring/IOCP）。
- 监听、连接上限、HTTP/1 解析（`httparse`）、keep-alive、超时。
- 路由：`/v1/{traces,metrics,logs}`、Datadog 路径；Content-Type 选择 parser。
- 认证门面（调用 `pandion-server` 注入的 `Authenticator` trait）。
- 流式解压（gzip/zstd）与解压后字节上限；请求体/头/连接数上限。
- 调用 parser，把 canonical batch 投入 pipeline。
- gRPC（4317）v1 明确不支持；未来以独立监听器/runtime 隔离（ARCH-TODO A-OTLP2）。

### 6.5 `pandion-pipeline`

**职责**：有界、按字节记账的处理流水线。
- 固定容量队列、字节预算、背压。
- 每信号 worker、`NestedBatch` 按 record/字节切分。
- processors：批内属性 interning、过滤、指标聚合（有界基数）、服务标签提取。
- fanout 到多个出口（storage、可选 debug/forwarder）与引用计数 ACK。

### 6.6 `pandion-storage`

**职责**：持久化数据面。
- Arrow → Parquet 流式编码（固定 row group/buffer）。
- 日分区布局；本地写或 S3 multipart 上传（有界并发）。
- DuckLake catalog 提交（单线程、单事务）；retention/compaction 的存储原语。
- 不负责查询与 SQL 分类。

### 6.7 `pandion-query`

**职责**：分析查询引擎适配。
- DuckDB + DuckLake（初期）连接与查询执行；`memory_limit`、固定 `threads`、`temp_directory` spill。
- 查询并发信号量、超时、取消；结果按批流式返回。
- 对上层暴露受限的 `AnalyticsSession` trait，不暴露任意引擎句柄。

### 6.8 `pandion-gateway`

**职责**：数据访问层与 SQL 网关（详见 §11）。
- 用 `dendro-parse` 解析 SQL；分类 OLTP/OLAP；给出建议与理由。
- 路由：Turso（OLTP）或 `pandion-query`（OLAP）；交叉/危险语句拒绝。
- 策略：只读限制、允许表/函数、时间/行数上限、方言处理。
- 唯一可以同时接触两类数据库的 crate；上层不得绕过它直接执行 SQL。

### 6.9 `pandion-server`

**职责**：组合根与用户面。
- 装配配置、预算、线程、各阶段、依赖注入。
- REST API（traces/metrics/logs/services/tags/stats/query/dashboards/settings/auth/health）。
- 认证/授权、session、API key 生命周期、运行时设置（存 DB）。
- 静态 Web UI；生命周期、信号、优雅关闭。
- 不实现具体解析/存储/查询细节。

### 6.10 `pandion-mcp`

**职责**：只读 MCP stdio 代理。
- 经 REST + agent key 访问；工具列表与 duckparq MCP 契约对齐。
- 不依赖 storage/ingest/query 内部。

---

## 7. 数据流

### 7.1 写入路径

```
1. Reactor：accept → 读 header → 路由 → 认证 → 读 body（流式解压，有界）
2. Parser：OTLP/Datadog bytes → canonical Arrow RecordBatch（池化 builders）
3. Pipeline：字节预算入队 → processors → NestedBatch（按时间/条数/字节）
4. Storage：Parquet 编码（writer 线程）→ S3/本地（upload 线程）→ catalog commit（writer）
5. ACK：提交成功 → 引用计数归零 → 向入口确认（或背压）
```

- 超载：入口返回 OTLP `RESOURCE_EXHAUSTED` / HTTP 429/503，或写入固定大小磁盘 spool（若启用）。
- 至少一次语义：客户端可重试；幂等性不承诺（与基线一致）。

### 7.2 查询路径

```
1. Reactor：REST 请求 → 认证/授权
2. Gateway：dendro-parse 解析 → 分类（OLTP/OLAP/Mixed/Reject）→ 策略检查
3. OLTP：投递 metadata 线程（Turso）
   OLAP：投递 query 线程池（DuckDB/DuckLake）
4. 结果按批（有界）回流 reactor → 流式写响应；客户端断开则取消
```

### 7.3 MCP 路径

`pandion-mcp`（stdio JSON-RPC）→ HTTP REST（bearer agent key）→ 与 7.2 相同。

---

## 8. Canonical 数据模型

- 每个信号一个 Arrow schema（v1）：`resource` 属性、scope、时间戳（纳秒 UTC）、记录字段、属性列（键值结构）。
- 所有 parser 输出同一 canonical schema；pipeline/storage/query 只认 canonical 类型。
- schema 版本常量在 `pandion-core`；任何字段变更必须 bump 版本、更新迁移说明与兼容测试。
- 时间统一 UTC 纳秒；缺省/非法值有明确策略（丢弃并计数，或 clamp）。
- 属性编码必须支持字符串/整数/浮点/布尔/数组/KV list；基数治理在 pipeline，不在 parser 无界展开。
- OTLP 原始字节的 opaque 转发路径（若需要）独立于 canonical 路径，明确标注不解析。

---

## 9. 内存架构

### 9.1 预算

- 全局 `BudgetLedger`：启动时按配置总额度划分到 `ingest`、`parse`、`queues`、`pipeline`、`writer`、`upload`、`query`、`metadata`、`misc`。
- 任何可增长结构必须先申请预算（RAII permit），释放时归还；泄漏在测试中可检测。
- 配置总额度有上限校验；不允许“自适应无限增长”。

### 9.2 固定池

- 每线程固定数量 slot（request buffer、Arrow builder、batch、response chunk）。
- slot 大小固定（最大请求/批大小）；小消息复用同一 slot，不按实际大小分裂新池。
- 批结束整体 reset（builder/arena），不逐对象释放；池耗尽即背压。

### 9.3 有界结构与热路径

- 无 `unbounded_channel`；所有队列固定容量 + 字节记账。
- 热路径避免 `String`/`Vec`/`Box<dyn Trait>`/future boxing；perf-lint 与分配探针强制。
- 指标 series/label 基数有硬上限；缓存只用有界 LRU；全局永久缓存禁止。
- 响应结果分块流式，禁止一次性 `collect()`。

### 9.4 分配器

- 建议 `mimalloc` 或 `tikv-jemallocator`（辅助）；调低回收延迟。
- 不依赖 allocator 解决无界/碎片；核心证据是池化 + 原核归还 + 有界队列。
- 应急 glibc 参数（`MALLOC_ARENA_MAX`、`mallopt`、`malloc_trim`）只在文档中作为止损，不作为设计依赖。

---

## 10. 背压与过载

- 队列水位 → pipeline 拒绝新数据；入口按信号返回 `RESOURCE_EXHAUSTED`（gRPC）或 429/503（HTTP）。
- 存储/上传慢 → batch 池耗尽 → pipeline 停止 → 入口背压；不得堆积无界 batch。
- 查询并发满 → 排队有超时，或返回 503；绝不无界排队。
- 可选磁盘 spool：固定大小、环形、fsync 策略明确；spool 满同样拒绝/丢弃并计数。
- 过载指标（拒绝数、队列深度、池等待时间）必须可观测；测试覆盖过载与恢复。

---

## 11. 数据访问网关（SQL Gateway）

### 11.1 目标

- 所有 SQL（元数据与遥测）只经 `pandion-gateway`；它能**给出分类建议**：走 OLTP 还是 OLAP。
- 解析器：`dendro-parse`（`vendor/dendro-parse`，自有库，仍在建设；当前支持 pg/mysql/sqlite 文法，DuckDB 文法需上游补齐）。
- OLTP：Turso（SQLite 兼容的嵌入式数据库，元数据/认证/设置/仪表盘）。
- OLAP：DuckDB/DuckLake（遥测查询）。

### 11.2 接口

```rust
pub enum Workload { Oltp, Olap, Mixed, Unknown }
pub enum Route { Oltp, Olap, Reject }

pub struct Classification {
    pub workload: Workload,
    pub route: Route,
    pub confidence: u8,          // 0-100
    pub reasons: Vec<&'static str>,
    pub warnings: Vec<&'static str>,
}

pub trait Gateway {
    fn classify(&self, sql: &str, dialect: Dialect, ctx: &CallContext)
        -> Result<Classification, GatewayError>;
    fn execute(&self, sql: &str, params: Params, ctx: &CallContext)
        -> Result<RowStream, GatewayError>;
}
```

REST 可暴露 `POST /api/v1/query/classify`（只读、仅认证用户/agent）返回分类建议；执行路径内部复用同一分类器。

### 11.3 分类规则（初版）

**语句类型**
- `SELECT` / `WITH` / `EXPLAIN` / `SHOW` / `DESCRIBE` / `PRAGMA`（只读子集）→ 可执行。
- `INSERT/UPDATE/DELETE/CREATE/DROP/ALTER/ATTACH/DETACH/COPY/INSTALL/LOAD/PRAGMA`（写入/管理）→ 仅 OLTP 且需管理员/服务内部上下文；agent key 一律拒绝。
- 多语句、空语句、注释后隐藏语句 → 拒绝。

**目标表**
- 元数据表（`users`、`sessions`、`api_keys`、`app_settings`、`dashboards`、`widgets`、`service_tags` 等）→ OLTP。
- 遥测表/视图（spans、metrics、logs、DuckLake/Parquet 函数）→ OLAP。
- 同时引用两类表 → `Mixed`，默认拒绝，返回建议：“拆分为元数据查询 + 遥测查询”。

**形状特征**
- OLTP：主键/唯一键点查、小 `IN`、小 `LIMIT`、单行事务、短 `ORDER BY`。
- OLAP：时间范围扫描、聚合/`GROUP BY`/窗口/分位数、排序、大 `LIMIT`、`read_parquet`/`ducklake` 函数、跨大量行的 JOIN。
- 置信度：命中明确表类 + 形状 → 高；仅形状 → 中；未知表/动态 SQL → 低，返回建议而非猜测。

**策略**
- OLAP 只允许只读语句；禁止 `ATTACH`、`INSTALL`、`LOAD`、`COPY`、文件/URL 函数（除非 allowlist）。
- 行数、时间范围、超时、返回字节上限由调用上下文决定；agent key 更严格。
- 参数化：OLTP 写操作只用参数绑定，不拼接 SQL。
- 方言：元数据侧 SQLite/Turso 方言；分析侧 DuckDB 方言。dendro-parse 不能解析的语句 → 拒绝并给出原因，不尝试“猜着执行”。

### 11.4 交叉查询

不允许跨库 JOIN。若业务需要“元数据 + 遥测”组合：
1. 先在小结果集上查元数据（OLTP），
2. 把结果作为参数/过滤条件传给 OLAP 查询，
3. 由服务端编排（有界、可取消），而不是让用户写跨库 SQL。

### 11.5 与 Turso 的关系

- Turso 是 SQLite 兼容的嵌入式引擎；但 v1 不迁移旧 SQLite 文件，元数据 schema 为 Pandion 原生（A-COMPAT2）。
- `turso` 高层 crate 当前依赖 Tokio（异步 API）；`turso_core` 本身不依赖 Tokio（基于 `polling`，可选 io_uring）。接入方式：
  - **仅使用 `turso_core` + 薄适配层**，运行在固定 metadata 线程；
  - 不使用 `turso` 高层异步 API，避免其 Tokio 依赖进入 reactor。
- 版本固定、SQL 兼容性测试、schema 升级脚本与备份策略必须随实现落地。

---

## 12. 分析存储

- Parquet 日分区（`year(ts)/month(ts)/day(ts)`），DuckLake zero-LIST：查询靠 catalog 元数据剪枝，不做 S3 LIST。
- 写入顺序：Parquet → 上传成功 → catalog 单线程提交；失败重试有界；孤儿文件由 maintenance 清理。
- retention/compaction/备份：每日维护线程，逐分区/逐文件处理，内存有界。
- 查询：DuckDB `memory_limit` + `temp_directory` spill + 固定并发 + 超时取消 + 流式结果；大排序/聚合可 spill 或拒绝。
- 引擎隔离：`pandion-query` 暴露受限 trait；若未来换纯 Rust 引擎（如自研/Arrow 原生）不影响 gateway 以上接口。

---

## 13. API、Web 与 MCP

- REST（保留 duckparq 契约）：`/api/v1/{traces,logs,metrics,services,tags,stats,query,dashboards,settings,auth,health}` 等；详见 `../duckparq/docs/*.md`。
- Web UI：React + TypeScript + Vite + Tailwind + uPlot；静态资源由 server 提供/嵌入。图表传列式数组并清理实例。
- MCP：只读工具集（状态、服务、标签、指标发现、查询、日志/ trace 搜索、trace 详情），结构化错误信封；`pandion-mcp` stdio 二进制经 REST。
- API 边界统一：所有输入有大小/数量/时间范围上限；错误不泄露内部 SQL/路径；响应可流式。

---

## 14. 认证与安全

- 单管理员；密码 Argon2id 加盐哈希；session 有 TTL，可热配置。
- API key 只在 Turso 中存哈希与元数据；环境变量不承载 key（Collector 出站凭据除外）。
- ingest key（`dpq_`）只写；agent key（`dpqa_`）只读（GET 查询路由 + `POST /api/v1/query`）；管理员 session 全权限。
- `/mcp` 仅 bearer，并以调用者凭据重新进入 REST 鉴权。
- 输入上限：header/body/解压后大小、连接数、SQL 长度/复杂度、查询时间/行数。
- SQL 注入面：SQL 只经 gateway；参数绑定；网关拒绝多语句/危险函数/越权表。
- 文件/S3 凭据只来自配置；日志不打 secret。
- 依赖审计：`cargo deny`（license/advisory）与 submodule 版本锁定。

---

## 15. 配置与运行时设置

- 环境变量只放基础设施：监听地址、S3 endpoint/bucket/region、路径、CORS、日志级别等。
- 运行时可调项存 Turso 的 `app_settings`（flush/buffer、retention、compaction、session TTL、UI 刷新、live-tail 间隔），热更新通过 watch/原子快照分发；各阶段读取本地快照，不共享锁。
- 配置优先级：CLI/env（基础设施） < DB settings（运行策略） < 单次请求参数（在允许范围内）。
- 所有设置项有类型、默认值、范围校验与变更审计。

---

## 16. 自身可观测性

- 内部指标：各阶段队列深度/字节、池使用/等待、拒绝数、解析批大小分布、writer/upload 延迟、查询并发/内存、Turso 查询延迟、gateway 分类分布（OLTP/OLAP/Reject）、perf-lint/分配探针基线。
- 输出：OTLP/HTTP（有界、可关闭）或本地日志；禁止自我遥测导致无界递归/放大。
- 日志：结构化、级别可控、请求关联 id；不得在热路径格式化大对象。
- 健康检查：`/api/v1/health`（liveness/readiness），区分“进程活着”和“存储/查询可用”。

---

## 17. 失败模式与恢复

| 失败 | 行为 |
|---|---|
| 客户端发送过快 | 背压/429；有界 spool（若启用）；指标计数 |
| S3/网络故障 | 上传重试有界；池耗尽后背压；不无限增长内存；spool 满则拒绝 |
| 磁盘满 | 写入失败 → 背压/拒绝；维护清理；不崩溃 |
| DuckDB OOM/超时 | 查询失败并返回明确错误；取消；不影响 ingest |
| Turso 锁/错误 | OLTP 请求失败/重试有界；auth 失败关闭（fail closed） |
| 进程崩溃 | Parquet 已上传但未提交 → 孤儿文件由维护清理；已提交数据一致；客户端重试（至少一次） |
| 慢消费者/慢查询 | 有界队列 + 超时 + 取消；不拖垮其他连接 |
| 解析器畸形输入 | 返回类型化错误，不 panic；fuzz 保障 |

---

## 18. 兼容与版本

- **v1 不兼容旧 `duckparq` 的数据/catalog/元数据，不提供迁移工具**；Go 版仅作为差分 oracle 与性能基线（A-COMPAT1/A-COMPAT2 已收口）。
- REST 契约、认证/权限语义、设置模型尽量与基线产品行为一致（用户可见），但内部 schema 可以不同。
- 元数据：Pandion 原生 Turso schema（`schema_version` + 幂等初始化）；升级脚本可重入、有备份/回滚。
- 数据：固定 DuckDB/DuckLake extension 版本；同一大版本内 Parquet/catalog 可读写；跨 DuckDB 主版本不自动升级。
- 配置：`PANDION_*` 前缀；配置 schema 有版本与默认值；破坏性变更需版本化。
- OTel Collector：可选保留为兼容前端；不是必需。
- 发布前用冻结的 Go 版作为差分 oracle（相同输入 → 存储/查询结果对比）。

---

## 19. 参考实现与复用

详见 [REFERENCES.md](REFERENCES.md)。摘要：

- **opentelemetry-rust**：官方 SDK/exporter；仅取 `opentelemetry-proto` 的消息类型/语义约定；避免 `opentelemetry-otlp`（客户端 exporter，tonic/Tokio）。
- **otel-arrow (OTAP)**：Arrow 列式遥测与 OTLP↔OTAP 零拷贝转换；参考 schema/设计，谨慎复用孵化期 crate。
- **weaver**：语义约定 registry/校验/codegen/live-check；用于开发与 CI 的模式治理，不是运行时依赖。
- **Rotel**：Rust collector 替代品；借鉴 bounded pipeline / NestedBatch / ACK / 背压设计，不直接依赖（Tokio）。
- **opentelemetry-rust-contrib**：resource detectors、propagators、框架 instrumentation（客户端侧）；Datadog exporter 已移除/弃用，服务端 Datadog 解析需自研。
- **dendro-parse**：自有 SQL 解析器（gateway）。
- **rust-perf-lint**：代码风格/分配/布局门禁（submodule）。
- **Turso**：嵌入式 SQL 引擎（元数据）。
- **DuckDB/duckdb-rs**：分析引擎（初期）。

---

## 20. 决策记录

架构决策见 [ARCH-TODO.md](../ARCH-TODO.md)（每个决策包含背景、选项、门槛、验收、状态）。当前 open 的主要决策：

- A-IO1 I/O 抽象与 native/sim/Windows/wasm 后端。
- A-RT2 池化所有权与跨线程回收契约。
- A-RT3 阻塞工作线程布局验证。
- A-QRY1 DuckDB/DuckLake 构建与 Windows 验证（wasm 查询明确不做）。
- A-GW1 dendro-parse 集成与 DuckDB 文法缺口。
- A-STO1 S3 客户端选型（体积预算已定）。
- A-DB1 Turso `turso_core` 接入原型。
- A-PERF1 perf-lint baseline/enforce。
- A-OTLP3 DogStatsD 范围。
