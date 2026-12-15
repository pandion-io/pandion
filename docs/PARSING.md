# 解析分离设计

## 1. 核心原则

**传输、分帧、协议解析、规范化、流水线、存储/查询严格分层；解析器是纯的、有界的、无 I/O 的 `bytes -> canonical` 转换。**

1. **解析器不碰网络/runtime/存储**：`pandion-parse-*` 只依赖 `pandion-core`（以及 `prost`、`arrow` 等纯库），函数签名形如 `parse(request_bytes: &[u8], budget: &mut BatchBudget) -> Result<ParsedBatch, ParseError>` 或流式 decoder；不 `await`、不读 socket、不写 S3、不访问配置/认证。
2. **transport 与 parser 分离**：`pandion-ingest` / 未来 transport 负责 HTTP/1、TLS、路由、连接/请求大小限制、流式解压、认证、gRPC/分帧（若实现），只向 parser 交付 raw payload bytes/chunk；transport 不理解 OTLP 字段语义。
3. **协议类型隔离**：`prost` 生成的 OTLP message 类型只出现在 `pandion-parse-otlp` 内部；Datadog JSON 类型只出现在 `pandion-parse-datadog` 内部。越过 parser 边界的一律是 `pandion-core` 的 canonical 类型 / Arrow RecordBatch。
4. **Canonical schema 单一来源**：`pandion-core` 定义 canonical schema（spans/metrics/logs 的 Arrow schema、字段映射、时间单位、resource/scope 归属、属性编码、Signal 枚举），所有 parser、processor、storage、query 共用；schema 变更需版本化并更新测试。
5. **解析一次**：入口解析一次直接写入 canonical Arrow builders；不在 pipeline/storage 中重新解析原始 payload；除显式保留的 opaque pass-through 路径外，不构造完整 OTLP owned 对象树再转换。
6. **解析与语义处理分离**：parser 只负责语法 decode + 到 canonical 结构的规范化（字段映射、类型/时间单位规范化）；过滤、属性改写、采样、聚合、基数控制等在 `pandion-pipeline` processors 中，只操作 canonical batch。
7. **有界与可失败**：parser 接收明确大小上限与预算；拒绝超限输入（返回带 offset/原因的类型化错误）；永不 panic；不信任长度前缀/嵌套深度，防止解压炸弹/递归攻击。
8. **独立测试与版本化**：每个 parser crate 独立测试：官方示例/golden fixtures、与参考 OTLP 编码的兼容测试、fuzz、畸形/超大输入测试、属性/单位边界测试。

## 2. 数据流

```
socket bytes
  │  transport：连接限制、读取、HTTP/1 解析（或未来 gRPC framing/解压）
  ▼
decompressed payload stream（有界缓冲）
  │  framing：Content-Type/路径选 parser；如需长度前缀/分帧由 transport 处理
  ▼
pandion-parse-<protocol>（纯同步、有界、流式/整包）
  │  直接写 pool 中 Arrow builders
  ▼
CanonicalBatch（pandion-core：Signal + RecordBatch + metadata + byte accounting）
  │
  ├─> pandion-pipeline（processors / batching / backpressure）
  ├─> pandion-storage（Parquet writer）
  └─> pandion-query（读取已落盘数据）
```

## 3. 协议支持顺序（建议）

| 顺序 | 入口 | Parser crate | 说明 |
|---|---|---|---|
| 1 | OTLP/HTTP protobuf (`application/x-protobuf`) | `pandion-parse-otlp` | 标准 OTLP/HTTP，`Export*ServiceRequest`；用 `prost` 生成消息类型（不引入 tonic/transport） |
| 1 | OTLP/HTTP JSON (`application/json`) | `pandion-parse-otlp` | OTLP JSON 映射；复用同一 canonicalization 层 |
| 1 | Datadog HTTP（traces/metrics/logs 兼容入口） | `pandion-parse-datadog` | JSON/serde 流式解析，直接产出 canonical batch |
| 2 | OTLP/gRPC（HTTP/2）：待决 | `pandion-parse-otlp`（复用消息解析） | 仅当 HTTP/2 传输方案确定（见 `IPC.md`）；transport 负责 5 字节 gRPC 消息帧与压缩 |
| 后续 | Fluent / File / Kafka 等 | 独立 parser crate | 每个 wire format 独立 crate |

## 4. OTLP 解析实现要点

- 使用 `prost` 从 OTLP `.proto` 生成消息类型；**不用** `opentelemetry-otlp` 客户端（它是 exporter 且引入 tonic/Tokio）；若用 `opentelemetry-proto`，只启用/使用纯消息类型，不拉入 tonic transport。
- 初始实现可以按 batch 解码到 Arrow builders；若 profile 显示中间对象分配是瓶颈，再演进为：
  - 自定义/流式 protobuf 解码，直接写入 Arrow column builders；
  - 按 resource/scope 分组，批内复用 builders，批结束整体 reset；
  - 属性字符串批内 interning，超限拒绝。
- 单个 `ResourceSpans/ResourceMetrics/ResourceLogs` 可包含大量 span/log/metric；parser 与 pipeline 都必须支持按 scope/record 拆分到 `max_batch_bytes` 内，而不是假设单请求 ≤ 批大小。
- OTLP/HTTP 的 gzip/zstd 压缩由 transport 流式解压（固定窗口/缓冲）后交给 parser；限制解压后字节数与压缩比。
- **Opaque pass-through 分离**：若未来需要转发原始 OTLP 字节（不解析），单独保留 raw-bytes 通道/parser 直通路径，明确不计入 canonical 解析路径，避免无意中持有整包大对象。

## 5. 与 pipeline/storage 的契约

- `pandion-core` 提供 canonical batch/event 类型、schema 版本、Signal、预算 trait/句柄、错误类型。
- parser 只产出 canonical batch；不依赖 `pandion-pipeline`/`pandion-storage`/`pandion-query`。
- pipeline processors 不得引用 OTLP/Datadog 协议类型。
- 解析错误按信号/请求返回给 transport：格式错误返回 400/INVALID_ARGUMENT（不泄露内部细节），超限返回 413/RESOURCE_EXHAUSTED/429，内部失败 500，避免错误路径也分配/泄漏。
