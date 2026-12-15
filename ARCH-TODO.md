# ARCH-TODO — Pandion

- 基线：`main` @ `a2af290`（2026-12-15，设计基线 v1：运行时/平台/兼容决策落账）
- 边界：本文件记录**架构决策、跨 crate 契约与需要拍板的问题**；可执行任务见 [TODO.md](TODO.md)
- 规则：未在此记录的新决策不得实施；每个条目包含背景/选项/门槛/验收/状态
- 状态词：**Accepted**（已拍板，可实施）、**Open**（待原型/待拍板）、**Deferred**（明确本版不做）、**Superseded**（被新条目替代）

## A1. 运行时、并发与内存模型

- [x] **A-RT1 运行时选型**（`ARCHITECTURE §5`、`RUNTIME.md`）
  - 背景：用户明确要规避 Tokio multi-thread work-stealing + 跨线程释放 + glibc arena 的长期 RSS 不回落；同时要求 Windows 支持，且执行可能落在 wasm/wisp 或模拟网络通道上。
  - 选项：
    - A：自写同步状态机 + `mio`/epoll + std 线程（无 async runtime）。
    - B：`compio`（io_uring thread-per-core，无 Tokio；每 I/O 请求堆分配，sandbox 可能禁用 io_uring）。
    - C：Tokio **每核独立 `current_thread` runtime**（`LocalSet`/`LocalRuntime`，参考 Pingora `NoStealRuntime`、Actix Web worker 模型）。
  - **决策：C**。理由：
    - 生态（HTTP、TLS、OTLP、测试工具）成熟，避免为 HTTP/1、timer、连接管理自研大量基础设施；
    - 每核独立 runtime + `!Send` 热路径状态可以从结构上禁止任务迁移与跨核释放；
    - Windows 由 Tokio/mio 的 IOCP 支持覆盖，无需把 io_uring 变成硬依赖；
    - `LocalRuntime` 已在 Tokio 1.51 稳定，`LocalSet` 方案成熟。
  - **硬约束（写入 `RUNTIME.md`，违反即视为架构回归）**：
    - 禁止 `#[tokio::main]` 默认 multi-thread runtime、禁止 `worker_threads > 1`、禁止 work-stealing；
    - 热路径状态 `!Send`（`Rc`/`RefCell`/`LocalSet`），连接/批次不跨核；
    - 阻塞/CPU 工作（DuckDB、Parquet、S3、Turso、解压、压缩）只走固定 `std::thread` + 有界 channel；
    - 禁止用 `spawn_blocking` 承载常驻工作，禁止 `block_in_place`；
    - 每个核的任务数、连接数、缓冲池都有固定上限。
  - 门槛：M1 用每核 `current_thread` + `LocalSet` 原型跑 24h soak（MEM-01）与吞吐（PERF-01）；用分配探针证明稳态无跨核大对象释放。
  - 验收：MEM-01、MEM-02、PERF-01；`RUNTIME.md` 与实现一致。
  - 状态：**Accepted**（2026-12-15，选项 C；M1 做实现验证，不再做三选一对比）

- [ ] **A-IO1 I/O 抽象与多平台后端**（`RUNTIME.md §5`、`ARCHITECTURE §5.5`）
  - 背景：设计目标是 io_uring，但必须支持 Windows（IOCP）、可选 wasm/wisp、测试用模拟通道；不能把 io_uring 写死进 ingest。
  - 决策草案：
    - 传输层只依赖 `pandion-runtime` 暴露的 `Transport`/`Listener`/`Stream` 小 trait；
    - Linux 首选 Tokio/mio（epoll），io_uring 作为可选优化后端，不阻塞正确性；
    - Windows 用 Tokio/mio 的 IOCP 后端；
    - wasm/wisp 用独立 backend（`wasi:http` 或 Wisp-over-WebSocket 适配），不进入原生 reactor；
    - 测试用 `sim` backend（内存通道 + 确定性调度），无需真实网络。
  - 门槛：同一 ingest 代码在 `native`/`sim` 后端通过同一套协议测试；Windows CI 构建 + 基础 e2e；wasm backend 只做实验性 spike，不阻塞 v1。
  - 验收：PLAT-01、PLAT-02；F-01。
  - 状态：**Open**（M1，A-RT1 之后的第一优先原型）

