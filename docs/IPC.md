# OTLP 接入、进程间通信与相关选型

## 1. 进程内优先：不需要外部 IPC 库

- `pandion-server` 单进程内各阶段通过**固定容量、按字节记账的有界 channel/ring** 连接；池化 batch 所有权在阶段间移交，结束时归还 owner 池。
- Zenoh / iceoryx2 / rzmq **默认都不引入**；它们不解决常量内存，反而增加协议/拷贝/运行时开销。
- 只有拆进程（如 ingest 与 storage/query 崩溃隔离、独立扩缩）才需要进程间通信。

## 2. OTLP 入口形态

官方 OTLP 传输：gRPC（HTTP/2 + protobuf，默认端口 4317）与 HTTP（protobuf/JSON，默认 4318）；OTLP 规范不包含 ZMQ/共享内存。

### 2.1 首选：OTLP/HTTP（protobuf + JSON）

- 官方兼容、广泛支持（SDK 可配 `OTEL_EXPORTER_OTLP_PROTOCOL=http/protobuf`；OTel Collector 也可收发 OTLP/HTTP）。
- 运行时为每核 Tokio `current_thread`；HTTP/1.1 可用 hyper 1.x/axum（在每核 runtime + `LocalSet` 上），或 `pandion-runtime` 的 HTTP 抽象。禁止 multi-thread runtime；`h2`/`tonic` 不进入 ingest 热路径。
- 路由：`POST /v1/traces`、`/v1/metrics`、`/v1/logs`（可兼容自定义路径）；Content-Type 区分 protobuf/JSON；gzip/zstd 流式解压有界。
- 解析：`prost-build` 从 OTLP proto 生成消息类型（仅消息，不引入 tonic transport）；进入 `pandion-parse-otlp` 纯解析器（`PARSING.md`）。

### 2.2 OTLP/gRPC（4317）：v1 不做

- **决策（A-OTLP2）**：v1 只支持 OTLP/HTTP 4318；发送端/Collector 需改发 HTTP。文档明确说明，不提供 4317 监听。
- gRPC = HTTP/2 + HPACK + 流控 + protobuf 服务方法（`TraceService.Export` 等）。`tonic`/`h2` 依赖 Tokio，虽然可跑在每核 `current_thread`，但会扩大热路径与依赖面，v1 不引入。
- 未来若必须支持：在**独立线程 + 独立 `current_thread` runtime** 中运行 tonic 监听器，不进入 ingest 主循环；需 HTTP/2 安全/边界测试与常量内存验证。
- Note: gRPC over **UDS** 仍是 gRPC/HTTP2，只是传输从 TCP 换成本机 Unix Domain Socket；不改变上述隔离要求。

### 2.3 Rust OTLP 生态备忘

- 官方 `opentelemetry-rust`：客户端 SDK + `opentelemetry-otlp`（gRPC tonic / HTTP reqwest 等；面向 exporter，不是接收端）；`opentelemetry-proto` 提供 OTLP 类型（可仅取消息类型避开 tonic）。
- **Rotel**：Rust 实现的 Collector 替代品（非官方），架构为 `Receiver -> bounded channel -> Pipeline<T> (per signal) -> Processors -> NestedBatch -> Fanout -> Exporters`，带引用计数 ACK/背压；但实现基于 Tokio/tonic/hyper。仅借鉴其 pipeline/batch/ACK/背压设计，不直接复用其 runtime。
- **OTel-Arrow (OTAP)**：官方孵化方向，Arrow 列式遥测 + Arrow IPC over gRPC（Rust `otap-dataflow` 引擎，thread-per-core、零拷贝 OTLP↔OTAP 转换）；未来若跨 collector 大流量可参考，但当前 incubating，且依赖 gRPC/Tokio 生态；入站仍保持 OTLP/HTTP。

## 3. 拆分进程时的 IPC 选型

| 方案 | 适用 | 约束/备注 |
|---|---|---|
| 无（进程内 channel） | 单二进制部署（默认） | 最符合常量内存；推荐 |
| UDS + 自有 length-prefixed 帧 | 同机独立进程，简单流式传输 | 同步/epoll 可实现；需版本/校验/背压；socket 权限、残留文件清理 |
| OTLP/HTTP 或 gRPC over UDS | 与标准工具/其他进程互通 | OTLP/HTTP 可直接实现；gRPC/UDS 需 HTTP/2 实现或 tonic（独立 runtime） |
| **iceoryx2** | 同机 Rust 多进程、极大 payload、多消费者零拷贝 | 同步 API、无 async runtime；Rust 原生；共享内存固定池，需配置样本上限/背压；pre-1.0；仅本机、无网络 |
| **Zenoh** | 跨机/多节点、动态发现、query/reply、云边汇聚 | Rust 原生但内部依赖 Tokio；SHM 仅本地优化；单机小部署通常过重 |
| **rzmq** | 需要 ZMQ PUB/SUB、PUSH/PULL 等 socket 语义 | 纯 Rust ZMQ 但基于 Tokio；无 ZMQ 语义需求时无必要 |
| Rotel 等独立 collector | 复用现成 OTLP 前端 | Rotel 是 Tokio 实现；引入独立进程会增加一跳与重复 batch 内存；仅作参考 |
| Mojo | 不适用 | 浏览器/能力安全 RPC，不是遥测数据分发框架 |

结论：**单进程 + 有界内存通道** 是默认；需要多进程时先考虑 UDS；同机零拷贝大 payload 才考虑 iceoryx2（固定池）。Zenoh/rzmq 只在确有跨机/ZMQ 需求时重新评估，且必须隔离其 Tokio 依赖。
