# 参考实现与复用清单

- 状态：v1（2026-12-15）
- 关联：[ARCHITECTURE.md §19](ARCHITECTURE.md)、[ARCH-TODO A-REF1](../ARCH-TODO.md)
- 原则：**只复用与“每核 Tokio/常量内存/许可兼容/长期可维护”相容的部分**；每个依赖都要写明“取什么、不取什么、为什么”。

## 总表

| 上游 | 性质 | 我们取什么 | 我们不取什么 |
|---|---|---|---|
| [opentelemetry-rust](https://github.com/open-telemetry/opentelemetry-rust) | 官方 SDK/API/OTLP exporter（Apache-2.0） | `opentelemetry-proto` 的消息类型与语义约定；字段/单位/边界语义 | `opentelemetry-otlp` 作为服务端接收器（它是客户端 exporter，带 tonic/reqwest/Tokio）；旧 jaeger/zipkin exporter |
| [otel-arrow](https://github.com/open-telemetry/otel-arrow) | 官方 OTAP：Arrow 列式遥测（Apache-2.0） | OTAP 数据模型/Arrow schema 思路、OTLP↔Arrow 转换语义、基准方法 | 现阶段直接依赖整个 `otap-dataflow` 引擎（孵化期、gRPC/Tokio 生态） |
| [weaver](https://github.com/open-telemetry/weaver) | 语义约定 registry/校验/codegen/live-check（Apache-2.0） | 开发与 CI：registry 校验、codegen（属性/文档）、live-check 对 OTLP 流做一致性检查 | 作为运行时依赖；在热路径跑校验 |
| [Rotel](https://github.com/rotel-dev/rotel) | Rust OTel Collector 替代品（Apache-2.0） | 有界 pipeline、`NestedBatch` 按记录切分、引用计数 ACK、flush/背压设计 | 直接依赖（Tokio/tonic/hyper）；OTLP owned 对象模型 |
| [opentelemetry-rust-contrib](https://github.com/open-telemetry/opentelemetry-rust-contrib) | 官方 contrib 包（Apache-2.0） | resource detectors（若做自身遥测）；propagators 参考 | Datadog exporter（0.20.1 后已弃用并于 2026-08 移除）、ETW/user-events（Windows）、框架 instrumentation（面向应用而非服务端） |
| [dendro-parse](https://github.com/dendrodb/dendro-parse) | 自有 SQL 解析器（Apache-2.0） | 数据访问层解析 SQL、AST schema 版本化 | 绕过它直接执行 SQL；在网关外使用引擎连接 |
| [rust-perf-lint](https://github.com/coreseekdev/rust-perf-lint) | 性能/lint 工具箱（submodule） | clippy 规则集、PERF/ARCH AST lints、perf-guard 布局/arena、type-size audit、alloc probe、flamegraph | 在运行时依赖；把 lint 当性能证明 |
| [Turso](https://github.com/tursodatabase/turso) | Rust 嵌入式 SQL（SQLite 兼容，MIT） | 元数据/认证/设置存储；仅 `turso_core`（无 Tokio） | 旧 SQLite 文件迁移；`turso` 高层 crate 的 Tokio 依赖进入 reactor |
| [DuckDB](https://github.com/duckdb/duckdb-rs) | 嵌入式分析引擎（MIT） | OLAP 查询 + DuckLake（初期）；`memory_limit`/spill | 把引擎句柄暴露给上层；在其上做未受限查询 |
| rzmq / Zenoh / iceoryx2 | 消息/IPC 库 | 仅在多进程/多机需求成立时重新评估：同机零拷贝选 iceoryx2；跨机才考虑 Zenoh | 单进程默认引入（增加协议/拷贝/运行时开销） |

## 详述

### opentelemetry-rust

- 官方实现：API/SDK + OTLP exporters。2026-10 的 0.33.1 起，OTLP 的 Logs/Metrics exporter 为 Stable，Traces exporter 仍为 Beta。
- OTLP 接收端需要的是**消息类型**，不是 exporter：用 `prost-build` 从 OTLP proto 生成，或只取 `opentelemetry-proto` 的消息模块，绕开 tonic transport。
- 若未来做 Rust 客户端（`pandion-mcp` 之外的出站遥测），可在客户端侧使用官方 exporter；服务端不引入其运行时。
- `opentelemetry-otlp` 的 HTTP 路径基于 reqwest/hyper，gRPC 路径基于 tonic，都依赖 Tokio：服务端不引入；v1 只做 OTLP/HTTP 收包。

### otel-arrow（OTAP）

- OTAP 把 OTLP 的层级数据转成 Arrow record batches，以 Arrow IPC over gRPC 传输；官方 Rust `otap-dataflow` 引擎采用 thread-per-core、共享无关、零拷贝 OTLP↔Arrow 路径，仍在孵化。
- 可复用的是**数据模型与 schema 语义**：resource/scope/记录的关系、属性表示、列式批的处理方式；以及“入站 OTLP、边界转换一次、内部列式”的设计。
- 不直接依赖的原因：孵化期 API 变化、gRPC/Tonic 生态、完整引擎偏向独立进程/Dataflow 运行时；我们只需其中的 schema/转换思想。
- 后续如果引入 OTAP 入口，应保留 OTLP/HTTP 兼容，并把 OTAP 限制在边缘转换。

### weaver

- 用途：开发/CI 期治理语义约定（registry check/resolve/diff/generate/live-check/emit/mcp）。可用 `mise`、Docker 或 release binary。
- 建议：在 CI 中对 canonical schema 的属性命名/单位做 registry 校验；用 `weaver registry live-check` 对真实 OTLP fixture 做一致性检查（可配合 `weaver-live-check-start/stop` GitHub Action）。
- 不把 weaver 链进运行时二进制。

### Rotel

- 架构（供借鉴）：
  - `Receiver → OTLPOutput(bounded) → Pipeline<T>（每信号）→ Processors → NestedBatch → Fanout → Exporters`
  - `NestedBatch` 按内部 span/log/datapoint 数计大小，可在大请求超限时按 scope/record 拆分；
  - `MessageMetadata` 用 `Arc<AtomicU32>` 引用计数，所有 exporter ACK 后才回源确认；
  - FlushBroadcast/`SIGUSR1` 强制 flush；
  - 背压来自有界 channel 与批处理。
- Rotel 用 Tokio task + tonic/hyper；我们的 pipeline 借鉴其语义，但用固定线程/池/字节预算实现，不复制其运行时。
- 它的 CLI/env 配置（无 YAML）也值得参考：我们保留 DB 运行时设置 + env 基础设施的分层。

### opentelemetry-rust-contrib

- 现存 crate 大多是**应用侧**：`opentelemetry-instrumentation-actix-web`、`-tower`、AWS/Stackdriver/Geneva/ETW/user-events exporters、resource detectors、contrib propagators。
- 对服务端的价值有限：
  - resource detectors：若自身遥测需要探测 host/process/k8s 资源属性，可选择性使用；
  - propagators：只在作为客户端出站时有用；
  - Datadog exporter：已弃用/移除（迁移到 Datadog 的 `dd-trace-rs`），不能作为服务端 Datadog 兼容入站解析的依据；Datadog 入站需要自己实现 wire 解析（现有 Go 版作为行为 oracle）。
- ETW/user-events 是 Windows 专用；Pandion 支持 Windows Tier 1，但自身遥测不引入 ETW（保持跨平台最小面）。

### dendro-parse

- 自有 SQL 前端：从上游 `.y/.yy` 文法生成 Rust 解析器（goyacc/pg_query.rs 模式），当前支持 pg/mysql/sqlite，输出通用 parse tree + 方言 AST；无 I/O、无引擎依赖。
- 它以独立 workspace 维护（`vendor/dendro-parse` submodule），依赖 `dendro-ir` 的固定 git rev；消费方需同时钉 git rev 与 `AST_SCHEMA_VERSION`。
- 缺口：**尚无 DuckDB 文法**。网关短期以 SQLite 方言解析元数据查询；分析查询用公共子集保守解析，无法确定就拒绝并建议，不猜测执行。
- 上游 TODO（在 dendro-parse 仓库中跟踪）：DuckDB 方言、分类所需的 AST 稳定接口、性能基准（大 SQL 文本）。

### rust-perf-lint

- 四层：
  - L1 clippy 配置（禁止 `Rc`/`Arc`/`RefCell`/SipHash HashMap/`LinkedList`/`Box::leak`/`BufRead::lines`/`dbg!`/`eprintln!` 等；`result_large_err`、`trivially_copy_pass_by_ref` 等）；
  - L2 AST 检查（PERF001–020、ARCH001–012，含 sibling module cycles、layering、hub modules、scattered impls、long files、real-clock tests 等）；
  - L3 `perf-guard`：cache-line/stack 布局断言、`CacheLineAligned<T>`、drop-freed `DenseArena`/`PoolArena`/`StringArena`；
  - L4/L5：type-size audit、alloc probe、flamegraph、A/B 对比脚本。
- 集成：根 `perf-lint.toml` 分层；CI 先 report，建立 baseline 后 enforce；suppression 必须带理由并入索引。
- 注意：它是工具/外部 checkout，运行时不能依赖；CI 中按上游建议从干净 checkout 运行，避免“工具自身被篡改”误报。

### Turso

- Rust 重写的 SQLite 兼容嵌入式数据库（MIT），SQLite 文件格式兼容；支持 MVCC 并发写（`BEGIN CONCURRENT`）、CDC、向量函数。
- Rust API：
  - `turso` 高层 crate（当前 0.9.0-pre.10）是异步 API，依赖 Tokio（`tokio = { features = ["full"] }`）、reqwest 等；
  - `turso_core` 不依赖 Tokio（使用 `polling` reactor，io_uring 可选），更符合本项目约束。
- 计划：固定版本；仅 `turso_core` + 薄适配层跑在固定 metadata 线程；`turso` 高层 API 不进入 reactor。COMPAT-02 验证空库初始化、schema 升级、事务、单写者并发与备份/恢复；**不迁移旧 SQLite 文件**。
- 已知限制（随版本变化，以其 `COMPAT.md` 为准）：无多进程访问、无多线程、无 savepoints/triggers/views/vacuum 等，需逐项确认对我们 schema 的影响。

### rzmq / Zenoh / iceoryx2（暂不引入）

- 单进程不需要外部 IPC；进程内有界通道更符合常量内存。
- 若未来拆进程：同机优先 UDS/OTLP；同机零拷贝大 payload 才考虑 iceoryx2（同步 API、固定共享内存池）；Zenoh 跨机但内部依赖 Tokio，需隔离。
- 参考 [IPC.md](IPC.md)。
