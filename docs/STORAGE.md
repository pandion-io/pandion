# 存储与查询

## 1. 数据表示

- 内部 canonical 表示：**Arrow columnar `RecordBatch`**（`arrow-rs`：`arrow-array` / `arrow-schema` / `arrow-select` 等），按 `Signal`（traces/metrics/logs）分 schema；`pandion-core` 定义 schema 与版本。
- 入口解析一次写 Arrow builders（池化、有界 batch）；pipeline 处理、Parquet 写出、查询共享列式表示，尽量减少行式 owned 对象与重复转换。
- 批上限同时受字节数/条数约束；Parquet writer 固定 row group 大小与 writer buffer；禁止在 writer 线程中无界积累 batch。

## 2. Parquet 与对象存储

- 编码：`parquet` crate（同步、无 Tokio）+ `zstd`（或可配 snappy/lz4）；直接流式写 row group。
- 分区/布局：保留 duckparq 的日分区思路（`year(ts), month(ts), day(ts)`），DuckLake zero-LIST：查询剪枝依赖 catalog 元数据，不做 S3 LIST。
- S3 兼容存储（S3/R2/Tigris/MinIO）：
  - 用**小体积阻塞客户端**：`aws-sigv4`（或自实现签名）+ `ureq`/`rustls`，或 `s3-wire` 一类精简实现；运行在专用固定上传线程池，并发与 in-flight part 数有界。
  - **不引入 `aws-sdk-*`/`object_store` 到默认构建**（Tokio 重依赖 + 体积大）。S3 能力用 Cargo feature gate；默认构建不编译 S3 依赖。
  - 体积预算（2026-07 release 对比，stripped）：`s3-wire` ≈ 1.4 MiB、`rust-s3` ≈ 3.1 MiB、`aws-sdk-s3` ≈ 9.2 MiB。目标：启用 S3 后增量 ≤ 2 MiB；`cargo bloat` 记录并棘轮（A-SIZE1）。
  - MinIO/R2/Tigris 兼容测试；multipart 分片大小/并发/排队有界。
- 本地盘：直接同步文件写，专用 writer 线程；必要时 `O_DIRECT`/fsync 策略按需求调优。
- 上传/提交顺序：Parquet 文件写完并上传成功后，单线程提交 catalog 元数据；同一时刻只允许一个 catalog commit，避免并发事务和内存堆积。

## 3. Catalog 与 DuckDB/DuckLake

v1 **保留 DuckDB + DuckLake extension**（A-QRY1 Accepted），接口经 `pandion-query` 隔离；纯 Rust/DataFusion 与 wasm 查询引擎延后。

### 3.1 v1 路线：保留 DuckDB/DuckLake

- 使用 `duckdb` crate（同步 API，无 Tokio）；在专用查询线程运行，配置 `memory_limit`、`threads`（固定）、`temp_directory`（允许 spill）。
- DuckLake extension 需在运行时 `LOAD`/`INSTALL`；需验证：
  - bundled DuckDB 版本与 DuckLake extension 的版本兼容/离线加载（镜像内预装 extension 文件或固定版本）；
  - 打包/CI：`duckdb` crate bundled 模式由 Cargo 调 CMake/C++ 编译 DuckDB——后端仍是单一 Cargo 构建入口，但需要 C++ 工具链；Linux 与 Windows（MSVC/CMake）都要验证。这是唯一可能引入的非 Rust 编译依赖（元数据已是纯 Rust 的 Turso）。
- 查询执行：单连接/固定连接池；查询并发信号量；结果流式按 batch 返回；禁止对大结果 `collect()`；超时/客户端断开取消查询。
- **wasm 结论（2026-12-15）**：DuckDB/DuckLake **不能**作为 Rust wasm module 编译/加载。DuckDB-Wasm 是独立的 Emscripten 构建，扩展必须是预编译 Wasm 扩展；`duckdb` Rust crate 不支持 `wasm32-*`，DuckLake 的 Wasm 扩展可用性未成立。v1 的 wasm 目标只覆盖 transport/ingest 子集，不覆盖查询引擎。若未来需要浏览器内查询，只能作为独立的、版本锁定的 DuckDB-Wasm 工件在 JS/Worker 中加载。

