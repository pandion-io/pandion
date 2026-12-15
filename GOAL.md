# GOAL.md

> **Pandion**：面向个人开发者与小部署的高性能、常量内存可观测性平台。
> 本文是项目的北极星与持续研发协议；架构见 [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md)，验收见 [docs/ACCEPTANCE.md](docs/ACCEPTANCE.md)，任务见 [TODO.md](TODO.md) / [ARCH-TODO.md](ARCH-TODO.md)。

## 1. 一句话目标

用**全 Rust** 重写 `duckparq`，在保留 OTLP/Datadog 接入、DuckLake/Parquet 存储、REST/Web/MCP 查询能力的前提下，做到**极致性能**与**常量内存**（工作集有硬上限，不随流量或运行时长增长），并持续以可验证的方式推进。

## 2. 背景与约束

- 现有实现：Go 服务端 + OTel Collector + React/uPlot 前端 + DuckDB/DuckLake。
- 迁移动因：统一技术栈（全 Rust 构建）、降低资源占用、获得更可控的调度与内存行为。
- 用户约束（不可协商）：
  1. **全 Rust 技术栈**，不引入 Go 或第二套后端构建机制。
  2. **常量内存**：RSS/工作集在稳态下必须收敛在配置预算内；超载时背压/拒绝/有界落盘。标准资源画像为 **2 vCPU / 1 GiB RSS**。
  3. **运行时**：Tokio **每核独立 `current_thread` runtime**（`LocalSet`/`LocalRuntime`），禁止 multi-thread work-stealing、跨线程释放大对象、无界队列、无界任务、阻塞工作混入 I/O 线程。
  4. **解析分离**：transport / parser / canonical schema / pipeline / storage 分层。
  5. **workspace + git submodule crate** 组织；每个 crate 独立可测试、可版本化；前端为独立 `pandion-web` 子模块。
  6. 数据访问层经 `dendro-parse` 解析 SQL，网关能给出 **OLTP / OLAP** 分类建议并路由。
  7. 代码质量门禁包含 `rust-perf-lint`（submodule），并约束二进制体积。
  8. **平台**：Linux 与 **Windows** 必须可构建运行；io_uring 是设计目标但非硬依赖；wasm/wisp 与模拟网络通道作为可插拔 I/O 后端。

## 3. 目标用户与场景

- 个人开发者、小团队；2–3 个副项目部署在 Railway / Fly / 单台 VPS。
- 场景：接收 OTLP（traces/metrics/logs）与 Datadog 兼容遥测；按日分区写入本地/S3 Parquet；通过 Web/API/MCP 查询 traces、metrics、logs、服务与标签。
- 不追求：多租户大规模集群、跨区域强一致、通用流处理平台。

## 4. 产品目标

### P0（必须）
- OTLP/HTTP（protobuf/JSON）+ Datadog HTTP 接入，带接入密钥鉴权。
- 有界缓冲、批量 flush、单事务提交 spans/metrics/logs。
- 本地/S3 兼容（S3/R2/Tigris/MinIO）Parquet + DuckLake catalog；日分区、zero-LIST 查询剪枝。
- traces 搜索/瀑布、metrics 查询/发现、logs 搜索、services/tags/stats。
- 运行时设置（存 DB、热更新）、单管理员认证、ingest/agent 双密钥模型。
- 只读 MCP + stdio 代理。
- Linux x86_64 与 Windows x86_64 的构建、运行与基础 e2e。
- 保留/压缩/日常维护。

### P1（重要）
- 磁盘 spool 吸收 S3/后端短暂故障。
- 指标聚合与高基数治理。
- Windows 发布包与 CI 矩阵（Tier 1 平台）。
- Web UI 全量迁移（`pandion-web` 子模块 + 静态嵌入）。
- 可选 OTLP/gRPC（4317）监听器：独立 `current_thread` runtime 隔离，v1 默认关闭。

### P2（后续）
- OTAP/Arrow IPC 入口与列式端到端。
- 多进程部署（ingest 与 query 隔离）。
- 插件化 processor（Rust/Python）。

## 5. 工程目标（硬指标）

