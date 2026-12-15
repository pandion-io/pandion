# 总体设计

## 1. 目标与非目标

**目标**

- Rust 重写 `duckparq`：单一 Cargo workspace，无 Go / 无第二套后端构建链。
- 极致性能：解析一次、列式表示、零/低拷贝、减少分配与系统调用。
- **常量内存**：进程工作集有硬上限，与流量和运行时长无关；超载时背压/拒绝/有界落盘。
- 保留产品能力：OTLP + Datadog 接收、批量提交、DuckLake/Parquet 存储（本地或 S3）、REST 查询、Web 仪表盘、只读 MCP、认证与设置。

**非目标**

- 不做通用 OTel Collector（不追求完整 receiver/processor/exporter 生态）。
- 不做多租户大规模分布式数据库；目标是个人/小部署（2–3 个项目、单 VPS 或 Railway/Fly）。
- 不要求跨机分布式总线；单进程优先。
- 不为了“纯 Rust”而放弃必要的成熟组件，但引入 C/C++ 构建（如 DuckDB）需明确记录并评估（见 `STORAGE.md`、`OPEN_QUESTIONS.md`）。

## 2. 核心架构

```
OTLP/HTTP (protobuf/JSON) ─┐
Datadog HTTP ──────────────┼─> pandion-ingest（transport/路由/认证/分帧）
（未来：File/Fluent 等）    │        │ raw bytes + 已解压流（有界）
                            │        ▼
                            │   pandion-parse-*（纯解析器，有界）
                            │        │ canonical Arrow RecordBatch
                            │        ▼
                            │   pandion-pipeline
                            │     ├─ 有界字节队列（budget 记账）
                            │     ├─ processors（batch 内 interning、过滤、签名）
                            │     └─ NestedBatch 按条数/字节切分
                            │        │
                            │        ▼
                            │   pandion-storage（独立 writer 线程）
                            │     ├─ Parquet 流式编码（固定 row group）
                            │     ├─ 本地写 / S3 multipart 上传（专用上传线程）
                            │     └─ DuckLake catalog 单线程提交
                            │        │
                            │        ▼
                            │   Parquet 日分区 + catalog（本地/S3）
                            │        │
                            │        ▼
                            └─> pandion-query（固定并发；DuckDB memory_limit + spill；流式返回）
                                      │
                                      ├─ REST API（每核 current_thread runtime + axum/tower 或 pandion-runtime HTTP）
                                      ├─ MCP（pandion-mcp 经 REST，只读）
                                      └─ 静态 Web UI
```

## 3. 保留的 duckparq 行为基线

来自 `../duckparq/AGENTS.md`：

1. **零外部 DB 服务**：查询/存储状态在嵌入式 DuckLake catalog + 本地/S3 Parquet；auth/settings 在本地嵌入式 **Turso**（SQLite 文件格式兼容）。
2. **热路径非阻塞**：ingest 只写入有界 buffer/流水线；flush 由独立 writer 按 batch/时间触发。
3. **DuckLake zero-LIST 布局**：按 `(year(ts), month(ts), day(ts))` 分区，查询剪枝依赖本地 catalog 元数据，不做 S3 LIST。
4. **S3 供应商中立**：S3/R2/Tigris/MinIO；配置使用 `PANDION_S3_*`（不兼容旧 `DUCKPARQ_S3_*`）。
5. **运行时设置存 DB**：flush/buffer、retention、compaction、session TTL、UI refresh 等是 `app_settings` 行，可热更新，不由环境变量控制（环境变量只放基础设施地址/路径/S3/CORS 等）。
6. **认证/权限**：单管理员（Argon2id）；ingest key (`dpq_`) 只写；agent key (`dpqa_`) 只读且只能 `GET` 查询路由 / `POST /api/v1/query`；`/mcp` bearer-only 并重新进入 REST 鉴权。
7. **查询契约**：见 `../duckparq/docs/{trace,log,metrics}-api.md`、`mcp.md`；Web 用 uPlot，列式数组、清理实例。

## 4. 设计原则

1. **解析分离**（`PARSING.md`）：transport ≠ parser ≠ canonical schema ≠ pipeline ≠ storage。
2. **入站即列式**：OTLP 解码后直接写 `arrow-rs` builders，pipeline/storage/query 共用列式表示，避免中间 owned 对象树。
3. **每核运行时**（`RUNTIME.md`）：Tokio 每核 `current_thread` + `LocalSet`；任务不迁移、热路径 `!Send`、固定 buffer 池、跨线程只传池对象所有权；I/O 后端可插拔。
4. **所有内存有账本**（`MEMORY.md`）：队列/批/池/查询按字节配额；超限背压或拒绝；标准画像 2 vCPU / 1 GiB。
5. **重同步工作离开 I/O 线程**：Parquet 编码、S3 上传、DuckDB 查询在专用固定线程。
6. **官方兼容优先不牺牲可控内存**：OTLP/HTTP 4318 为标准入口；gRPC 4317 v1 不做（`ARCH-TODO A-OTLP2`）。
7. **数据访问只经网关**：所有 SQL 由 `pandion-gateway` 经 `dendro-parse` 解析并分类为 OLTP/OLAP/Reject；跨库 JOIN 禁止，由服务端两段式编排（`ARCHITECTURE.md §11`）。
8. **先测量再优化**：先用每核 runtime 最小骨架验证 RSS 平稳，再评估 io_uring 后端、自定义解码器、PGO 等。

## 5. 已决与开放

已决：运行时 C（每核 `current_thread`）、DuckDB+DuckLake v1、OTLP/HTTP 优先、Turso `turso_core`、无旧数据兼容、Web 独立子模块、Windows Tier 1。

开放项见 `OPEN_QUESTIONS.md`，主要包括：S3 客户端选型、Turso 接入原型、Windows DuckDB 构建、wasm/wisp 是否落地、io_uring 可选后端、DogStatsD 范围。
