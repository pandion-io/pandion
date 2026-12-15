# 待拍板事项

> 已拍板项保留结论与日期；开放项按影响排序。决策细节见 [ARCH-TODO.md](../ARCH-TODO.md)。

## 已定

1. **项目名称与组织**
   - **Pandion**（鹗/鱼鹰，*Pandion haliaetus*）；GitHub 组织 `pandion-io`；crate 前缀 `pandion-*`。
   - 根仓库 `pandion-io/pandion`；各 crate 为独立 public 仓库 + submodule。

2. **运行时（A-RT1，2026-12-15）**
   - **Tokio 每核独立 `current_thread` runtime + `LocalSet`/`LocalRuntime`**；禁止 multi-thread work-stealing。
   - 热路径 `!Send`；阻塞工作走固定 `std::thread` + 有界 channel；禁止 `spawn_blocking` 常驻工作。

3. **标准资源画像（A-MEM1）**
   - **2 vCPU / 1 GiB RSS**；`BudgetLedger` 默认按此校准；small/dev 画像仅辅助。

4. **兼容范围（A-COMPAT1/A-COMPAT2）**
   - v1 **不兼容旧 `duckparq` 数据/catalog，不迁移旧 SQLite 元数据，不提供迁移工具**。
   - 只保证 Pandion 自身 DuckDB/DuckLake 格式与 Turso schema 的版本内兼容；Go 版冻结为差分 oracle/性能基线。

5. **查询引擎（A-QRY1）**
   - v1 保留 DuckDB + DuckLake extension，经 `pandion-query` trait 隔离；固定版本、`memory_limit`、固定 threads、temp spill。
   - **DuckDB/DuckLake 不能作为 Rust wasm module 编译/加载**；DuckDB-Wasm 是独立 Emscripten 工件，DuckLake Wasm 扩展可用性未成立。wasm 目标只覆盖 transport/ingest 子集。

6. **OTLP 入口（A-OTLP1/A-OTLP2）**
   - 第一阶段只做 **OTLP/HTTP 4318**（protobuf/JSON）+ Datadog HTTP。
   - **gRPC 4317 v1 不做**；未来作为独立监听器 + 独立 `current_thread` runtime 隔离。

7. **元数据存储（A-DB1）**
   - 使用 **Turso**，仅 `turso_core`（无 Tokio；Linux 可选 io_uring，Windows IOCP），固定 metadata 线程；`turso` 高层 crate 不进 reactor。
   - 版本固定（当前 `0.9.0-pre.10`）；不使用 savepoints/triggers/views 等未实现特性。

8. **前端（A-UI1）**
   - 独立仓库/submodule `pandion-io/pandion-web`（React + TypeScript + Vite + Tailwind + uPlot）；发布时静态嵌入 `pandion-server`。

9. **许可（A-LIC1）**
   - **MIT OR Apache-2.0** 双许可；根与各 crate 仓库附 `LICENSE-MIT`/`LICENSE-APACHE`。

10. **SQL 网关（A-GW1/A-GW2）**
    - 所有 SQL 经 `pandion-gateway`：`dendro-parse` 解析 → 语句类型/目标表/形状分类 → OLTP(Turso) / OLAP(DuckDB) / Reject。
    - 跨库 JOIN 禁止；服务端两段式编排；agent key 只读；低置信度只给建议不执行。

## 开放

11. **S3 客户端最终选型（A-STO1）**
    - 候选：`aws-sigv4` + `ureq`/`rustls`，或 `s3-wire` 一类精简实现。
    - 约束已定：feature-gate；启用后 stripped 增量 ≤ 2 MiB；默认构建不含 S3 依赖；MinIO/R2/Tigris 兼容。
    - 待 M4 体积/兼容性基准拍板。

12. **Turso `turso_core` 接入原型（A-DB1）**
    - 待验证：事务 API、错误类型、单写者并发、pre-1.0 稳定性、Windows 文件 I/O。
    - 影响：metadata 适配层形状与 schema 迁移策略。

13. **Windows 支持细节（A-PLAT1）**
    - 已定 Tier 1，但待验证：DuckDB/DuckLake 的 MSVC/CMake 构建、扩展加载、路径/信号/控制台差异。
    - CI 需要 `windows-latest` 矩阵；是否发布 Windows 安装包/容器待定。

14. **wasm/wisp 范围（A-IO1）**
    - 已定“仅实验性 transport，不含查询引擎”。
    - 待定：是否真的需要浏览器/边缘 transport；若需要，选择 `wasi:http` 还是 Wisp-over-WebSocket；不阻塞 v1。

15. **io_uring 可选后端（A-IO1）**
    - 设计目标但非硬依赖；v1 先保证 epoll/IOCP 正确性。
    - 待定：是否在 v1.x 引入 `uring` 后端，以及容器/seccomp 回退策略。

16. **DogStatsD / Collector 范围（A-OTLP3）**
    - DogStatsD（UDP）是否内建、或用 sidecar、或不做；Collector 仅作为可选兼容前端。

17. **MCP 传输**
    - 保持 stdio 代理（经 REST）；是否增加 HTTP/SSE MCP 传输待产品决策。

18. **PGO/发布构建**
    - 是否对所有 Tier 1 平台启用 PGO；Windows PGO 工具链与 CI 成本待评估。