| 维度 | 目标 | 验证 |
|---|---|---|
| 内存 | 标准画像（2 vCPU / 1 GiB）下长期 soak RSS 稳定在预算内；无无界状态 | MEM-01/MEM-02 |
| 性能 | ingest 吞吐/单核不低于冻结的 Go 基线；查询延迟不回退 | PERF-01/PERF-02 |
| 正确性 | OTLP 语义与 REST 契约与基线一致 | COR-01/COR-02 |
| 可靠性 | 崩溃/断电/S3 故障下数据与 catalog 一致或有界降级 | REL-01/REL-02 |
| 安全 | 认证/授权矩阵、输入上限、SQL 网关策略 | SEC-01/SEC-02 |
| 代码质量 | fmt/clippy/perf-lint strict/无 unsafe/license 合规 | QUAL-01/QUAL-02 |
| 兼容 | Pandion v1 自身 DuckDB/DuckLake 格式与 Turso schema 版本兼容（**不迁移旧 duckparq 数据**） | COMPAT-01/COMPAT-02 |
| 平台 | Linux x86_64 + Windows x86_64；模拟通道测试；wasm 实验 | PLAT-01/PLAT-02 |
| 体积 | release stripped 默认 ≤ 40 MiB；S3 feature ≤ 42 MiB | PERF-03 |
| 可维护 | 文档与代码同步；crate 边界清晰 | DOC-01/DOC-02 |

## 6. 非目标

- 不是通用 OTel Collector（不追求完整 receiver/processor/exporter 生态）。
- 不是分布式数据库或数据湖平台。
- 不默认支持跨机数据总线（Zenoh 等仅在有明确需求时评估）。
- 不为“纯 Rust”而放弃必要的成熟组件，但引入非 Rust 构建（如 DuckDB C++）必须记录并评审。
- 不承诺与 `duckparq` 的每个内部实现细节兼容，只承诺用户可见契约与数据兼容（除非明确决定放弃）。
- **v1 不兼容旧 `duckparq` 数据/catalog，不提供迁移工具，也不迁移旧 SQLite 元数据**；Go 版仅作为差分 oracle 与性能参照。
- 不把 DuckDB/DuckLake 编译成 Rust wasm module；浏览器内查询（若未来需要）是独立的 DuckDB-Wasm 工件，不在 v1 范围。
- 不承诺 io_uring 在所有部署环境可用；Windows/wasm 走各自 I/O 后端。

## 7. 成功标准

**北极星**：单实例在固定 RAM 预算下，持续接收并查询遥测 24h+，RSS 平台稳定、无数据丢失（或按策略有界降级）、查询能力与基线等价。

**护栏**：
- 任一时刻所有队列/池/缓存都有界（代码评审 + 运行时指标 + 静态检查）。
- 热路径无未受控分配（perf-lint + 分配探针 + 基准）。
- 不允许通过引入 Tokio multi-thread work-stealing 来换取便利；Tokio 仅以每核 `current_thread` + `LocalSet`/`LocalRuntime` 形式出现。
- 不允许把 io_uring/epoll 写死进 ingest；平台差异必须收敛在 `pandion-runtime` 的 I/O 后端。
- 不允许无验收 ID 的任务、无 ARCH-TODO 记录的架构变更。

## 8. 持续研发协议（R&D Loop）

### 8.1 每次迭代

1. **选任务**：从 `TODO.md` 顶部按优先级取一个（P0 → P1 → P2），确认其依赖未阻塞、验收 ID 已定义。
2. **确认架构**：若任务涉及新决策，先在 `ARCH-TODO.md` 建/更新条目，写明选项、门槛与验收；未经记录不得实施。
3. **写最小计划**：任务 → 接口 → 测试 → 验收映射（填在 TODO 条目下）。
4. **实现**：小步提交（submodule 内先提交，再更新根仓库 pointer）；保持 `cargo test --workspace` 绿。
5. **验证**：跑 `scripts/check.sh`（fmt、clippy、test、perf-lint report）；涉及性能/内存的任务跑对应基准/soak 并记录数字。
6. **棘轮**：基准/基线只允许变好；perf-lint baseline 更新需记录理由。
7. **记账**：勾选 TODO、更新 ARCH-TODO 状态、必要时更新 `docs/`（事实来源）、提交并推送。
8. **复盘**：每周做一次 architecture review，检查是否有局部修补掩盖了层级错误（必要时“升维”重构）。

### 8.2 工作约束

