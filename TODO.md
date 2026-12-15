# TODO — Pandion（实现任务）

- 基线：`main` @ `a2af290`（2026-12-15，设计基线 v1）
- 边界：本文件是可执行任务账本；架构决策见 [ARCH-TODO.md](ARCH-TODO.md)，验收定义见 [docs/ACCEPTANCE.md](docs/ACCEPTANCE.md)
- 规则：每个任务必须有验收 ID；完成时记录证据（命令/数字/日期）；优先级 P0 → P1 → P2；WIP=1
- 已收口决策：运行时 C（每核 `current_thread`）、标准 2 vCPU/1 GiB、DuckDB/DuckLake v1、OTLP/HTTP 优先（gRPC 后置）、Turso `turso_core`、无旧数据兼容、`pandion-web` 独立子模块、Windows Tier 1。

## P0 — 地基与基础设施

- [x] **P0-000 Workspace 与 crate 骨架**（2026-12-15）
  - 交付：根 Cargo workspace（`members = ["crates/*"]`）、11 个 crate（core/runtime/parse-otlp/parse-datadog/ingest/pipeline/storage/query/gateway/server/mcp）、`cargo test --workspace` 绿。
  - 验收：QUAL-01。
  - 证据：`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace --offline` → 全绿。

- [x] **P0-001 GitHub 组织与 crate 仓库/submodule**（2026-12-15）
  - 交付：`pandion-io` 组织；10 个 public crate 仓库 + `pandion` 根仓库；根仓库全部 crate 为 git submodule（SSH URL）。
  - 验收：DOC-01（仓库结构文档）。

- [x] **P0-002 双许可**（2026-12-15）
  - 交付：根与各 crate `LICENSE-MIT`/`LICENSE-APACHE`，Cargo `license = "MIT OR Apache-2.0"`。
  - 验收：SEC-04。

- [x] **P0-003 设计文档 v0**（2026-12-15）
  - 交付：`GOAL.md`、`docs/ARCHITECTURE.md`、`docs/ACCEPTANCE.md`、`ARCH-TODO.md`、`TODO.md`、`docs/REFERENCES.md` 及既有 DESIGN/MEMORY/RUNTIME/PARSING/STORAGE/IPC/WORKSPACE/OPEN_QUESTIONS。
  - 验收：DOC-01。
  - 证据：`ls GOAL.md ARCH-TODO.md TODO.md docs/*.md` → 全部存在；STORAGE/OPEN_QUESTIONS/WORKSPACE 已更新为 Turso + gateway。

- [x] **P0-004 `rust-perf-lint` submodule**（2026-12-15）
  - 交付：`tools/rust-perf-lint`（submodule，pin `fa64638`）；分层与根配置见 P0-006。
  - 验收：QUAL-02。
  - 证据：`git submodule status tools/rust-perf-lint` → `fa646387…`；`perf-lint.sh --mode report --tier strict` → 0 violations。

- [x] **P0-005 `dendro-parse` submodule**（2026-12-15）
  - 交付：`vendor/dendro-parse`（submodule，pin `fa2282a`）；数据访问层将经它解析 SQL。
  - 验收：SEC-02（集成后）。
  - 证据：`git submodule status vendor/dendro-parse` → `fa2282a4…`。

- [x] **P0-006 `perf-lint.toml` 分层与基线**（2026-12-15）
  - 依赖：P0-004
  - 交付：根配置（strict/relaxed/excluded 全覆盖、`[tool] pin`、suppression 索引）；`perf-lint-baseline.json`；`scripts/check.sh` 与 CI 以 `--mode enforce --baseline` 运行；`pandion-runtime` 归 relaxed、`harness` 归 excluded。
  - 验收：QUAL-02。
  - 证据：`perf-lint.sh --workspace . --mode enforce --tier strict --baseline perf-lint-baseline.json` → `0 violations`，`DONE (mode=enforce, tier=strict)`。

