# ARCH-TODO — Pandion

- 基线：`main` @ `31473b1`（2026-12-15，设计基线 v0）
- 边界：本文件记录**架构决策、跨 crate 契约与需要拍板的问题**；可执行任务见 [TODO.md](TODO.md)
- 规则：未在此记录的新决策不得实施；每个条目包含背景/选项/门槛/验收/状态

## A1. 运行时、并发与内存模型

- [ ] **A-RT1 运行时选型**（`ARCHITECTURE §5`）
  - 背景：用户明确要规避 Tokio multi-thread work-stealing + 跨线程释放 + glibc arena 的长期 RSS 不回落；但 Rust HTTP/OTLP/DB 生态大量依赖 Tokio。
  - 选项：
    - A：自写同步状态机 + `mio`/epoll + std 线程（无 async runtime）。
    - B：`compio`（io_uring thread-per-core，无 Tokio；每 I/O 请求堆分配，sandbox 可能禁用 io_uring）。
    - C：Tokio **每核独立 `current_thread` runtime**（`LocalSet`/`LocalRuntime`，参考 Pingora `NoStealRuntime`、Actix Web worker 模型）。
  - 门槛：
    - 在相同负载下跑 24h RSS soak（MEM-01）与吞吐（PERF-01）原型；
    - C 必须证明没有任务迁移、没有跨线程释放大对象、热路径池化；
    - A/B 必须证明 HTTP/1 服务、timer、连接管理可维护，且能对接 Turso/DuckDB 等同步库。
  - 验收：MEM-01、PERF-01 原型报告；决策写入本条目并更新 `RUNTIME.md`。
  - 状态：**Open**（M1）

- [ ] **A-RT2 池化所有权与跨线程回收契约**（`ARCHITECTURE §5.3`、`MEMORY.md`）
  - 背景：跨线程 drop 是 RSS 问题的根因之一；仅换 runtime 不够。
  - 决策：池 slot 带 owner 核；消费者只移交所有权，处理完通过回收队列归还 owner；大对象不得在非 owner 线程 drop。
  - 门槛：原型用分配探针证明稳态 0 次跨线程大对象释放；单测覆盖 owner 死亡/回收满/背压。
  - 验收：MEM-02、MEM-04。
  - 状态：**Open**（依赖 A-RT1）

- [ ] **A-RT3 阻塞/CPU 工作的线程布局**（`ARCHITECTURE §5.2`）
  - 背景：DuckDB、Parquet、S3、Turso、解压都是阻塞或重 CPU，不能混入 reactor。
  - 决策草案：固定专用线程（storage writer 1、upload 1–2、metadata 1、query 1–2、maintenance 1），有界 channel；不用 `spawn_blocking` 承载常驻工作。
  - 门槛：线程数固定、启停可观测、无隐式线程增长；过载测试下不超内存预算。
  - 验收：REL-02、MEM-01。
  - 状态：**Open**

## A2. 数据模型与解析

- [ ] **A-SCH1 Canonical Arrow schema v1**（`ARCHITECTURE §8`、`PARSING.md`）
  - 背景：traces/metrics/logs 的 canonical schema 是 parser/pipeline/storage/query 的唯一契约；必须支持属性多类型、resource/scope、时间纳秒 UTC、指标类型/temporality。
  - 交付：schema 定义 + 版本常量 + 兼容/迁移 ADR + golden fixtures + 与 OTLP 字段映射表。
  - 门槛：OTLP protobuf/JSON 全字段覆盖；DuckDB/Parquet 往返无损；版本变更流程明确。
  - 验收：COR-01、COMPAT-01。
  - 状态：**Open**（M2）

- [ ] **A-PARSE1 Parser 边界与资源上限**（`PARSING.md`）
  - 背景：parser 必须纯同步、无 I/O、无 runtime、有界、不 panic；协议类型不得越界。
  - 决策：`parse(&[u8], &mut BatchBudget) -> Result<CanonicalBatch, ParseError>`（或流式 decoder）；输入/嵌套/属性/批大小上限；错误带 offset。
  - 门槛：fuzz 24h；压缩炸弹/超长/深嵌套拒绝；与 transport 解耦测试。
  - 验收：REL-04、F-01。
  - 状态：**Open**（契约已在骨架中声明）

- [x] **A-OTLP1 OTLP/HTTP 优先**（`IPC.md`）
  - 决策：第一阶段以 OTLP/HTTP（protobuf/JSON，4318）+ Datadog HTTP 为主；服务端只用 `prost` 消息类型，不用 `opentelemetry-otlp`（客户端 exporter）。
  - 验收：F-01。
  - 状态：**Accepted**（2026-12-15）

- [ ] **A-OTLP2 OTLP/gRPC（4317）策略**
  - 背景：`tonic`/`h2` 强依赖 Tokio；严格无 Tokio 时不能直接用。
  - 选项：① 第一阶段不支持，要求发送端改 OTLP/HTTP；② 自实现最小 h2c unary Export；③ 仅在运行时选 C 时用 tonic。
  - 门槛：若自实现，必须通过 HTTP/2 边界/安全测试，且不破坏常量内存；若采用 C，遵守 A-RT1 的每核 current_thread 约束。
  - 验收：F-01 扩展、SEC-03。
  - 状态：**Open**（M2+，不阻塞 HTTP 路径）