- **WIP = 1**：每人/每 agent 同时只推进一个任务；其余在 TODO 中排队。
- **无验收不交付**：没有验收 ID 或验证证据的任务不算完成。
- **先测量后优化**：性能/内存改动前后都要有数据；没有 profile 依据的“优化”默认拒绝。
- **回退优先**：若 3 次尝试仍无进展，回退到最后一个绿点，在 ARCH-TODO 记录阻塞原因。
- **文档即规范**：`docs/` 与 TODO 的状态必须反映真实情况；不允许“代码已改、文档没改”。
- **不感兴趣的细节也要守规**：任何绕过内存预算/有界队列/perf-lint 的“临时”代码都必须有 TODO + 到期日 + 验收。

### 8.3 角色

- **Architect**：维护 ARCH-TODO、架构文档、验收标准；批准跨 crate 接口变更。
- **Implementer**：完成 TODO 任务，保持测试与门禁绿。
- **Verifier**：独立复核验收证据（数字、日志、复现命令），可以拒绝“口头完成”。

### 8.4 自动推进的停止条件

- 所有 P0 任务完成 AND `scripts/check.sh` 绿 AND 无 open 的架构阻塞项。
- 或遇到需要人拍板的决策（写入 ARCH-TODO 的 `Blocked` 列表并停止）。
- 或预算/环境限制（需要新增 repo、凭据、硬件）。

## 9. 里程碑

| 里程碑 | 内容 | 完成标志 |
|---|---|---|
| M0 Foundations | workspace、submodule、license、文档、perf-lint、gateway 骨架 | `cargo test --workspace` 绿；README/AGENTS/GOAL 就位 |
| M1 Runtime spike | 每核 `current_thread` + `LocalSet` 原型、I/O 后端抽象（native/sim）、Windows 构建探针、2 vCPU/1 GiB RSS soak | A-RT1/A-IO1 落地；MEM-01 短跑通过 |
| M2 Ingest/parse | OTLP/HTTP + Datadog 解析到 canonical Arrow；fuzz | COR-01 子集通过 |
| M3 Pipeline/memory | 字节预算、固定池、背压、批处理 | MEM-01/MEM-02 通过 |
| M4 Storage | Parquet + S3 + catalog + Turso 元数据 | REL-01/COMPAT-02 通过 |
| M5 Query/gateway | dendro-parse 分类、OLTP/OLAP 路由、REST | SEC-02/COR-02 通过 |
| M6 Server/MCP/UI | 组合根、MCP、`pandion-web` 静态嵌入 | e2e 通过 |
| M7 Release | PGO/基准、打包（Linux/Windows）、部署、文档 | 全部 gate + 发布检查表 |

## 10. 风险与缓解

| 风险 | 影响 | 缓解 |
|---|---|---|
| Tokio 生态默认按 multi-thread 设计 | 误用 work-stealing/`Send` 约束 | `pandion-runtime` 只暴露每核 `current_thread` 构造；热路径 `!Send`；perf-lint/审查拦截 `#[tokio::main]`、`worker_threads` |
| DuckDB C++ 构建/扩展加载 | 构建与内存 | 保留 trait 隔离；验证 Linux/Windows CI 与 Docker；DuckLake extension 离线打包；wasm 查询明确不做 |
| Turso pre-1.0 API 变动 | 元数据层 | 固定版本；薄适配层；SQL 兼容层可在 gateway 内替换 |
| dendro-parse 尚无 DuckDB 语法 | 分类准确度 | 先用 SQLite 子集 + 保守规则；推动上游语法；网关可给出“低置信度”建议 |
| 常量内存难以证明 | 目标 | 字节预算 + 池化 + 2 vCPU/1 GiB soak + 分配探针 + perf-lint 多层证据 |
| Windows/wasm 平台差异 | 可移植性 | I/O 后端 trait + `sim` 测试后端；Windows CI 矩阵；wasm 仅实验性 transport |
| 多仓库 submodule 管理 | 一致性 | 根仓库锁定 pointer；CI recursive checkout；主题 PR 同步所有 pointer |

## 11. 启动顺序（新参与者）

1. 读 `GOAL.md` → `docs/ARCHITECTURE.md` → `docs/ACCEPTANCE.md`。
2. 看 `ARCH-TODO.md` 的 open 决策与 `TODO.md` 顶部任务。
3. 初始化 submodule：`git submodule update --init --recursive`。
4. 跑 `scripts/check.sh` 确认基线绿。
5. 按 §8 协议开始一个任务。