- [ ] **A-RT2 池化所有权与跨线程回收契约**（`ARCHITECTURE §5.3`、`MEMORY.md`）
  - 背景：跨线程 drop 是 RSS 问题的根因之一；仅换 runtime 不够。
  - 决策草案：池 slot 带 owner 核；消费者只移交所有权，处理完通过回收队列归还 owner；大对象不得在非 owner 线程 drop。
  - 门槛：原型用分配探针证明稳态 0 次跨线程大对象释放；单测覆盖 owner 死亡/回收满/背压。
  - 验收：MEM-02、MEM-04。
  - 状态：**Open**（依赖 A-RT1，已具备实施前提）

- [ ] **A-RT3 阻塞/CPU 工作的线程布局**（`ARCHITECTURE §5.2`）
  - 背景：DuckDB、Parquet、S3、Turso、解压都是阻塞或重 CPU，不能混入 reactor。
  - 决策草案：固定专用线程（storage writer 1、upload 1–2、metadata 1、query 1–2、maintenance 1），有界 channel；不用 `spawn_blocking` 承载常驻工作。
  - 门槛：线程数固定、启停可观测、无隐式线程增长；过载测试下不超内存预算。
  - 验收：REL-02、MEM-01。
  - 状态：**Open**（布局已定，待原型验证）

- [x] **A-MEM1 标准资源画像**（`MEMORY.md`、`ACCEPTANCE §I`）
  - 决策：**标准部署 = 2 vCPU / 1 GiB RSS 预算**；所有预算表、soak、基准以此为主画像；另设 `small`（1 vCPU / 512 MiB）与 `dev`（不限，仅开发）画像，但验收以 standard 为准。
  - 影响：`BudgetLedger` 默认总额度按 1 GiB 划分；查询 `memory_limit`、队列/池大小、连接上限均以 standard 校准并棘轮。
  - 验收：MEM-01、MEM-04、PERF-03。
  - 状态：**Accepted**（2026-12-15）

## A2. 数据模型与解析

- [ ] **A-SCH1 Canonical Arrow schema v1**（`ARCHITECTURE §8`、`PARSING.md`）
  - 背景：traces/metrics/logs 的 canonical schema 是 parser/pipeline/storage/query 的唯一契约；必须支持属性多类型、resource/scope、时间纳秒 UTC、指标类型/temporality。
  - 交付：schema 定义 + 版本常量 + 兼容/迁移 ADR + golden fixtures + 与 OTLP 字段映射表。
  - 门槛：OTLP protobuf/JSON 全字段覆盖；DuckDB/Parquet 往返无损；版本变更流程明确。
  - 验收：COR-01、COMPAT-01。
  - 状态：**Open**（schema v1 已落地于 `pandion-core::schema` 并由 OTLP/Datadog parser 使用；golden fixtures/跨存储往返验证待后续）

- [ ] **A-PARSE1 Parser 边界与资源上限**（`PARSING.md`）
  - 背景：parser 必须纯同步、无 I/O、无 runtime、有界、不 panic；协议类型不得越界。
  - 决策：`parse(&[u8], &mut BatchBudget) -> Result<CanonicalBatch, ParseError>`（或流式 decoder）；输入/嵌套/属性/批大小上限；错误带 offset。
  - 门槛：fuzz 24h；压缩炸弹/超长/深嵌套拒绝；与 transport 解耦测试。
  - 验收：REL-04、F-01。
  - 状态：**Open**（契约已实现：纯同步 parser、limits、错误 offset、fuzz targets 与畸形语料；24h fuzz 运行待 nightly）

- [x] **A-OTLP1 OTLP/HTTP 优先**（`IPC.md`）
  - 决策：第一阶段以 OTLP/HTTP（protobuf/JSON，4318）+ Datadog HTTP 为主；服务端只用 `prost` 消息类型，不用 `opentelemetry-otlp`（客户端 exporter）。
  - 验收：F-01。
  - 状态：**Accepted**（2026-12-15）

- [x] **A-OTLP2 OTLP/gRPC（4317）策略**
  - 背景：`tonic`/`h2` 强依赖 Tokio；运行时已选 C（每核 `current_thread`），技术上可用，但会扩大热路径与依赖面。
  - **决策：v1 不做 gRPC 4317；以 OTLP/HTTP 为唯一 OTLP 入口，文档明确告知发送端改 4318。** gRPC 作为 P1+ 的可选监听器，届时必须在独立 `current_thread` runtime/线程内运行，不进入 ingest 热路径。
  - 门槛（未来启用时）：HTTP/2 边界/安全测试、常量内存、独立 runtime 隔离。
  - 状态：**Accepted / Deferred**（2026-12-15）