- [ ] **A-OTLP3 OTel Collector 替代范围**
  - 背景：现有部署用 Collector 做 OTLP/Datadog/DogStatsD 前端。
  - 决策：Pandion 内建 OTLP + Datadog HTTP；DogStatsD（UDP）是否内建或用可选 sidecar 另行决定；Collector 保留为可选兼容前端而非必需。
  - 验收：F-01、COMPAT-03。
  - 状态：**Open**

## A3. 存储与查询

- [ ] **A-QRY1 查询引擎与 DuckLake 兼容**
  - 选项：A 保留 DuckDB（`duckdb` crate）+ DuckLake extension（C++ 构建、运行时 extension 加载）；B 纯 Rust（DataFusion 当前依赖 Tokio，与无 Tokio 冲突；或自研受限查询 + 自有 catalog）。
  - 门槛：验证 Docker/CI 构建与离线 extension；查询内存可被 `memory_limit` 约束；若 B，必须证明 SQL/数据兼容与内存行为。
  - 验收：PERF-02、COMPAT-01、MEM-01。
  - 状态：**Open**（M1–M4，先用 A 保持兼容，接口隔离）

- [ ] **A-STO1 存储布局与 S3 客户端**
  - 决策草案：保留日分区与 zero-LIST；S3 用阻塞客户端（`aws-sigv4` + `ureq`/`rustls`）或自写 REST multipart，固定并发与分片；不引入 Tokio AWS SDK。
  - 门槛：S3 故障注入（REL-02）；multipart 内存有界；与 MinIO/R2/Tigris 兼容测试。
  - 验收：REL-01、REL-02。
  - 状态：**Open**

- [x] **A-DB1 元数据存储改用 Turso**
  - 决策：SQLite → **Turso**（`tursodatabase/turso`，Rust 重写、SQLite 兼容、MIT）。现有 SQLite 文件可按其 `COMPAT.md` 直接打开，仍需迁移验证。
  - 接入：优先 `turso_core`（不依赖 Tokio，基于 `polling`，可选 io_uring）+ 薄适配层，跑在固定 metadata 线程；`turso` 高层 crate 当前依赖 Tokio，若必须使用则隔离在专用 `current_thread` runtime，绝不进 reactor。版本固定（当前 `0.9.0-pre.10`，pre-1.0）。
  - 验收：COMPAT-02、SEC-01。
  - 状态：**Accepted**（2026-12-15，接入方式待原型验证）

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
  - 状态：**Open**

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
  - 交付：根 `perf-lint.toml`（strict/relaxed/excluded 全覆盖）；strict = core/parse-*/pipeline/gateway，relaxed = ingest/storage/query/server/mcp；`[tool] pin` 固定；CI report → baseline → enforce；suppression 索引。
  - 门槛：策略文件不被篡改；strict 违规只降不升；每个 suppression 有理由。
  - 验收：QUAL-02。
  - 状态：**Open**（submodule 已加入；配置/基线待做）

- [ ] **A-CI1 CI 门禁与棘轮**
  - 交付：recursive submodule checkout、fmt/clippy/test、perf-lint、cargo-deny、nightly soak/fuzz/bench、baseline 存储。
  - 验收：QUAL-01、QUAL-02、QUAL-03、QUAL-04。
  - 状态：**Open**

- [x] **A-REF1 上游参考与复用政策**
  - 决策：参考 `opentelemetry-rust`、`otel-arrow`、`weaver`、`Rotel`、`opentelemetry-rust-contrib`；只复用与无 Tokio/常量内存/许可兼容的部分，逐项记录在 `docs/REFERENCES.md`。
  - 状态：**Accepted**（2026-12-15）

## A6. 兼容、部署与产品面

- [ ] **A-COMPAT1 现有 DuckLake/Parquet 数据兼容**
  - 门槛：真实脱敏数据集读取；查询结果与 Go 基线一致；或迁移工具 + 回滚演练。
  - 验收：COMPAT-01。
  - 状态：**Open**（需用户确认是否必须原地兼容）

- [ ] **A-COMPAT2 元数据 SQLite → Turso 迁移**
  - 门槛：现文件可直接打开或迁移脚本；全部表 round-trip；幂等；备份/回滚。
  - 验收：COMPAT-02。
  - 状态：**Open**

- [ ] **A-DEP1 部署与打包**
  - 交付：多阶段 Dockerfile、Compose/K8s/Railway 配置更新、DuckDB/DuckLake extension 离线打包、S3 权限清单。
  - 验收：Release checklist。
  - 状态：**Open**

- [ ] **A-UI1 前端策略**
  - 选项：保留现有 React/Vite/uPlot 作为根仓库子目录或独立 submodule；静态嵌入二进制。
  - 验收：F-03。
  - 状态：**Open**

- [ ] **A-OBS1 自身可观测性**
  - 交付：内部指标（队列/池/拒绝/查询/分类分布/分配探针）、健康检查、可选自导出（有界）。
  - 验收：MEM-01、PERF-03。
  - 状态：**Open**

- [ ] **A-SEC1 安全模型细化**
  - 交付：威胁模型、密钥生命周期、SQL 网关策略、输入上限矩阵、审计日志。
  - 验收：SEC-01–04。
  - 状态：**Open**

## Blocked（需人拍板）

- A-QRY1：是否必须兼容现有 DuckLake 数据（决定 DuckDB 保留与工作量）。
- A-OTLP2：是否必须第一阶段支持 gRPC 4317。
- A-UI1：前端是否留在根仓库。
- 根仓库 `duckparq` 是 Go 版参考；是否长期保留在相邻目录。
