# 待拍板事项

1. **项目名称（已定）**
   - **Pandion**：取自鹗/鱼鹰（*Pandion haliaetus*），源自希腊神话雅典国王 Pandion，经拉丁学名使用；暗示从高处精准观测微小细节，并延续 duck 的水鸟意象。
   - 根目录/workspace/crate 前缀统一为 `pandion-*`。

2. **运行时路线**
   - A：自写同步状态机 + `mio`/epoll + std 线程（无 async runtime，内存最可控，开发量大）。
   - B：`compio`（io_uring thread-per-core，无 Tokio；注意每 I/O 请求堆分配与 sandbox 禁用 io_uring 的回退）。
   - C：Tokio 但仅每核独立 `current_thread` runtime（`LocalSet`/`LocalRuntime`/Pingora no-steal 模式），严禁 multi-thread work-stealing；需接受仍带 Tokio 依赖。
   - 建议：先 A/B 做最小骨架验证 RSS；C 作为生态回退。最终由原型压测决定。

3. **查询引擎与 DuckLake 兼容**
   - A：保留 DuckDB（`duckdb` crate）+ DuckLake extension；兼容现有数据/查询语义，但构建内部出现 CMake/C++（由 Cargo 驱动），需验证 Docker/CI 与 extension 运行时加载。
   - B：自研/纯 Rust 查询与 catalog（放弃或后补 DuckLake 兼容）；DataFusion 当前依赖 Tokio，与无 Tokio 约束冲突，需评估是否调整约束或自研受限查询。
   - 是否必须原地读取/迁移现有 `duckparq` DuckLake catalog 与 S3 数据？

4. **OTLP/gRPC（4317）**
   - 第一阶段只做 OTLP/HTTP（4318，protobuf/JSON）+ Datadog HTTP？
   - 还是必须兼容 gRPC 入口（则需自实现最小 h2c unary 或采用 Tokio 路线以用 tonic）？

5. **OTLP 解码实现**
   - 先用 `prost`（`prost-build` 生成消息）解码后写 Arrow，验证分配与吞吐；
   - 是否需要进一步自研 streaming protobuf 解码器直接写列式 builder？以基准为准。

6. **S3 客户端**
   - 严格无 Tokio：`aws-sigv4` + `ureq`/`rustls` 阻塞上传，或自写 S3 REST multipart；
   - 允许 Tokio 时再评估 `object_store`。

7. **元数据存储（已定）**
   - 采用 **Turso**（`tursodatabase/turso`，Rust 重写、SQLite 兼容、MIT）替代 SQLite；优先 `turso_core`（无 Tokio）+ 固定 metadata 线程，`turso` 高层 crate 的 Tokio 依赖不得进 reactor。
   - 待验证：现有 `duckparq_auth.db` 直接打开/迁移、事务/并发行为、已知限制（无 savepoints/triggers/views 等）对 schema 的影响 → COMPAT-02。

8. **SQL 网关与 `dendro-parse`**
   - 所有 SQL 经 `pandion-gateway`：`dendro-parse` 解析（当前 pg/mysql/sqlite 文法，**无 DuckDB 文法**）→ 语句类型/目标表/形状分类 → OLTP(Turso) / OLAP(DuckDB) / Reject。
   - 待定：DuckDB 文法补齐（推动上游）、低置信度语句只给建议不执行、跨库 JOIN 禁止（服务端两段式编排）、agent key 只读。
   - 参考 ARCH-TODO A-GW1/A-GW2/A-GW3。

9. **crate 远端与命名空间**
   - GitHub org `pandion` 已存在（https://github.com/pandion），`pandion-labs` 也存在；`pandion-rs`、`pandiondev`、`pandion-io` 等命名空间目前空闲（2026-12 查询）。
   - **已定**：项目名保持 **Pandion**，GitHub org 使用 **`pandion-io`**，crate 仓库为 `pandion-io/pandion-core` 等。
   - 各 crate 仓库已创建为 public，并已转换为 submodule（SSH URL）。
   - 根仓库已在本地初始化并提交（分支 `main`），远端 `pandion-io/pandion` 尚未创建。

10. **前端与部署**
   - React/Vite/uPlot 前端保留在独立仓库/子模块/根目录？静态资源嵌入方式？
   - 部署形态（Docker/Compose/K8s/Railway、Lambda 等）与 io_uring 可用性。

11. **许可协议（已定）**
    - 采用 **MIT OR Apache-2.0** 双许可（Rust 生态惯例）；根仓库与各 crate 仓库均附 `LICENSE-MIT`、`LICENSE-APACHE`，Cargo `license` 字段为 `MIT OR Apache-2.0`。
