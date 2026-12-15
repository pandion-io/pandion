# Workspace + git submodule crate 组织

## 1. 仓库拓扑

- **根仓库**（本仓库，临时代号 `pandion`）：拥有 Cargo workspace manifest（`Cargo.toml`）、`Cargo.lock`、文档（`docs/`）、部署/CI、集成测试；不承载具体 crate 源码。
- **每个 crate 一个独立 git 仓库**，位于 `crates/<crate-name>`，通过 git submodule 引入根仓库；根仓库固定每个 submodule 的 commit（submodule pointer）。
- 构建仍是一次 `cargo build`/`cargo test --workspace`：workspace members 为 `crates/*`，submodule 目录就是 workspace 成员。

各 crate 远端仓库已创建于 `pandion-io`（public）并已转换为真正的 git submodule；克隆根仓库时需初始化 submodule。

## 2. Crate 地图与职责

| Crate | 职责 | 依赖方向 |
|---|---|---|
| `pandion-core` | 协议无关契约：`Signal`、canonical Arrow schema、batch metadata、内存预算原语（ByteBudget）、错误类型 | 不依赖任何 pandion crate |
| `pandion-runtime` | 每核 Tokio `current_thread` runtime、I/O 后端 trait（native/sim/uring/wasm）、固定线程与有界通道原语 | `pandion-core`（仅最小类型）+ Tokio/平台库 |
| `pandion-parse-otlp` | 纯 OTLP protobuf/JSON 解析 → canonical Arrow；有界、无 I/O、无 runtime | `pandion-core` + prost/arrow |
| `pandion-parse-datadog` | 纯 Datadog HTTP JSON 解析 → canonical Arrow | `pandion-core` + serde/arrow |
| `pandion-ingest` | HTTP/1 transport、路由、认证钩子、body/解压/分帧、调用 parser；不知道存储 | `pandion-core`, `pandion-runtime`, `pandion-parse-*`, `pandion-pipeline`(sink 接口) |
| `pandion-pipeline` | 有界字节队列、批处理/切分、processors、fanout/ack、背压 | `pandion-core` |
| `pandion-storage` | Parquet 编码、本地/S3 上传、catalog 提交、数据布局 | `pandion-core` |
| `pandion-query` | 查询引擎封装（DuckDB/替代）、内存限制、结果流式迭代 | `pandion-core`, `pandion-storage`（仅 schema/catalog 契约） |
| `pandion-gateway` | 数据访问层：`dendro-parse` 解析 SQL、OLTP/OLAP 分类、策略与路由；唯一可同时接触 Turso 与 OLAP 引擎的 crate | `pandion-core`, `pandion-query`（OLAP）, `dendro-parse`（vendor submodule）, Turso |
| `pandion-server` | composition root 二进制：装配配置、ingest、pipeline、storage、query、REST、认证、静态 UI | 依赖上述 crate |
| `pandion-mcp` | 独立 stdio MCP 二进制，经 REST 访问（只读） | 无内部存储/ingest 依赖（可仅共享 HTTP/JSON 小工具或独立实现） |

**依赖规则**

- `pandion-core` 保持最底层，不依赖其他 pandion crate、不依赖协议库、不依赖运行时/网络/存储库。
- `pandion-runtime` 只依赖 Tokio/平台库与 `pandion-core` 的最小类型；不依赖 ingest/pipeline/storage/query；平台专有代码只允许在此 crate。
- `pandion-parse-*` 只依赖 `pandion-core` + 纯解析库；禁止依赖 transport/storage/query/runtime。
- `pandion-gateway` 是唯一可同时接触两类数据库的 crate：依赖 `pandion-query`（OLAP）与 Turso（OLTP），不依赖 `pandion-ingest`/`pandion-pipeline`；对 `pandion-storage` 的 schema/catalog 契约经 `pandion-query` 间接使用。上层不得绕过网关直接执行 SQL。
- 依赖图保持无环；跨层调用通过 `pandion-core` 定义 trait/类型或显式参数，不反向引用上层。
- parser 协议类型不出 parser crate（`PARSING.md`）。
- 不在 crate 之间共享全局可变状态；状态由 `pandion-server` 显式注入/装配。
- 前端 `pandion-web` 不是 Cargo workspace member；只通过 REST 契约与后端交互，构建产物由 `pandion-server` 嵌入。

**Cargo 元数据约定**

