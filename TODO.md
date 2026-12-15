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

- [x] **P1-004 Soak/基准 harness**（2026-12-15）
  - 交付：`harness` crate 增加确定性 OTLP/Datadog traces/metrics/logs 负载生成（`load`）、固定槽位多核 soak + RSS/allocator 采样 + 斜率/JSON 报告（`soak`，有界统计不保存样本历史）、min-of-N 解析基准（`bench`，6 个 case）与 `pandion-soak`/`bench` 二进制；CPU pinning 通过外部 `taskset`/`start /affinity` 约定记录。
  - 验收：MEM-01、PERF-01、PERF-02。
  - 证据：`cargo test -p pandion-harness` → 3 unit + 1 budget alloc + 2 robustness tests；短跑 `soak --duration-secs 5 --cores 2` → RSS 3.2 MiB 平台、斜率 0；`bench --runs 5 --records 200` → 6 cases 输出 JSON（OTLP traces ≈21k rec/s，Datadog logs ≈71k rec/s）。

- [ ] **P1-005 M1 运行时验收（24h soak）**（短跑通过；24h 待长跑环境）
  - 依赖：P1-001..004
  - 交付：每核 runtime + I/O 抽象 + soak harness；2 vCPU/1 GiB 标准画像下 24h soak 与分配探针。
  - 验收：MEM-01、MEM-02、PERF-01。
  - 证据（短跑，2026-12-15）：`pandion-harness soak --duration-secs 5 --warmup-secs 1 --cores 2` → `rss_start=rss_end=rss_max=3227648 B`、`rss_slope=0.00 B/h`、`alloc_live=788 B`、`203785` batches；24h 运行需专用/长时环境，命令：`cargo run -p pandion-harness --bin soak -- --duration-secs 86400 --warmup-secs 3600 --cores 2 --json`。
  - 状态：实现完成；MEM-01 24h 验收证据待补（不得视为已通过）。

- [x] **P1-006 wasm/wisp 可行性 spike（Tier 2）**（2026-12-15）
  - 依赖：P1-001
  - 交付：`docs/WASM_SPIKE.md`：确认 wasm 仅 transport/ingest 子集；比较 `wasi:http` 与 Wisp-over-WebSocket；保留 `TransportKind` 占位；不包含 DuckDB/Turso；记录本地 `wasm32-wasip2` target 缺失与后续触发条件。
  - 验收：PLAT-02（实验性）；不阻塞 v1。

- [x] **P1-007 冻结 Go 基线与差分 harness**（2026-12-15）
  - 交付：构建并冻结 Go 基线（commit `4e093cb…`，二进制 `/tmp/opencode/duckparq-baseline`，132,686,264 B，sha256 记录于 `baseline/go-baseline.json`）；`baseline/README.md`；`scripts/diff-baseline.sh` 双端 smoke 差分脚手架（查询级回放随 P6-003/P7-001 扩展）。
  - 验收：PERF-01、COR-01、COR-02。
  - 证据：`baseline/go-baseline.json`；`GOPROXY` 在线构建成功、sha256 `c3b72882…`。

## P2 — Ingest 与解析

- [x] **P2-001 Canonical schema v1（A-SCH1）**（2026-12-15）
  - 交付：`pandion-core::schema`：`SCHEMA_VERSION=1`；traces/logs/metrics Arrow schema 与行结构/构建器；属性用 `keys/types/values` 三列 `List<Utf8>`（支持 string/int/double/bool/bytes/array/kvlist 类型标记与规范文本）；时间纳秒 `UInt64`；metrics 含类型/temporality/monotonic/直方图/分位 detail JSON。
  - 验收：COR-01、COMPAT-01。
  - 证据：`cargo test -p pandion-core` → 19 passed（含 schema 构建测试）；perf-lint strict 0 violations。

- [x] **P2-002 OTLP 消息类型（无 tonic）**（2026-12-15）
  - 交付：`pandion-parse-otlp::proto` 手写 prost 消息（common/resource/trace/metrics/logs 及 Export*ServiceRequest/Response 所需类型），仅 `prost` derive，不引入 tonic/h2/transport；协议类型不越出 parser crate。
  - 验收：COR-01。
  - 证据：`cargo test -p pandion-parse-otlp` → 7 passed（protobuf 编码经 decode 进入 canonical batch）。