- [x] **P0-007 CI 门禁**（2026-12-15）
  - 依赖：P0-000/P0-004
  - 交付：`.github/workflows/ci.yml`（recursive submodule checkout、fmt/clippy/test、perf-lint enforce、cargo-deny、`windows-latest` 测试矩阵）；`deny.toml`；`scripts/check.sh` 本地同构门禁。
  - 验收：QUAL-01、QUAL-04、PLAT-01。
  - 证据：CI run `49526899497`（check / windows / deny 全绿）；本地 fmt/clippy/test、perf-lint enforce 与 `x86_64-pc-windows-gnu` 交叉 check 通过。

- [x] **P0-008 错误分类与配置 schema 骨架**（2026-12-15）
  - 交付：`pandion-core` 统一错误分类（parse/limit/auth/route/internal，稳定 code + 可选 offset）、`Limits` 与硬上限/画像校验；`pandion-server` 的 `PANDION_*` 环境变量与最小 CLI（`--listen/--data-dir/--memory-profile/--log`，help/version）。
  - 验收：SEC-03、DOC-02。
  - 证据：`cargo test -p pandion-core`（17 passed）、`cargo test -p pandion-server`（8 passed）；`pandion-server --help` 输出正确。

- [x] **P0-009 分配探针与预算账本测试工具**（2026-12-15）
  - 交付：`ByteBudget` + RAII `BudgetPermit`（shrink/自动归还）；按阶段分区的 `BudgetLedger`；`MemoryProfile`（standard/small）常量；根级 `harness` 测试 crate，使用 `tools/rust-perf-lint` 的 `alloc-probe` 计数分配器断言预算路径零分配、零泄漏。
  - 验收：MEM-03、MEM-04。
  - 证据：`cargo test -p pandion-harness` → `budget_operations_do_not_allocate ... ok`；`cargo test -p pandion-core` → 17 passed。

- [x] **P0-010 设计决策落账 v1**（2026-12-15）
  - 交付：`ARCH-TODO.md` 记录 A-RT1（C）、A-IO1、A-MEM1、A-PLAT1、A-SIZE1、A-COMPAT1/2、A-OTLP2、A-UI1、A-QRY1 wasm 结论；同步 GOAL/ARCHITECTURE/RUNTIME/MEMORY/STORAGE/ACCEPTANCE/OPEN_QUESTIONS/WORKSPACE/AGENTS/README。
  - 验收：DOC-01、DOC-02。
  - 证据：文档内一致性 grep；`scripts/check.sh`（文档变更不破坏构建）。

- [x] **P0-011 `pandion-runtime` crate 与仓库**（2026-12-15）
  - 依赖：P0-010
  - 交付：`pandion-io/pandion-runtime` public 仓库 + submodule；每核 `current_thread` runtime builder（`CoreRuntime`）、`Listener`/`Connection` trait、`native`（epoll/IOCP）/`sim` 后端、`spawn_core` 固定线程入口；加入 workspace 与 `perf-lint.toml` relaxed。
  - 验收：PLAT-02、QUAL-01。
  - 证据：`cargo test -p pandion-runtime` → 4 passed；Windows 交叉 check 通过；perf-lint strict 0 violations。

- [x] **P0-012 `pandion-web` 仓库与 submodule**（2026-12-15）
  - 依赖：P0-010
  - 交付：`pandion-io/pandion-web` public 仓库（React 19 + TS + Vite 7 + uPlot skeleton、REST health 示例、Vite `/api` 代理、双许可、README）；根仓库 `web/` submodule；`docs/WORKSPACE.md` 与实际一致。
  - 验收：DOC-01、F-03（后续）。
  - 证据：`git submodule status web` → `94c8f52…`；仓库含 `src/App.tsx`、`vite.config.ts`、`tsconfig.json`。

## P1 — 运行时与 I/O 原型

- [x] **P1-001 I/O 抽象与 `sim` 后端**（2026-12-15）
  - 依赖：P0-011
  - 交付：`pandion-runtime` 的 `Listener`/`Connection` 契约测试（native TCP 与 sim 共用：半包、回显、断连）；`sim::SimListener`/`SimConnector` 有界队列；`sim::SimConnection` 固定容量双工流与故障注入（EOF、写失败、慢消费者背压、队列过载）；`pandion-ingest` 只依赖 `pandion-runtime` 抽象（`accept` 泛型，无 epoll/IOCP/io_uring 直接依赖）。
  - 验收：PLAT-02、MEM-02。
  - 证据：`cargo test -p pandion-runtime` → 4 unit + 7 transport contract tests passed；`cargo test -p pandion-ingest` → `accept_works_over_sim_backend ... ok`；Windows 交叉 check 通过。