- [ ] **A-OTLP3 OTel Collector 替代范围**
  - 背景：现有部署用 Collector 做 OTLP/Datadog/DogStatsD 前端。
  - 决策：Pandion 内建 OTLP + Datadog HTTP；DogStatsD（UDP）是否内建或用可选 sidecar 另行决定；Collector 保留为可选兼容前端而非必需。
  - 验收：F-01、COMPAT-03。
  - 状态：**Open**

## A3. 存储与查询

- [x] **A-QRY1 查询引擎与 DuckLake 兼容**
  - **决策：v1 保留 DuckDB（`duckdb` crate）+ DuckLake extension**，接口经 `pandion-query` 的受限 trait 隔离；DuckDB 只在固定 query 线程运行，配置 `memory_limit`/`threads`/`temp_directory`。
  - 纯 Rust/DataFusion 路线：**Deferred**。DataFusion 依赖 Tokio 异步执行，且与 DuckLake catalog 兼容工作量不可控；v1 不采用。
  - **wasm 可行性（用户问题）**：v1 **不能**把 DuckDB/DuckLake 作为 Rust wasm module 编译/加载。DuckDB-Wasm 是独立的 Emscripten 构建，扩展也必须是预编译的 Wasm 扩展；`duckdb` Rust crate 不支持 `wasm32-*` 目标，DuckLake 的 Wasm 扩展可用性未成立。若未来需要浏览器内查询，只能作为独立的、版本锁定的 DuckDB-Wasm 工件在 JS/Worker 中加载，不是本仓库的 Rust 依赖。
  - 门槛：验证 Docker/CI 构建、DuckLake extension 离线加载、查询内存可被约束、Windows 构建（MSVC/CMake）。
  - 验收：PERF-02、COMPAT-01、MEM-01。
  - 状态：**Accepted**（2026-12-15，v1 路线 A；wasm 查询引擎明确 Deferred）

- [ ] **A-STO1 存储布局与 S3 客户端**
  - 决策草案：保留日分区与 zero-LIST；S3 用**小体积阻塞客户端**（`aws-sigv4` + `ureq`/`rustls`，或 `s3-wire` 一类精简实现），固定并发与分片；不引入 Tokio AWS SDK。
  - **二进制体积约束（新增）**：S3 能力默认 feature-gate。参考 2026-07 的 release 构建对比（stripped）：`s3-wire` ≈ 1.4 MiB、`rust-s3` ≈ 3.1 MiB、`aws-sdk-s3` ≈ 9.2 MiB。目标：启用 S3 后增量 ≤ 2 MiB，默认构建（无 S3 feature）不引入 S3 依赖。
  - 门槛：S3 故障注入（REL-02）；multipart 内存有界；与 MinIO/R2/Tigris 兼容测试；`cargo bloat` 体积记录并棘轮。
  - 验收：REL-01、REL-02、PERF-03。
  - 状态：**Open**（选型待 M4 基准，体积预算已定）

- [x] **A-DB1 元数据存储改用 Turso**
  - 决策：SQLite → **Turso**（`tursodatabase/turso`，Rust 重写、SQLite 兼容、MIT）；**仅使用 `turso_core`**（不依赖 Tokio，基于 `polling`，Linux 可选 io_uring、Windows 走 IOCP），运行在固定 metadata 线程；`turso` 高层 crate 的 Tokio 依赖不进入 reactor。
  - **兼容范围**：v1 不迁移旧 `duckparq_auth.db`，元数据 schema 由 Pandion 原生定义（A-COMPAT2）。
  - 接入：薄适配层 + 参数绑定 + 单写者 + 有界事务；版本固定（当前 `0.9.0-pre.10`，pre-1.0 需谨慎升级）。
  - 验收：COMPAT-02、SEC-01。
  - 状态：**Accepted**（2026-12-15，接入方式待 M4 原型验证）

## A4. 数据访问网关