- [x] **P2-003 OTLP/HTTP protobuf parser**（2026-12-15）
  - 依赖：P2-001/002
  - 交付：`parse_traces_protobuf`/`parse_metrics_protobuf`/`parse_logs_protobuf` + 统一 `parse(signal, WireFormat, bytes, limits)`；纯同步、有界输入/属性/批大小；`PandionError` 带 parse/limit 分类；覆盖 AnyValue 全类型、service.name、scope/resource 属性、span/log/metric 点。
  - 验收：COR-01、REL-04。
  - 证据：`cargo test -p pandion-parse-otlp` → 7 passed（含畸形 protobuf、超限拒绝）。

- [x] **P2-004 OTLP/HTTP JSON parser**（2026-12-15）
  - 依赖：P2-003
  - 交付：`parse_*_json`：OTLP JSON camelCase 映射、hex trace/span id、字符串化 int64、枚举名/数字、AnyValue（含 base64 bytes、array/kvlist）与 proto 同 canonicalization。
  - 验收：COR-01。
  - 证据：`cargo test -p pandion-parse-otlp` → JSON traces/logs/metrics 测试通过；`harness` 随机字节测试无 panic。

- [x] **P2-005 批拆分与超大请求**（2026-12-15）
  - 依赖：P2-003
  - 交付：`split_batches` 按 `max_records_per_batch` 与估算 `max_batch_bytes` 切分 canonical 批次；输入超 `max_input_bytes` 由 transport/parser 以 Limit 拒绝（413）；属性数超 `max_attributes_per_record` 拒绝。
  - 验收：MEM-02、F-01。
  - 证据：`protobuf_traces_split_by_record_limit` → `[2,2,1]`；`harness` `limits_are_enforced` 与 ingest `body_and_decompressed_limits_return_413` 通过。

- [x] **P2-006 Datadog traces parser**（2026-12-15）
  - 交付：`pandion-parse-datadog::parse_traces`：JSON/MsgPack、gzip/deflate 有界解压；支持 v0.4 对象 span（含 meta/metrics/tags/error）与 v0.3/旧版数组 span；映射到 canonical traces。
  - 验收：COR-01、F-01。
  - 证据：`cargo test -p pandion-parse-datadog` → 7 passed（JSON、legacy、gzip、MsgPack）。

- [x] **P2-007 Datadog metrics parser**（2026-12-15）
  - 交付：`parse_metrics`：`/api/v2/series`、`/api/v1/series` 风格 `series`（metric/type/points/tags/resources/source_type_name/interval/host），type 映射 gauge/sum+temporality+monotonic，点值数组映射 histogram/detail；`distributionPoints`/`sketches` 入口基础支持。
  - 验收：COR-01、F-01。
  - 证据：`cargo test -p pandion-parse-datadog` → `parses_metric_series_v2` 等通过。

- [x] **P2-008 Datadog logs parser**（2026-12-15）
  - 交付：`parse_logs`：数组/单对象/`logs` 数组；message/status→severity 数字与文本/timestamp 毫秒→纳秒/service/hostname/ddsource/ddtags/attributes/trace_id/span_id。
  - 验收：COR-01、F-01。
  - 证据：`cargo test -p pandion-parse-datadog` → `parses_logs_json` 通过；ingest `/api/v2/logs` → 202 测试通过。

- [x] **P2-009 Parser fuzz 套件**（2026-12-15）
  - 依赖：P2-003/006/007/008
  - 交付：`fuzz/` cargo-fuzz 工程：`otlp`（signal × protobuf/JSON）与 `datadog`（signal × JSON/MsgPack × none/gzip/deflate）两个 target；`fuzz/README.md` 含 `ulimit -v 1048576` 资源门禁与 `-max_total_time` 运行方式；`harness/tests/parser_robustness.rs` 确定性随机/畸形语料回归（300 轮）。
  - 验收：REL-04。
  - 证据：`cargo test -p pandion-harness` → `parser_robustness` 2 passed；fuzz target 文件已在 `fuzz/fuzz_targets/`。