- [x] **P1-002 Windows 构建与 IOCP 冒烟**（2026-12-15）
  - 依赖：P0-007/P0-011
  - 交付：`windows-latest` CI 构建 + `cargo test --workspace`；每核 `current_thread` + Tokio/mio IOCP 经 `native::TcpListener` 契约测试覆盖（半包/回显/断连）；`CorePool`/`serve_listener` 测试在 Windows 运行；Windows 路径/信号/控制台/文件语义记录于 `docs/PLATFORMS.md`；DuckDB Windows 构建探针并入 P5-007。
  - 验收：PLAT-01。
  - 证据：CI run `49529652661` → `windows` job success（`cargo test --workspace`）；`docs/PLATFORMS.md`。

- [x] **P1-003 每核 Tokio 运行时骨架**（2026-12-15）
  - 依赖：P0-011
  - 交付：`pandion-runtime::CorePool`（固定线程数、每线程 `current_thread` + `LocalSet`、命名线程、启动失败回滚、共享 `Shutdown` 并 join）；`serve_listener`（连接数信号量背压、`JoinSet` 拥有本地处理器、关闭时 abort+回收、监听器错误传播）；`!Send` 处理器测试。
  - 验收：MEM-01（短跑）、PERF-01（初步）。
  - 证据：`cargo test -p pandion-runtime` → 4 unit + 7 transport + 4 pool/serve tests passed（含每核命名线程、连接上限背压、关闭取消、错误传播）。

- [ ] **P1-004 Soak/基准 harness**
  - 交付：固定负载生成（OTLP traces/metrics/logs）、RSS/allocator/队列采样、结果 JSON + 图表；min-of-N、CPU pinning、A/A 噪声；standard 画像（2 vCPU/1 GiB）。
  - 验收：MEM-01、PERF-01、PERF-02。
  - 状态：待办。

- [ ] **P1-005 M1 运行时验收（24h soak）**
  - 依赖：P1-001..004
  - 交付：每核 runtime + I/O 抽象在 2 vCPU/1 GiB 下 24h soak；分配探针证明稳态无跨核大对象释放；填写证据并更新 `RUNTIME.md`。
  - 验收：MEM-01、MEM-02、PERF-01。
  - 状态：待办。

- [ ] **P1-006 wasm/wisp 可行性 spike（Tier 2）**
  - 依赖：P1-001
  - 交付：`wasm32-wasip2` transport 子集或 Wisp 适配原型；确认 `wasi:http`/Wisp 语义与限制；不包含 DuckDB/Turso。
  - 验收：PLAT-02（实验性）；不阻塞 v1。
  - 状态：待办/低优先。

- [ ] **P1-007 冻结 Go 基线与差分 harness**
  - 交付：冻结 `../duckparq` 二进制/commit；同机同负载脚本；OTLP/Datadog 输入 → 存储/查询结果差分；记录基线版本与运行环境。
  - 验收：PERF-01、COR-01、COR-02。
  - 状态：待办。

## P2 — Ingest 与解析

- [ ] **P2-001 Canonical schema v1（A-SCH1）**
  - 交付：traces/metrics/logs Arrow schema、版本常量、字段映射表、golden fixtures、ADR。
  - 验收：COR-01、COMPAT-01。

- [ ] **P2-002 OTLP 消息类型（无 tonic）**
  - 交付：`prost-build` 生成 OTLP traces/metrics/logs（仅消息与服务请求/响应类型）；不引入 tonic transport。
  - 验收：COR-01。

- [ ] **P2-003 OTLP/HTTP protobuf parser**
  - 依赖：P2-001/002
  - 交付：纯同步、有界解析到 Arrow builders；批大小/属性/嵌套上限；错误带 offset。
  - 验收：COR-01、REL-04。

