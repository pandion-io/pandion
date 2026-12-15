# 平台支持（PLATFORMS）

- 状态：v1（2026-12-15，与 A-PLAT1 / A-IO1 同步）
- 关联：[RUNTIME.md §4](RUNTIME.md)、[ARCH-TODO A-PLAT1/A-IO1](../ARCH-TODO.md)、[ACCEPTANCE.md PLAT-01/02](ACCEPTANCE.md)

## 1. 支持级别

| 级别 | 平台 | 说明 |
|---|---|---|
| Tier 1 | Linux x86_64（glibc/musl） | 默认部署；epoll；io_uring 可选 |
| Tier 1 | Windows x86_64（MSVC） | 构建 + 测试 + 基础 e2e；IOCP |
| Tier 2（实验） | `wasm32-wasip2` / Wisp | 仅 transport/ingest 子集，不含 DuckDB/Turso/查询引擎 |
| 测试 | 所有平台 | `sim` 内存传输后端 |

验收证据：PLAT-01、PLAT-02。

## 2. Windows（Tier 1）

已落地/验证（2026-12-15）：

- GitHub Actions `windows-latest` 执行 `cargo test --workspace`，覆盖：
  - `pandion-runtime` 每核 `current_thread` runtime + `LocalSet`；
  - `native::TcpListener`（Tokio/mio IOCP）监听、连接、半包、回显、断连契约测试；
  - `CorePool` 固定线程命名/关闭、`serve_listener` 连接上限与取消；
  - `pandion-core` 预算/错误/限制、`pandion-server` 配置 CLI。
- Tokio/mio 在 Windows 使用 IOCP；平台差异全部收敛在 `pandion-runtime`，`pandion-ingest` 不直接依赖。

Windows 设计注意点：

- **路径**：数据目录由 `--data-dir` / `PANDION_DATA_DIR` 显式指定；默认相对路径 `pandion-data`。不使用 Unix 路径语义；需要时用 `std::path::PathBuf` 拼接。临时/spill 目录推荐放在数据目录下或 `%TEMP%`。
- **信号/关闭**：主进程监听 Ctrl-C（`tokio::signal::ctrl_c` 或等价）；Windows 无 SIGTERM 语义，控制台关闭以 CTRL_CLOSE_EVENT 处理；优雅关闭流程与 Linux 一致（停止 accept → 有界排空 → catalog 提交 → join 线程池）。
- **控制台/日志**：日志写 stderr；生产环境可重定向到服务管理器；不假设 ANSI 终端。
- **文件 I/O**：socket 走异步 IOCP；文件/Parquet/S3/Turso/DuckDB 都在固定专用 `std::thread` 中用同步 API（`std::fs`/同步客户端），避免 Tokio 异步文件在 Windows 的线程池开销。
- **文件系统语义**：rename 覆盖、文件共享/删除语义与 Linux 不同；原子提交使用“写临时文件 → rename”并处理目标存在时的替换；S3 仍是主数据面。
- **DuckDB/DuckLake**：`duckdb` crate bundled 构建需要 MSVC + CMake；extension 需离线放置并在启动时 `LOAD` 本地路径。Windows 构建与加载验证跟踪在 `TODO.md` P5-007，不阻塞运行时/I/O 层验收。

## 3. Linux（Tier 1）

- 默认 `native` 后端 = Tokio/mio（epoll）；`uring` 为可选优化后端，v1 不阻塞正确性。
- 容器/seccomp 可能禁用 io_uring：`native` 必须始终可用；启用 `uring` 时失败回退或启动报错需可配置。
- CPU 亲和（可选）先测量再启用；不要默认绑核（容器/Windows 行为不同）。
- 生产构建可启用 PGO（见 P7-003/PERF-03）。

## 4. wasm / Wisp（Tier 2，实验）

- wasm 目标只承担 transport/ingest 子集或客户端；不包含 DuckDB/DuckLake/Turso 查询引擎（见 A-QRY1）。
- 候选后端：
  - `wasi:http`（`wasm32-wasip2` + `wstd`）用于组件化 HTTP 入口；
  - Wisp-over-WebSocket 用于浏览器/边缘代理 TCP 流。
- 两者都不进入原生 `pandion-server` 热路径；是否落地由产品需求决定，不影响 v1 验收。

## 5. 测试用 `sim` 后端

- 在所有平台可用，非条件编译。
- 固定容量 duplex 流；支持半包、慢消费者背压、断连、注入 EOF/写失败、监听队列过载。
- 协议/管线测试优先在 `sim` 上确定性地运行，再对 `native` 跑同一套契约测试。