- [x] **P2-010 Ingest HTTP/1 服务**（2026-12-15）
  - 依赖：P1-005、P2-003
  - 交付：`pandion-ingest`：基于 `pandion-runtime` Listener/Connection 的 hyper HTTP/1.1 服务（每核 `current_thread`/LocalSet）；OTLP `/v1/{traces,metrics,logs}`（protobuf/JSON）与 Datadog 路由；Auth hook（`Authenticator`）、`IngestSink` 背压 503、请求体/解压上限 413、415/400/401/404/405、超时、gzip/deflate/zstd、keep-alive、连接上限由 `serve_listener` 约束。
  - 验收：F-01、SEC-03、MEM-02、PLAT-02。
  - 证据：`cargo test -p pandion-ingest` → 8 passed（sim 后端覆盖 OTLP/Datadog/认证/路由/上限/背压/关闭）；`cargo test --workspace` 全绿。

## P3 — Pipeline 与内存

- [x] **P3-001 有界字节预算队列**（2026-12-15）
  - 依赖：P0-009
  - 交付：`BoundedQueue`（固定条数+字节上限、`try_push`/`try_pop`/`pop_blocking`、关闭唤醒、`QueueMetrics`/快照：pushed/popped/rejected/peak_bytes/current）；无 unbounded 变体；超限返回 `PushError::Full`。
  - 验收：MEM-02。
  - 证据：`cargo test -p pandion-pipeline` → 15 passed（含 item 上限、字节上限、关闭唤醒、阻塞 pop 测试）；perf-lint strict 0 violations。

- [x] **P3-002 每信号 pipeline worker**（2026-12-15）
  - 交付：`Pipeline` 每信号独立队列；`run_workers` 在 `std::thread::scope` 内按 `signal × workers_per_signal` 启动固定 OS 线程，创建独立 handler，从队列取批处理并交给下一阶段；`close()` 排空后结构化退出；统计 processed/errors/panics。
  - 验收：MEM-01。
  - 证据：`cargo test -p pandion-pipeline` → `workers_process_signals_until_closed`、`handler_errors_are_counted` 通过。

- [x] **P3-003 `NestedBatch` 与切分**（2026-12-15）
  - 交付：`split_batch`/`NestedBatch` 按 record 与估算字节上限切分（Arrow `RecordBatch::slice` 零拷贝）；`FlushPolicy::should_flush(records, bytes, age_secs)` 提供定时/强制 flush 阈值判断；空批不产生 chunk。
  - 验收：MEM-02、F-01。
  - 证据：`cargo test -p pandion-pipeline` → `splits_by_records_preserving_rows`（[3,3,3,1]）、`splits_by_byte_budget`、`empty_batch_produces_no_chunks`、`flush_policy_triggers_on_any_threshold` 通过。

- [x] **P3-004 Processors v1**（2026-12-15）
  - 交付：`Processors`（拆分、service_name 列提取服务标签、对 `attr_keys/resource_attr_keys/scope_attr_keys` 做有界 `AttributeInterner` 并统计命中/丢弃）；独立有界 `ServiceTags`、`MetricAggregator`（按 key 聚合 count/sum，超过基数上限丢弃并计数）；`ProcessStats` 输出观测值。
  - 验收：MEM-03、F-02。
  - 证据：`cargo test -p pandion-pipeline` → `interner_is_bounded_and_counts_hits`、`service_tags_and_metric_series_are_bounded`、`processors_split_and_extract_service_tags` 通过。

- [x] **P3-005 Fanout 与引用计数 ACK**（2026-12-15）
  - 交付：`Fanout<F>` 固定输出列表，逐输出 `Result<(), Backpressure>`；`Ack` 以原子计数统计 acked/nacked/remaining/complete；`FanoutReport` 汇总成功/失败并仅在所有目标应答后 `complete=true`；输出失败计入 NACK（尚未接入上游源端重试，保留接口）。
  - 验收：REL-02。
  - 证据：`cargo test -p pandion-pipeline` → `ack_completes_only_after_all_targets_answer`、`fanout_reports_deliveries_and_failures` 通过。

- [x] **P3-006 过载策略与指标**（2026-12-15）
  - 交付：满队列/关闭队列拒绝返回 `Backpressure`（入口映射 503/429）；`PipelineSnapshot` 聚合 accepted/rejected_full/rejected_closed/processed/handler_errors 与三队列快照；可选磁盘 spool 本版不做（明确 Reject 策略）；过载后消费释放容量可恢复提交。
  - 验收：REL-02、MEM-01。
  - 证据：`cargo test -p pandion-pipeline` → `overload_rejects_then_recovers`（满载拒绝计数=1，消费后再次提交成功，processed=2）通过。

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