- [ ] **P2-004 OTLP/HTTP JSON parser**
  - 依赖：P2-003
  - 交付：OTLP JSON 映射；与 protobuf 同一 canonicalization；边界测试。
  - 验收：COR-01。

- [ ] **P2-005 批拆分与超大请求**
  - 依赖：P2-003
  - 交付：按 resource/scope/record 拆到 `max_batch_bytes/records`；超大单请求可流式处理或拒绝，行为有测试。
  - 验收：MEM-02、F-01。

- [ ] **P2-006 Datadog traces parser**
  - 交付：`/v0.4/traces`、`/v0.3/traces`（JSON/MsgPack、gzip/deflate）→ canonical traces；`DD-API-KEY`/路径 key 鉴权由 ingest 提供。
  - 验收：COR-01、F-01。

- [ ] **P2-007 Datadog metrics parser**
  - 交付：`/api/v2/series`、`/api/v1/series`、sketches/distribution points；counter/gauge/histogram → canonical metrics；DogStatsD 标签提升到 resource 规则（若内建）。
  - 验收：COR-01、F-01。

- [ ] **P2-008 Datadog logs parser**
  - 交付：`/api/v2/logs`、`/v1/input`；属性/severity/resource 映射。
  - 验收：COR-01、F-01。

- [ ] **P2-009 Parser fuzz 套件**
  - 依赖：P2-003/006/007/008
  - 交付：每个 parser 至少一个 fuzz target；语料与资源门禁（`ulimit -v`）。
  - 验收：REL-04。

- [ ] **P2-010 Ingest HTTP/1 服务**
  - 依赖：P1-005、P2-003
  - 交付：路由、认证门面、body/解压上限、连接上限、keep-alive、超时、背压响应（429/503/RESOURCE_EXHAUSTED）；基于 `pandion-runtime` 抽象。
  - 验收：F-01、SEC-03、MEM-02、PLAT-02。

## P3 — Pipeline 与内存

- [ ] **P3-001 有界字节预算队列**
  - 依赖：P0-009
  - 交付：固定容量、按字节记账、背压、指标；无 unbounded 变体。
  - 验收：MEM-02。

- [ ] **P3-002 每信号 pipeline worker**
  - 交付：traces/metrics/logs 独立 worker；从队列取批、处理、交给下一阶段；结构化关闭。
  - 验收：MEM-01。

- [ ] **P3-003 `NestedBatch` 与切分**
  - 交付：按 record/字节切分；单批过大按 scope/record 拆分；flush 定时/强制。
  - 验收：MEM-02、F-01。

- [ ] **P3-004 Processors v1**
  - 交付：批内属性 interning、过滤、服务标签提取、指标聚合（有界基数）。
  - 验收：MEM-03、F-02。

- [ ] **P3-005 Fanout 与引用计数 ACK**
  - 交付：多出口、ACK/NACK、源端确认；背压联动。
  - 验收：REL-02。

- [ ] **P3-006 过载策略与指标**
  - 交付：拒绝、spool（可选）、可观测；过载/恢复测试。
  - 验收：REL-02、MEM-01。

## P4 — Gateway、Turso 与数据访问

- [x] **P4-001 `dendro-parse` 接入（A-GW1）**（2026-12-15）
  - 依赖：P0-005
  - 交付：`pandion-gateway` 依赖 vendored `dendro-parse`，暴露 `parse(sql, Dialect)` → `ParsedSql`/`ParsedStatement`（kind、写标志、去重表名，含子查询/CTE）；`ParseError` 映射为带 offset/line/column 的 `GatewayError`；`AST_SCHEMA_VERSION` 与 `DENDRO_PARSE_REV` 双钉；DuckDB 文法缺失时按 SQLite 公共子集保守解析，失败即拒。
  - 验收：SEC-02。
  - 证据：`cargo test -p pandion-gateway` → 10 passed；perf-lint strict 0 violations。