- [ ] **A-GW1 `dendro-parse` 集成**
  - 事实：自有库（submodule `vendor/dendro-parse`），当前文法是 pg/mysql/sqlite，**尚无 DuckDB 文法**；依赖 `dendro-ir`（git rev 固定）；edition 2021、独立 workspace。
  - 决策：网关用 SQLite 方言解析元数据 SQL；分析 SQL 先做保守归一化/公共子集解析，无法解析则拒绝并给出建议；推动上游增加 DuckDB 文法。
  - 门槛：解析语料（允许/拒绝/边界）通过；不能解析的语句不执行；与 dendro-parse 的 AST schema 版本双钉（git rev + AST_SCHEMA_VERSION）。
  - 验收：SEC-02、COR-02。
  - 状态：**Open**（M5）

- [ ] **A-GW2 OLTP/OLAP 分类策略**
  - 交付：规则 v1（语句类型、目标表、形状特征、置信度），`Classification` 输出 reasons/warnings；`POST /api/v1/query/classify` 建议 API。
  - 门槛：黄金语料（每类 ≥20 条）分类准确；低置信度必须给建议而非误路由；交叉查询拒绝并给拆分建议。
  - 验收：SEC-02。
  - 状态：**Open**（规则 v1 已在 `pandion-gateway` 实现并通过单测；黄金语料与建议 API 见 P4-006/P4-007）

- [ ] **A-GW3 跨存储组合查询**
  - 背景：不允许跨库 JOIN；但 UI 可能需要“元数据过滤 + 遥测查询”。
  - 决策草案：服务端两段式编排（OLTP 小结果 → 参数化 OLAP），有界、可取消；不向用户暴露跨库 SQL。
  - 验收：SEC-02、PERF-02。
  - 状态：**Open**

## A5. 质量、流程与工具

- [x] **A-SUB1 workspace + git submodule crate 组织**
  - 决策：根仓库只拥有 workspace manifest、`Cargo.lock`、文档、部署与集成测试；每个 crate 独立仓库 `pandion-io/<name>`，以 submodule 固定。
  - 状态：**Accepted**（2026-12-15）

- [x] **A-ORG1 命名与 GitHub 组织**
  - 决策：项目名 **Pandion**（鹗/鱼鹰）；GitHub 组织 **`pandion-io`**（`pandion` 已被占用）。
  - 状态：**Accepted**（2026-12-15）

- [x] **A-LIC1 许可协议**
  - 决策：**MIT OR Apache-2.0** 双许可；各 crate 仓库附 `LICENSE-MIT`/`LICENSE-APACHE`。
  - 状态：**Accepted**（2026-12-15）

- [ ] **A-PERF1 `rust-perf-lint` 集成与分层**
  - 事实：submodule `tools/rust-perf-lint`（`main @ fa64638`），提供 clippy 规则集、PERF001–020/ARCH001–012 AST lints、`perf-guard` 布局/arena 原语、type-size audit、alloc-probe、flamegraph。
  - 交付：根 `perf-lint.toml`（strict/relaxed/excluded 全覆盖）；strict = core/parse-*/pipeline/gateway，relaxed = ingest/storage/query/server/mcp（新增 `pandion-runtime` 归 relaxed）；`[tool] pin` 固定；CI report → baseline → enforce；suppression 索引。
  - 门槛：策略文件不被篡改；strict 违规只降不升；每个 suppression 有理由。
  - 验收：QUAL-02。
  - 状态：**Open**（配置与 baseline 已建立并进入 enforce；后续规则/suppression 变更需棘轮审批）

- [ ] **A-CI1 CI 门禁与棘轮**
  - 交付：recursive submodule checkout、fmt/clippy/test、perf-lint、cargo-deny、Windows 构建矩阵、nightly soak/fuzz/bench、baseline 存储。
  - 验收：QUAL-01、QUAL-02、QUAL-03、QUAL-04、PLAT-01。
  - 状态：**Open**

- [x] **A-REF1 上游参考与复用政策**
  - 决策：参考 `opentelemetry-rust`、`otel-arrow`、`weaver`、`Rotel`、`opentelemetry-rust-contrib`；只复用与无 Tokio/常量内存/许可兼容的部分，逐项记录在 `docs/REFERENCES.md`。
  - 状态：**Accepted**（2026-12-15）

