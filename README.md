# anas（working name）

> 临时代号 **anas**：拉丁语“鸭”（*anas, anatis*）。最终项目名待讨论，从拉丁语中选。

`anas` 是 `duckparq` 的 Rust 重写：面向个人开发者和小型部署的可观测性与分析工具，目标是把**极致性能**与**常量内存（有界工作集）**作为一等约束，而不是优化项。

**当前状态：设计与 workspace 骨架，尚未实现。** 既有的 Go 版 `duckparq` 保留在相邻目录作为行为参考。

## 硬约束

1. **全 Rust 技术栈**：不引入 Go，不维护第二套后端构建机制；后端由单一 Cargo workspace 构建。
2. **常量内存**：工作集有硬上限 `O(budget)`，不随吞吐或运行时长增长；超限时背压、拒绝或有界落盘，不能无界分配。详见 [docs/MEMORY.md](docs/MEMORY.md)。
3. **默认避免 Tokio work-stealing**：Tokio 多线程 runtime 的 work-stealing + 跨线程释放 + glibc arena 会造成长期 RSS 不回落。默认采用 thread-per-core / 共享无关模型；若最终保留 Tokio，只允许每核独立 `current_thread` runtime，禁止 multi-thread work-stealing。详见 [docs/RUNTIME.md](docs/RUNTIME.md)。
4. **解析分离**：传输/分帧、协议解析、规范化、流水线处理、存储/查询严格分层；解析器是纯的、有界的、无 I/O 的 bytes → canonical Arrow 转换。详见 [docs/PARSING.md](docs/PARSING.md)。
5. **组织方式**：Cargo workspace + 每个 crate 独立 git 仓库作为 submodule（`crates/<name>`），详见 [docs/WORKSPACE.md](docs/WORKSPACE.md)。

## 文档索引

| 文档 | 内容 |
|---|---|
| [docs/DESIGN.md](docs/DESIGN.md) | 总体架构、数据流、保留的 duckparq 行为 |
| [docs/MEMORY.md](docs/MEMORY.md) | 常量内存契约、预算分配、背压与观测 |
| [docs/RUNTIME.md](docs/RUNTIME.md) | 运行时选型：无 Tokio / thread-per-core、Tokio no-steal 回退、Pingora/Actix 先例 |
| [docs/PARSING.md](docs/PARSING.md) | 解析分离设计：transport / framing / parser / canonical schema |
| [docs/STORAGE.md](docs/STORAGE.md) | Arrow/Parquet、S3、DuckDB/DuckLake、查询内存与替代路线 |
| [docs/IPC.md](docs/IPC.md) | OTLP 接入形态、UDS、进程内 channel、iceoryx2/Zenoh/rzmq 取舍 |
| [docs/WORKSPACE.md](docs/WORKSPACE.md) | workspace + git submodule crate 组织、依赖方向、工作流 |
| [docs/OPEN_QUESTIONS.md](docs/OPEN_QUESTIONS.md) | 待拍板事项：最终名称、runtime、查询引擎、gRPC、兼容性等 |

## Workspace 布局

```text
anas/
├── Cargo.toml                 # [workspace] members = ["crates/*"]
├── Cargo.lock
├── AGENTS.md                  # 贡献者/agent 必须遵守的不变量
├── docs/
└── crates/
    ├── anas-core/             # 协议无关核心契约、canonical schema、内存预算原语
    ├── anas-parse-otlp/       # 纯 OTLP 解析器（protobuf/JSON -> canonical Arrow）
    ├── anas-parse-datadog/    # 纯 Datadog 解析器
    ├── anas-ingest/           # HTTP/1 transport、路由、认证、分帧；调用 parser
    ├── anas-pipeline/         # 有界字节队列、批处理、processor、fanout/ack
    ├── anas-storage/          # Parquet/S3 写入、catalog 提交
    ├── anas-query/            # 查询引擎封装、内存限制、流式结果
    ├── anas-server/           # composition root 二进制（装配所有阶段）
    └── anas-mcp/              # MCP stdio 二进制（经 REST 访问）
```

每个 `crates/<name>` 最终是独立 git 仓库并以 submodule 引入；当前骨架先以普通目录落地（远端仓库建立后按 [docs/WORKSPACE.md](docs/WORKSPACE.md) 转换）。

## 构建

```bash
cargo check --workspace
cargo test --workspace
```

当前骨架无外部依赖，可离线编译；具体依赖选型见各设计文档。
