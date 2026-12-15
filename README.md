# Pandion

> 名称取自**鹗（鱼鹰，*Pandion haliaetus*）**：从高空精准锁定水面下的微小目标，兼具猛禽的锐利视觉与水鸟意象，延续 `duckparq`（鸭）的演化关系。

`pandion` 是 `duckparq` 的 Rust 重写：面向个人开发者和小型部署的可观测性与分析工具，目标是把**极致性能**与**常量内存（有界工作集）**作为一等约束，而不是优化项。

**当前状态：设计与 workspace 骨架，尚未实现。** 既有的 Go 版 `duckparq` 保留在相邻目录作为行为参考。

## 硬约束

1. **全 Rust 技术栈**：不引入 Go，不维护第二套后端构建机制；后端由单一 Cargo workspace 构建。
2. **常量内存**：工作集有硬上限 `O(budget)`，不随吞吐或运行时长增长；超限时背压、拒绝或有界落盘，不能无界分配。详见 [docs/MEMORY.md](docs/MEMORY.md)。
3. **每核 Tokio，禁止 work-stealing**：Tokio 多线程 runtime 的 work-stealing + 跨线程释放 + glibc arena 会造成长期 RSS 不回落。只允许每核独立 `current_thread` runtime（`LocalSet`/`LocalRuntime`），热路径 `!Send`，阻塞工作走固定专用线程。详见 [docs/RUNTIME.md](docs/RUNTIME.md)。
4. **解析分离**：传输/分帧、协议解析、规范化、流水线处理、存储/查询严格分层；解析器是纯的、有界的、无 I/O 的 bytes → canonical Arrow 转换。详见 [docs/PARSING.md](docs/PARSING.md)。
5. **组织方式**：Cargo workspace + 每个 crate 独立 git 仓库作为 submodule（`crates/<name>`）；前端为独立 `web` submodule。详见 [docs/WORKSPACE.md](docs/WORKSPACE.md)。
6. **数据访问层**：所有 SQL 经 `pandion-gateway`（`dendro-parse` 解析）进入数据库；网关给出 **OLTP / OLAP** 分类建议并路由。元数据用 [Turso](https://github.com/tursodatabase/turso)（`turso_core`），分析数据用 DuckDB/DuckLake。
7. **平台**：Linux x86_64 与 Windows x86_64 为 Tier 1；io_uring 是设计目标但非硬依赖；I/O 后端可插拔（epoll/IOCP/sim，wasm 实验）。
8. **质量门禁**：`rust-perf-lint`（submodule `tools/rust-perf-lint`）分层检查分配、布局与模块结构；release stripped 默认 ≤ 40 MiB，S3 feature ≤ 42 MiB。

## 文档索引

| 文档 | 内容 |
|---|---|
| [GOAL.md](GOAL.md) | 北极星、硬指标、持续研发协议、里程碑 |
| [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) | 完整系统架构：模块职责、线程模型、内存、网关、存储、失败模式 |
| [docs/ACCEPTANCE.md](docs/ACCEPTANCE.md) | 验收标准与机制（ID、门槛、证据格式） |
| [TODO.md](TODO.md) / [ARCH-TODO.md](ARCH-TODO.md) | 可执行任务 / 架构决策账本（Markdown TODO） |
| [docs/REFERENCES.md](docs/REFERENCES.md) | 上游参考项目与复用边界（otel-arrow、weaver、opentelemetry-rust、Rotel、contrib…） |
| [docs/DESIGN.md](docs/DESIGN.md) | 总体架构摘要、数据流、保留的 duckparq 行为 |
| [docs/MEMORY.md](docs/MEMORY.md) | 常量内存契约、预算分配、背压与观测 |
| [docs/RUNTIME.md](docs/RUNTIME.md) | 每核 Tokio `current_thread`、`!Send` 热路径、I/O 后端（epoll/IOCP/sim/uring/wasm） |
| [docs/PLATFORMS.md](docs/PLATFORMS.md) | 平台支持：Linux/Windows Tier 1、wasm/wisp Tier 2、Windows 注意事项与 sim 测试后端 |
| [docs/PARSING.md](docs/PARSING.md) | 解析分离设计：transport / framing / parser / canonical schema |
| [docs/STORAGE.md](docs/STORAGE.md) | Arrow/Parquet、S3（体积预算）、DuckDB/DuckLake、wasm 结论、查询内存 |
| [docs/IPC.md](docs/IPC.md) | OTLP 接入、gRPC 后置、UDS、进程内 channel、iceoryx2/Zenoh/rzmq 取舍 |
| [docs/WORKSPACE.md](docs/WORKSPACE.md) | workspace + git submodule crate 组织、`pandion-web`、依赖方向、工作流 |
| [docs/OPEN_QUESTIONS.md](docs/OPEN_QUESTIONS.md) | 已决/开放事项：S3 选型、Turso 接入、Windows、wasm、io_uring 等 |

## Workspace 布局

```text
pandion/
├── Cargo.toml                 # [workspace] members = ["crates/*"]
├── Cargo.lock
├── GOAL.md                    # 北极星与持续研发协议
├── ARCH-TODO.md / TODO.md     # 架构决策 / 实现任务账本
├── AGENTS.md                  # 贡献者/agent 必须遵守的不变量
├── perf-lint.toml             # rust-perf-lint 分层策略
├── docs/
├── scripts/check.sh           # 本地门禁（fmt/clippy/test/perf-lint）
├── tools/
│   └── rust-perf-lint/        # submodule：lint/alloc/layout 工具
├── vendor/
│   └── dendro-parse/          # submodule：自有 SQL 解析器（数据访问层）
├── web/                       # submodule：pandion-web（React/Vite，不参与 Cargo）
└── crates/
    ├── pandion-core/             # 协议无关核心契约、canonical schema、内存预算原语
    ├── pandion-runtime/          # 每核 Tokio、I/O 后端（epoll/IOCP/sim）、固定线程原语
    ├── pandion-parse-otlp/       # 纯 OTLP 解析器（protobuf/JSON -> canonical Arrow）
    ├── pandion-parse-datadog/    # 纯 Datadog 解析器
    ├── pandion-ingest/           # HTTP/1 transport、路由、认证、分帧；调用 parser
    ├── pandion-pipeline/         # 有界字节队列、批处理、processor、fanout/ack
    ├── pandion-storage/          # Parquet/S3 写入、catalog 提交
    ├── pandion-query/            # 查询引擎封装、内存限制、流式结果
    ├── pandion-gateway/          # 数据访问层：SQL 分类（OLTP/OLAP）与路由
    ├── pandion-server/           # composition root 二进制（装配所有阶段）
    └── pandion-mcp/              # MCP stdio 二进制（经 REST 访问）
```

每个 `crates/<name>` 是独立 git 仓库（`pandion-io/<name>`）并以 submodule 引入；克隆时使用 `git clone --recurse-submodules` 或 `git submodule update --init --recursive`。

## 构建

```bash
git submodule update --init --recursive
cargo check --workspace
cargo test --workspace
./scripts/check.sh        # fmt + clippy + test + perf-lint(report)
```

当前骨架无外部依赖，可离线编译；具体依赖选型见各设计文档。

## License

Dual-licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.