- [x] **A-PLAT1 平台目标**
  - 决策：
    - **Tier 1**：Linux x86_64（glibc/musl），io_uring 可选；
    - **Tier 1**：Windows x86_64（MSVC；Tokio/mio IOCP；DuckDB 走 CMake/MSVC）；
    - **Tier 2（实验）**：`wasm32-wasip2` 的 transport/ingest 子集（`wasi:http` 或 Wisp backend），不包含 DuckDB/Turso 查询引擎；
    - **测试**：`sim` backend 在所有平台可用。
  - 约束：跨平台代码不得无条件引用 `io_uring`/epoll/Linux 路径；平台差异收敛在 `pandion-runtime`。
  - 验收：PLAT-01、PLAT-02。
  - 状态：**Accepted**（2026-12-15）

- [x] **A-SIZE1 二进制体积预算**
  - 决策：release stripped 二进制（Linux x86_64）默认构建 ≤ 40 MiB，启用 S3 feature ≤ 42 MiB；每次发布记录 `cargo bloat`/`llvm-size`，只允许变差需 ARCH-TODO 说明。
  - 理由：小部署/边缘环境与镜像拉取；避免 `aws-sdk-s3` 一类重依赖无意进入默认构建。
  - 验收：PERF-03。
  - 状态：**Accepted**（2026-12-15，数值待首个 release 校准并棘轮）

## A6. 兼容、部署与产品面

- [x] **A-COMPAT1 v1 数据格式兼容（非旧数据迁移）**
  - **决策：v1 不考虑与旧 `duckparq` 的数据/catalog 兼容，也不提供迁移工具。** 本条改为“Pandion v1 自身的 DuckDB/DuckLake 格式与版本兼容”：
    - 固定 DuckDB 版本与 DuckLake extension 版本；
    - 同一大版本内 Parquet/catalog 可读写；升级需通过 release 兼容测试；
    - 不承诺跨 DuckDB 主版本自动升级。
  - 门槛：v0.1 数据集在 v0.x 升级后可读；catalog/Parquet 往返一致。
  - 验收：COMPAT-01。
  - 状态：**Accepted**（2026-12-15，替代旧的“原地兼容/迁移”范围）

- [x] **A-COMPAT2 v1 元数据 schema（Turso 原生）**
  - **决策：不迁移旧 SQLite 元数据。** Pandion 定义自己的 Turso schema（`schema_version` 表 + 幂等初始化）。
  - 门槛：空库初始化幂等；升级脚本可重入；备份/恢复演练；不依赖 Turso 未实现的 savepoints/triggers/views。
  - 验收：COMPAT-02。
  - 状态：**Accepted**（2026-12-15）

- [ ] **A-DEP1 部署与打包**
  - 交付：多阶段 Dockerfile、Compose/K8s/Railway 配置、DuckDB/DuckLake extension 离线打包、S3 权限清单、Windows 构建说明。
  - 验收：Release checklist。
  - 状态：**Open**

- [x] **A-UI1 前端策略**
  - **决策：前端为独立 git 仓库/submodule `pandion-io/pandion-web`**（React + TypeScript + Vite + Tailwind + uPlot）；发布时构建产物静态嵌入 `pandion-server`（`rust-embed` 或 `include_dir`），开发期可独立 dev server。
  - 验收：F-03。
  - 状态：**Accepted**（2026-12-15；仓库创建与迁移见 TODO P6-005）

- [ ] **A-OBS1 自身可观测性**
  - 交付：内部指标（队列/池/拒绝/查询/分类分布/分配探针）、健康检查、可选自导出（有界）。
  - 验收：MEM-01、PERF-03。
  - 状态：**Open**

- [ ] **A-SEC1 安全模型细化**
  - 交付：威胁模型、密钥生命周期、SQL 网关策略、输入上限矩阵、审计日志。
  - 验收：SEC-01–04。
  - 状态：**Open**

## Blocked（需人拍板或外部条件）

- **A-QRY1 wasm 查询引擎**：仅在“浏览器内直接查询 DuckLake”成为硬需求时重新评估；v1 明确不做。
- **A-STO1 S3 客户端最终选型**：需 M4 体积/兼容性基准；预算已定，不阻塞设计。
- **A-DB1 Turso 接入原型**：需验证 `turso_core` 的事务/错误/并发 API 与 pre-1.0 稳定性。
- **A-IO1 wasm/wisp backend**：取决于是否真的需要浏览器/边缘传输；v1 不阻塞。
- **A-OTLP3 DogStatsD**：是否内建仍待产品决策。
- 根仓库 `duckparq` 是 Go 版参考；作为差分 oracle 冻结保留，不参与 Pandion 构建。