- [x] **P4-002 分类规则 v1（A-GW2）**（2026-12-15）
  - 依赖：P4-001
  - 交付：元数据表/遥测表清单；语句类型/目标表/形状特征（聚合、GROUP BY、ORDER BY、LIMIT、JOIN、子查询、窗口、时间过滤）/置信度/reasons/warnings；Metadata→OLTP，Telemetry 读→OLAP（按形状调置信度并给扫描警告）；Mixed 拒绝并给拆分建议；未知表/无表/遥测写/遥测 DDL/ATTACH/DETACH/事务/多语句拒绝；PRAGMA/维护语句路由 OLTP 并带低置信度或管理员警告。
  - 验收：SEC-02。
  - 证据：`cargo test -p pandion-gateway` → 26 passed（parse 11 + classify 15）；perf-lint strict 0 violations。

- [ ] **P4-003 Turso 适配层（A-DB1）**
  - 交付：仅 `turso_core` + 固定 metadata 线程；版本固定；错误/事务/超时封装；单写者；Windows 文件 I/O 验证。
  - 验收：COMPAT-02、SEC-01。

- [ ] **P4-004 元数据 schema v1 与版本化**
  - 依赖：P4-003
  - 交付：users/sessions/api_keys/app_settings/dashboards/widgets/service_tags；`schema_version` + 幂等初始化/升级；备份/恢复。**不做旧 SQLite 迁移。**
  - 验收：COMPAT-02。

- [ ] **P4-005 Gateway 路由与策略**
  - 依赖：P4-002/003
  - 交付：OLTP → Turso，OLAP → query，Reject；只读、允许表/函数、行/时间上限；参数绑定。
  - 验收：SEC-02。

- [ ] **P4-006 `POST /api/v1/query/classify` 建议 API**
  - 依赖：P4-002
  - 交付：返回 workload/route/confidence/reasons/warnings；仅认证用户/agent；不执行 SQL。
  - 验收：COR-02、SEC-02。

- [ ] **P4-007 SQL 语料与策略测试**
  - 依赖：P4-005
  - 交付：允许/拒绝/边界语料（每类 ≥20）；“拒绝发生在引擎前”的探针；fuzz SQL 文本。
  - 验收：SEC-02。

- [ ] **P4-008 两段式跨存储查询（A-GW3）**
  - 依赖：P4-005
  - 交付：服务端编排（OLTP 小结果 → 参数化 OLAP），有界、可取消；不暴露跨库 SQL。
  - 验收：SEC-02、PERF-02。

## P5 — 存储与查询引擎

- [ ] **P5-001 Parquet 流式 writer**
  - 交付：Arrow → Parquet，固定 row group/buffer，zstd；writer 专用线程；错误/重试。
  - 验收：REL-01、MEM-01。

- [ ] **P5-002 分区布局与文件命名**
  - 交付：`year=/month=/day=` 或等价；与 DuckLake zero-LIST 兼容；幂等文件名。
  - 验收：COMPAT-01。

- [ ] **P5-003 S3 客户端（A-STO1）**
  - 交付：小体积阻塞签名客户端或精简 REST multipart；**Cargo feature gate**；固定并发/分片；MinIO/R2/Tigris 兼容测试；`cargo bloat` 体积记录（启用后增量 ≤ 2 MiB）。
  - 验收：REL-02、PERF-03。

- [ ] **P5-004 DuckLake catalog 提交与维护**
  - 交付：单线程提交、孤儿文件清理、retention、compaction、catalog 备份；固定 DuckDB/DuckLake extension 版本。
  - 验收：REL-01、COMPAT-01。

- [ ] **P5-005 DuckDB 查询适配（A-QRY1）**
  - 交付：受限 `AnalyticsSession`；`memory_limit`（standard 256 MiB）、固定 threads、temp spill；并发信号量、超时、取消；流式结果。
  - 验收：PERF-02、MEM-01。

- [ ] **P5-006 查询结果分块与背压**
  - 交付：有界 response chunk、客户端断开取消；行/字节上限。
  - 验收：MEM-02、PERF-02。

- [ ] **P5-007 Windows DuckDB/DuckLake 构建与加载**
  - 依赖：P1-002/P5-005
  - 交付：MSVC/CMake 构建；extension 离线加载；CI 冒烟；限制文档化。
  - 验收：PLAT-01、COMPAT-01。

## P6 — Server、API、MCP 与 UI