### 3.2 延后路线：纯 Rust 查询/目录

- 失去 DuckDB SQL 全功能/DuckLake 开箱兼容，需自研或适配：
  - **DataFusion**：Arrow 原生、内存池 + spill，但依赖 Tokio 异步执行/object store；v1 不采用。
  - 自研受限查询层：基于 `arrow-rs`/`parquet` 的扫描、谓词下推、简单聚合/排序（有界 spill）；或实现 DuckLake catalog 读取器（工作量大）。
- 仅在 DuckDB 路线出现不可接受的构建/部署问题时重新评估；届时需新的 ARCH-TODO。

## 4. Metadata、认证与设置（Turso）

- 管理员/会话/API key hash/设置项：存储于 **Turso**（`tursodatabase/turso`，纯 Rust、SQLite 文件格式兼容、MIT），替代 SQLite。
- **v1 使用原生 schema**（`schema_version` + 幂等初始化），不迁移旧 `duckparq_auth.db`（A-COMPAT2）。
- 接入方式：仅使用 `turso_core`（不依赖 Tokio，Linux 可选 io_uring、Windows 走 IOCP）+ 薄适配层，运行在固定 metadata 线程；`turso` 高层 crate 的 Tokio 依赖不进入 reactor。版本固定（当前 `0.9.0-pre.10`，pre-1.0 需谨慎升级）。
- 所有元数据 SQL 与遥测 SQL 一样经 `pandion-gateway`（`dendro-parse` 解析、OLTP/OLAP 分类、只读/允许表策略、参数绑定）。
- 已知限制（以其 `COMPAT.md` 为准）：无多进程访问、无多线程、无 savepoints/triggers/views/vacuum；schema 设计不得依赖这些特性。
- 密码哈希：`argon2`；会话/令牌：随机生成、hash 存储；权限不变量见 `DESIGN.md`。
- 设置热更新：DB 行存储，运行时通过 watch/原子快照通知各阶段；不要为设置轮询分配/派生无界任务。
- 认证/元数据查询放专用小线程（单写者），避免与 ingest/查询大内存阶段共享无界状态。

## 5. 查询 API 与内存

- Query REST API：在每核 `current_thread` runtime 上使用 axum/tower（禁止 multi-thread runtime），或复用 `pandion-runtime` 的 HTTP 抽象：
  - 请求体/查询范围/返回行数/时间范围有上限；
  - 结果按 batch 流式 JSON（或 Arrow/NDJSON）输出，边取边写，背压与客户端断开取消；
  - 并发查询数固定信号量；每个查询受全局查询内存池（DuckDB `memory_limit`）约束；超限返回明确错误或排队超时；
  - 大排序/大聚合/高基数 GROUP BY 走 spill 或拒绝，监控 temp 文件使用。
- Web UI：独立 `pandion-web` 子模块（React + TypeScript + Vite + Tailwind + uPlot），通过 REST 查询；发布时静态嵌入 `pandion-server`。
- MCP：`pandion-mcp` 只经 REST 访问（bearer-only，与现有契约一致），不依赖 storage/ingest/query 内部；实现为独立 stdio 二进制，同步阻塞 I/O。

## 6. 存储侧常量内存检查清单

- [ ] Parquet writer 固定 row group/缓冲，批大小有界，同一时刻 in-flight 批数量有界
- [ ] S3 multipart 分片大小/并发/排队有界，不在内存拼完整对象
- [ ] S3 依赖 feature-gate，启用后二进制增量 ≤ 2 MiB，`cargo bloat` 有记录
- [ ] 一次只提交一个 catalog 事务，失败重试有界队列
- [ ] DuckDB 查询内存硬上限 + temp spill + 并发信号量 + 流式结果
- [ ] 指标 series/属性基数上限；超限行为明确
- [ ] 检索/缓存/目录枚举不加载全量元数据到内存（分页/流式）
