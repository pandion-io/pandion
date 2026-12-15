# AGENTS.md — pandion

## 项目概述

`Pandion`（以鹗/鱼鹰命名）是 `duckparq` 的 Rust 重写，追求极致性能和**常量内存**。它接收 OTLP / Datadog 遥测，经有界流水线写入 Parquet + DuckLake catalog（本地或 S3），并提供 REST 查询、Web 仪表盘与只读 MCP 访问。

## 必须遵守的不变量

1. **全 Rust 后端**：不引入 Go，不新增第二套后端构建系统；后端统一由根 Cargo workspace 构建。前端构建可沿用现有方案。
2. **常量内存是硬要求**：任何队列、缓存、批处理、任务/连接数都按字节或固定上限约束；禁止 unbounded channel、每条消息 spawn task、全局无界缓存。详见 `docs/MEMORY.md`。
3. **运行时**：默认不使用 Tokio multi-thread work-stealing。优先 thread-per-core 共享无关模型；若使用 Tokio，只能用每核独立 `current_thread` runtime（`LocalSet`/`LocalRuntime`），且阻塞工作放固定专用线程。详见 `docs/RUNTIME.md`。
4. **解析分离**：transport/分帧、协议解析、canonical schema、pipeline、storage/query 分离。`pandion-parse-*` crate 必须是纯同步、无网络/无 runtime/无存储依赖、有界的解析器；协议类型不得越过 parser 边界进入 pipeline/storage。详见 `docs/PARSING.md`。
5. **热路径零/低分配**：解码直接写 pool 中的 Arrow builders；跨线程只移交池化对象所有权并回收到 owner 核；批结束整体 reset；热路径尽量不调用全局分配器。非 glibc 分配器（mimalloc/jemalloc）是辅助，不替代池化与有界设计。
6. **背压优先**：超载时返回 OTLP `RESOURCE_EXHAUSTED` / HTTP 429/503 或写入固定大小磁盘 spool；禁止用无界内存吸收突发。
7. **存储/查询有界**：Parquet row group、批大小、S3 multipart 并发、DuckDB `memory_limit`、查询并发、结果流式输出必须有上限；排序/聚合允许 spill 到磁盘。
8. **crate 组织**：根仓库只拥有 workspace manifest、`Cargo.lock`、文档、部署与集成测试；每个 `crates/*` 独立仓库（git submodule）。依赖图保持无环，`pandion-core` 不依赖其他 pandion crate。详见 `docs/WORKSPACE.md`。
9. **行为兼容基线**：参考 `../duckparq`（Go）的 REST 契约、认证/权限模型、DuckLake zero-LIST 布局、运行时设置存 DB 等不变量；具体迁移/兼容决策见 `docs/OPEN_QUESTIONS.md`。
10. **文档同步**：修改架构、内存模型、crate 边界或运行时策略时，同步更新 `docs/`。

## 目录结构

- `docs/` — 设计文档（单一事实来源）
- `crates/` — workspace 成员；每个目录是一个独立 crate 仓库（submodule）
- 根 `Cargo.toml` — workspace 配置

## 常用命令

```bash
git submodule update --init --recursive   # 远端建立后
cargo check --workspace
cargo test --workspace
cargo fmt --all -- --check
cargo clippy --workspace --all-targets
```

## 设计速查

- **数据流**：transport bytes → parser（纯）→ canonical Arrow batch（池化、有界）→ 有界字节队列 → processors → Parquet writer + catalog commit → DuckDB 查询。
- **进程模型**：单进程优先；进程内用有界 channel，不需要外部 IPC 库。拆进程时同机优先 UDS/OTLP 或 iceoryx2（同步、固定 SHM 池），跨机才考虑 Zenoh（注意 Zenoh/rzmq 内部依赖 Tokio）。
- **OTLP**：优先 OTLP/HTTP（protobuf/JSON），服务端只用 `prost` 生成的消息类型；`opentelemetry-otlp` 是客户端 exporter，不用于接收端。`tonic`/`h2` 依赖 Tokio，严格无 Tokio 时暂不支持 gRPC 4317。Rotel 仅作架构参考（其 pipeline 基于 Tokio）。