- [ ] **P6-001 REST HTTP 服务**
  - 依赖：P1-005
  - 交付：路由、JSON、错误信封、请求上限、CORS、静态资源；每核 `current_thread` runtime，禁止 multi-thread。
  - 验收：COR-02、SEC-03。

- [ ] **P6-002 认证/会话/密钥生命周期**
  - 依赖：P4-004
  - 交付：Argon2id、TOFU/管理员密码、session TTL、ingest/agent key 创建/命名/吊销、权限矩阵。
  - 验收：SEC-01。

- [ ] **P6-003 查询 REST 端点**
  - 依赖：P4-005、P5-005
  - 交付：traces/metrics/logs/services/tags/stats/aggregate/query；契约与基线一致。
  - 验收：COR-02、F-02。

- [ ] **P6-004 仪表盘/设置/健康端点**
  - 交付：dashboards/widgets CRUD、app_settings 热更新、health/readiness。
  - 验收：F-02、COR-02。

- [ ] **P6-005 Web UI 迁移（`pandion-web`）**
  - 依赖：P0-012、P6-003
  - 交付：现有 React/Vite/uPlot 页面迁入 `pandion-web`；API 接入；发布构建静态嵌入 `pandion-server`；开发期独立 dev server。
  - 验收：F-03。

- [ ] **P6-006 MCP server 与 stdio 代理**
  - 交付：只读工具集 + 错误信封；`pandion-mcp` 经 REST；与 duckparq 契约对齐。
  - 验收：COR-02、F-03。

- [ ] **P6-007 生命周期与优雅关闭**
  - 交付：信号处理、停止接收、排空/落盘、catalog 提交、超时退出；Windows CTRL-C 语义。
  - 验收：REL-03、PLAT-01。

- [ ] **P6-008 Windows 打包**
  - 依赖：P1-002
  - 交付：Windows release 构建脚本/压缩包/MSI 或 zip；配置路径（`%APPDATA%`/数据目录）；文档。
  - 验收：PLAT-01、PERF-03。

## P7 — 验证、兼容与发布

- [ ] **P7-001 与 Go 基线的差分测试**
  - 交付：相同 OTLP/Datadog 输入 → 存储/查询结果对比；语义等价判定；基线冻结记录。
  - 验收：COR-01、COR-02。

- [ ] **P7-002 E2E 测试套件**
  - 交付：ingest → flush → query → UI/MCP 全链路；故障注入；`sim` 后端覆盖。
  - 验收：F-02/F-03、REL-02、PLAT-02。

- [ ] **P7-003 基准与棘轮**
  - 交付：PERF-01/02/03 的固定负载与基线存储；CI nightly；体积/bloat 棘轮。
  - 验收：PERF-01/02/03。

- [ ] **P7-004 24h Soak 进入 nightly**
  - 交付：MEM-01 长期任务、报告、回归 issue（standard 2 vCPU/1 GiB）。
  - 验收：MEM-01。

- [ ] **P7-005 版本升级与回滚演练**
  - 交付：Pandion v0.x → v0.(x+1) 的 DuckLake/Parquet 与 Turso schema 升级；备份/恢复/回滚。**不含旧 duckparq 数据迁移。**
  - 验收：COMPAT-01/02/03。

- [ ] **P7-006 打包与部署**
  - 交付：Dockerfile、Compose/K8s/Railway、DuckLake extension 离线打包、S3 权限、Linux/Windows 文档。
  - 验收：Release checklist（A-DEP1）。

- [ ] **P7-007 发布检查表与 v0.1**
  - 依赖：全部 P0–P6
  - 交付：`docs/ACCEPTANCE.md §J` 全部勾选；版本/tag/CHANGELOG。
  - 验收：Release Gate。

## 已完成记录

- [x] 2026-12-15：项目命名 Pandion、组织 pandion-io、10 个 crate 仓库与根仓库、submodule、双许可、设计文档 v0、`rust-perf-lint` 与 `dendro-parse` submodule。
- [x] 2026-12-15：设计决策落账 v1（运行时 C、I/O 抽象、2 vCPU/1 GiB、Windows Tier 1、无旧数据兼容、DuckDB wasm 结论、S3 体积预算、`pandion-web` 方案）。