- 为保证 submodule crate 仓库可独立阅读/测试，每个 crate 显式声明 `name`、`version`、`edition`、`license`，不依赖根 `workspace.package` 继承（避免脱离 workspace 时无法解析）。
- 根 `Cargo.toml` 的 `[workspace.dependencies]` 列内部 path 依赖；若 crate 自身独立构建需要，内部依赖以 `{ version = "x", path = "../pandion-core" }` 写到该 crate 的 manifest（workspace 内用 path，发布/独立构建用 version）。
- 根仓库提交 `Cargo.lock` 锁定整个 workspace 构建；各 crate 仓库不单独提交 `Cargo.lock`（library crate 惯例；二进制 crate 仅在独立发布时另行决定）。

## 3. Submodule 工作流

远端仓库（组织 `pandion-io`，当前使用 SSH URL）：

```bash
# 在根仓库初始化
git submodule add git@github.com:pandion-io/pandion-core.git crates/pandion-core
git submodule add git@github.com:pandion-io/pandion-runtime.git crates/pandion-runtime
git submodule add git@github.com:pandion-io/pandion-parse-otlp.git crates/pandion-parse-otlp
# ... 其余 crate

# 前端（独立仓库，不参与 workspace 构建）
git submodule add git@github.com:pandion-io/pandion-web.git web

# 工具与自有解析器（非 workspace member）
git submodule add git@github.com:coreseekdev/rust-perf-lint.git tools/rust-perf-lint
git submodule add git@github.com:dendrodb/dendro-parse.git vendor/dendro-parse

# 克隆包含 crate 源码
git clone --recurse-submodules <root-remote>/pandion.git
# 已克隆但未初始化
git submodule update --init --recursive
```

- 修改某个 crate：在 `crates/<name>` 内提交并推送到该 crate 远端 → 回到根仓库 `git add crates/<name>` 更新 submodule pointer 并提交。
- 根仓库的提交/发布确保所有 submodule pointer 一致并通过 workspace 测试；CI checkout 必须初始化全部 submodule。`.gitmodules` 使用 SSH URL 便于本地开发；CI 无 SSH key，需在 checkout 后配置 `url."https://github.com/".insteadOf "git@github.com:"` 再 `git submodule update --init --recursive`（见 `.github/workflows/ci.yml`）。
- 跨 crate 改动（如修改 `pandion-core` 接口并同步 parser）在一个主题 PR/提交序列中完成：先合并/引用对应 crate 分支提交，再在根仓库更新所有 pointer 并跑 workspace 全量测试。
- 发布/版本：每个 crate 独立版本与 tag；根应用按 submodule pointer 固定组合，可追溯对应各 crate commit。
- 依赖升级集中评审：外部依赖版本尽量统一（根 `Cargo.toml` 的 `[workspace.dependencies]` 可逐步引入，但注意独立构建约束）。

## 4. 根仓库目录约定（规划）

```text
pandion/
├── Cargo.toml / Cargo.lock
├── crates/                      # git submodules（workspace members，含 pandion-runtime）
├── web/                         # git submodule：pandion-web（React/Vite，不参与 Cargo 构建）
├── tools/
│   └── rust-perf-lint/          # submodule：lint/alloc/layout 工具（不参与 workspace 构建）
├── vendor/
│   └── dendro-parse/            # submodule：自有 SQL 解析器（独立 workspace）
├── docs/
├── deploy/                      # 容器/Compose/K8s/Railway/Windows 等（后续）
├── scripts/
├── tests/                       # workspace 级集成/soak/兼容测试（后续）
└── .github/workflows/           # CI：checkout recursive + cargo fmt/clippy/test/perf-lint + Windows 矩阵
```

前端（React + Vite + uPlot）位于独立仓库 `pandion-io/pandion-web`，以 `web/` submodule 固定；发布时构建产物静态嵌入 `pandion-server`，开发期可独立 `vite dev` 连接本地 API。

## 5. 禁止事项

- 不引入 Go 模块或 Go 构建步骤；不维护第二套后端构建系统。
- 不使用 Cargo `[patch]` 私下覆盖某个 submodule crate 的行为而不更新其仓库提交。
- 不把 crate 间循环依赖或协议类型泄漏到 `pandion-core`/`pandion-pipeline`/`pandion-storage`。
- 不允许某个 crate 为了“方便”绕过公共内存预算/有界契约（如内部使用无界 channel/缓存）。
