# 验收标准与机制

- 状态：v1（2026-12-15；运行时/平台/兼容范围已收口）
- 关联：[GOAL.md](../GOAL.md)、[ARCHITECTURE.md](ARCHITECTURE.md)、[TODO.md](../TODO.md)、[ARCH-TODO.md](../ARCH-TODO.md)

验收项有稳定 ID，`TODO.md` 的任务必须引用至少一个 ID。没有证据（命令、数字、日志、复现步骤）不算通过。

## 0. 约定

### Gate（何时阻塞）

| Gate | 含义 |
|---|---|
| **PR** | 每个 PR/提交必须通过，阻塞合并 |
| **Nightly** | 每日/长跑任务，回归时阻塞发布并建立 issue |
| **Release** | 发布前必须通过 |
| **Manual** | 需要人工评审/环境（记录证据） |

### 证据格式

每个验收项通过时，在 TODO 条目下记录：

```
验收: <ID> PASS (YYYY-MM-DD)
证据: <命令> → <关键输出/文件>
环境: <commit / 机器 / 负载 / 配置>
```

### 基准方法学

- 性能/内存比较必须同机、同负载、同数据；CPU 亲和固定；记录频率策略（turbo/pstate）、内核、编译 flags。
- 延迟/吞吐取 min-of-N（N≥5）或分布（p50/p95/p99），同时报告噪声带（A/A 测试）。
- Go 基线（`../duckparq`）作为差分 oracle 与性能参照；基线更新需在 ARCH-TODO 记录理由。
- 棘轮（ratchet）：已通过的指标只能变好；放宽阈值必须新建 ARCH-TODO 并说明。

---

## A. 功能与协议

### COR-01 OTLP 语义正确（PR → Release）
- **标准**：OTLP traces/metrics/logs 经 HTTP（protobuf 与 JSON）接入后，存储与查询结果在语义上等于发送内容：resource/scope 归属、时间戳（纳秒 UTC）、属性类型与值、记录数量、指标类型/单位/聚合 temporality。
- **机制**：官方 proto 编码的 golden fixtures；round-trip（发送 → 查询 → 比较）；与 Go duckparq 差分；边界值（0、最大 u64、空属性、超长字符串、嵌套 KV list）。
- **门槛**：fixtures 100% 通过；差分无语义差异（允许文档化的排序差异）。

### COR-02 REST/MCP 契约（PR → Release）
- **标准**：`/api/v1/*` 路径、方法、请求/响应 schema、错误信封、分页/限制、认证码与既有文档一致；MCP 工具名/输入/输出/错误信封一致。
- **机制**：基于 `../duckparq/docs/{trace,log,metrics,mcp}-api.md` 的契约测试；OpenAPI/JSON schema（若生成）；真实 UI 查询回放。
- **门槛**：所有已文档化端点有测试；破坏性变更需版本化并在 ARCH-TODO 记录。

### F-01 接入协议（PR → Release）
- **标准**：OTLP/HTTP protobuf + JSON、Datadog HTTP（traces/metrics/logs，JSON/MsgPack，gzip/deflate）可接收；密钥鉴权、错误码、大小限制符合规范。
- **机制**：协议测试 + 畸形输入 + 压缩炸弹 + 超限请求。
- **门槛**：有效输入接受；超限/畸形拒绝且不崩溃、不泄漏。

### F-02 查询能力（PR → Release）
- **标准**：traces 列表/搜索/详情、metrics 查询/发现、logs 搜索、services/tags/stats、aggregate、dashboards/widgets、settings、health。
- **机制**：与基线相同的查询集；结果差分；空结果/超时/非法查询错误路径。
- **门槛**：功能等价（允许性能差异，不允许语义差异）。

### F-03 Web UI 与 MCP（PR → Release）
- **标准**：核心页面可用；uPlot 实例正确清理；MCP 工具可用且只读。
- **机制**：前端单测 + E2E（关键路径）；MCP 集成测试。
- **门槛**：关键路径 E2E 绿；无内存泄漏（浏览器/代理长跑）。

---

## B. 内存与资源

### MEM-01 长期 RSS 平台（Nightly → Release）
- **标准**：在标准画像（**2 vCPU / 1 GiB RSS**）预算内长期运行，RSS 不随流量/时间单调增长。
- **机制**：24h+ soak（2× 目标负载 + 周期性突发 + 慢消费者/慢 S3/慢查询注入）；采样 RSS、allocator live bytes、队列字节、池占用、线程数；固定 CPU 亲和与负载生成器。
- **门槛**：
  - 预热 1h 后，峰值 RSS ≤ 1 GiB × 1.10；
  - 最后 12h 的线性斜率 ≤ 1 MiB/h 且 ≤ 预算的 2%；
  - 队列/池指标无单调增长；拒绝计数可选。
- **当前**：未验证（骨架）。

### MEM-02 无无界结构（PR + Nightly）
- **标准**：代码中不存在无界队列/缓存/任务增长；所有队列有容量与字节上限；运行时队列深度/字节不超过配置。
- **机制**：perf-lint/静态审查规则；配置 schema 校验；运行时指标断言；故障注入（慢下游）下队列不超限。
- **门槛**：0 个无界结构；0 次超限；perf-lint 对相关规则为 enforce。

### MEM-03 热路径分配纪律（PR → Nightly）
- **标准**：稳态热路径（每消息/每 span/每请求）在预热后无未计数分配；例外必须有计数、理由与棘轮。
- **机制**：counting global allocator/alloc-probe（按 section 统计）；基准 + 长跑；perf-lint PERF 规则；`-Zprint-type-sizes` 审计（nightly 工具链）。
- **门槛**：基线分配计数只降不升；大对象（> cache line）在热路径 0 次。

### MEM-04 预算账本完整性（PR）
- **标准**：所有可增长内存都来自 `BudgetLedger`；进程退出前无未归还 permit（测试中 assert）。
- **机制**：单元测试 + loom（如适用）+ drop 检查；泄漏检测。
- **门槛**：0 泄漏；预算总量校验（各阶段之和 ≤ 总额度）。

---

## C. 性能

### PERF-01 接入吞吐（Nightly → Release）
- **标准**：相同硬件、相同 OTLP 负载下，ingest spans/s/core 不低于冻结的 Go `duckparq` 基线；或达到 M1 后确定的绝对目标（写入 ARCH-TODO）。
- **机制**：固定负载生成器（telemetrygen/自写）、CPU pinning、5 次取中位；同时记录 p50/p99 请求延迟、CPU/span、RSS。Go 基线在 M1 开始时冻结一次，之后只允许用同一二进制/同一负载重跑，不允许随 Pandion 调参而更新。
- **门槛**：吞吐 ≥ 基线 × 1.0；p99 延迟 ≤ 基线 × 2.0（或 ARCH-TODO 批准）；RSS 满足 MEM-01。

### PERF-02 查询延迟（Nightly → Release）
- **标准**：代表性查询集（trace 搜索、log 搜索、metric 聚合、详情页）p95 不劣于基线 20% 以上。
- **机制**：固定数据集 + 查询回放；冷/热缓存分别报告；并发 1/2/4。
- **门槛**：p95 ≤ 基线 × 1.20；超时/错误率不升高。

### PERF-03 资源效率（Release）
- **标准**：空闲 RSS、启动时间、二进制大小在预算内：
  - release stripped Linux x86_64 默认构建 ≤ 40 MiB；启用 S3 feature ≤ 42 MiB；
  - 空闲 RSS ≤ 256 MiB（2 vCPU/1 GiB 画像）；
  - 冷启动到可服务 ≤ 2 s（本地盘，无 extension 下载）。
- **机制**：`/usr/bin/time -v`、`hyperfine`、`cargo bloat`/`llvm-size`；记录并只允许变好；解释任何增长。
- **门槛**：数值记录并棘轮；超预算需 ARCH-TODO 批准。

---

## D. 可靠性与持久性

### REL-01 崩溃一致性（Nightly → Release）
- **标准**：写入/提交过程中 `kill -9` 或断电模拟后，catalog 与 Parquet 一致：无“已提交但文件缺失”，无损坏文件；未提交孤儿文件可被清理；重启后可查询。
- **机制**：故障注入（随机点 kill）、多次迭代（≥100）、重启校验、catalog/对象存储一致性检查。
- **门槛**：0 例 catalog 损坏；0 例已提交数据丢失；孤儿文件 100% 可清理。

### REL-02 下游故障与背压（Nightly → Release）
- **标准**：S3 黑洞/慢速、DuckDB 卡住、Turso 锁等待时，内存不超过预算，服务不崩溃、不死锁；恢复后自动继续；数据丢失不超过明确策略。
- **机制**：toxiproxy/iptables/模拟 S3 + 压力负载；观察 RSS/队列/拒绝/恢复时间。
- **门槛**：RSS 满足 MEM-01 的预算上限；无 OOM/崩溃；恢复后吞吐回到基线 90% 内；无静默丢数据（丢弃必须计数）。

### REL-03 优雅关闭（PR → Release）
- **标准**：SIGTERM 后停止接收、排空有界队列或落盘、提交已完成批次、退出码正确；超时强制退出不留损坏。
- **机制**：集成测试 + 故障场景。
- **门槛**：0 数据损坏；退出时间 ≤ 配置上限。

### REL-04 解析器健壮性（PR → Nightly）
- **标准**：任意 bytes 输入不 panic、不 OOM；错误有类型与 offset。
- **机制**：`cargo-fuzz`（每 parser 至少一个 target）、超长/深嵌套/压缩炸弹语料、`ulimit -v` 资源门禁。
- **门槛**：连续 fuzz 24h 无 crash；边界测试通过。

---

## E. 安全

### SEC-01 认证/授权矩阵（PR → Release）
- **标准**：无凭据、错误凭据、ingest key、agent key、管理员 session 对每类路由的结果符合最小权限：agent 只读，ingest 只写，管理员全权，`/mcp` 仅 bearer。
- **机制**：矩阵驱动测试（路由 × 身份 × 期望 200/401/403）；过期/撤销/轮换；session TTL。
- **门槛**：矩阵 100% 通过；默认拒绝（fail closed）。

### SEC-02 SQL 网关策略（PR → Release）
- **标准**：
  - OLAP 路由只执行只读语句；
  - 拒绝多语句、`ATTACH/DETACH/INSTALL/LOAD/COPY`、任意文件/URL 函数（除非 allowlist）、未知表上的写入；
  - 跨 OLTP/OLAP 的语句被拒绝并给出拆分建议；
  - agent key 不能执行任何写操作；
  - 参数绑定用于所有元数据写操作。
- **机制**：SQL 语料库（允许/拒绝/边界），断言拒绝发生在引擎执行前；fuzz SQL 文本；对 Turso/DuckDB 的“拒绝不执行”探针（例如 ATTACH 不产生文件）。
- **门槛**：拒绝语料 100% 拒绝；允许语料 100% 通过；0 例越权执行。

### SEC-03 输入与资源攻击面（PR → Nightly）
- **标准**：header/body/解压后大小、连接数、SQL 长度/深度、查询时间/行数、MCP 消息大小均有上限；超限返回明确错误。
- **机制**：超限测试、压缩炸弹、慢loris、超大属性、深嵌套 SQL/JSON、并发连接压力。
- **门槛**：全部拒绝且资源不超预算；无 panic。

### SEC-04 凭据与依赖审计（PR → Release）
- **标准**：key 只存哈希；日志/错误不泄露 key/密码；依赖无已知高危 advisory，license 合规。
- **机制**：`cargo deny check`（advisories/bans/licenses/sources）；secret 扫描；日志 grep；session/key 生命周期测试。
- **门槛**：0 高危未处理；0 明文 secret。

---

## F. 代码质量与流程

### QUAL-01 门禁（PR）
- **标准**：`cargo fmt --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace` 全绿。
- **机制**：`scripts/check.sh` + CI。
- **门槛**：0 warning/失败。

### QUAL-02 perf-lint（PR → Nightly）
- **标准**：`rust-perf-lint` 以 `perf-lint.toml` 分层运行；strict crate 无新增违规；suppression 有索引与理由；baseline 只降不升。
- **机制**：`bash tools/rust-perf-lint/scripts/perf-lint.sh --workspace . --mode report --tier strict`（M0）→ 基线建立后 `--mode enforce --baseline perf-lint-baseline.json`；suppression 记录在 `perf-lint-suppressions.json`（工具自动读取）；nightly 跑 `type-size-audit`/alloc-probe。
- **门槛**：strict 违规数 ≤ baseline；新增 suppression 需 ARCH-TODO；工具 pin 与策略文件未被篡改。

### QUAL-03 安全 Rust（PR）
- **标准**：默认 `#![forbid(unsafe_code)]`；任何 `unsafe` 需在 ARCH-TODO 记录理由、封装、Miri/测试证据。
- **机制**：workspace lint + grep + review checklist。
- **门槛**：0 个未批准的 `unsafe`。

### QUAL-04 依赖卫生（PR）
- **标准**：无未使用依赖、无重复大版本、license 允许列表（MIT/Apache-2.0/BSD/ISC 等）。
- **机制**：`cargo machete`、`cargo tree -d`、`cargo deny`。
- **门槛**：0 未使用；重复版本需记录理由。

---

## G. 兼容与版本

> **范围声明**：v1 不考虑与旧 `duckparq` 的数据/catalog/元数据兼容，也不提供迁移工具；Go 版仅作为差分 oracle 与性能基线。以下兼容项只针对 **Pandion 自身版本之间**。

### COMPAT-01 DuckDB/DuckLake 格式与版本（Release）
- **标准**：Pandion v1 产生的 Parquet + DuckLake catalog 在声明的 DuckDB/DuckLake extension 版本内可读写；升级 v0.x → v0.(x+1) 后，旧数据集可查询，结果与升级前一致；不承诺跨 DuckDB 主版本自动升级。
- **机制**：固定 DuckDB/extension 版本；用 v0.1 数据集 fixture 在升级后回放代表性查询；catalog 备份/恢复演练；Parquet 往返校验。
- **门槛**：fixture 数据集 100% 可读；代表性查询 100% 语义一致；升级/回滚步骤文档化。

### COMPAT-02 Turso 元数据 schema 版本（Release）
- **标准**：Pandion 原生 Turso schema 可从空库幂等初始化；`schema_version` 升级脚本可重入；用户/会话/key 哈希/settings/dashboards/tags 在备份/恢复后完整；不依赖 Turso 未实现的 savepoints/triggers/views。
- **机制**：空库初始化测试 + fixture 升级测试 + 备份/恢复演练 + 并发写测试（单写者）。
- **门槛**：0 行丢失/改变；初始化与升级幂等；备份可恢复；回滚可用。

### COMPAT-03 配置与发布兼容（Release）
- **标准**：Pandion 自身配置 schema 有版本与默认值；同一大版本内新增配置不破坏旧配置文件；环境变量前缀为 `PANDION_*`（不再识别 `DUCKPARQ_*`）；发布说明列出破坏性变更。
- **机制**：配置矩阵测试；启动日志审计；版本化配置 schema。
- **门槛**：旧版配置文件可启动或给出明确迁移提示；破坏性变更必须版本化。

---

## H. 文档与可维护性

### DOC-01 文档同步（PR）
- **标准**：行为/架构/内存/接口变更与 `docs/`、TODO 状态同一变更内更新；链接有效。
- **机制**：review checklist + link checker。
- **门槛**：0 死链；无“未记录的行为变更”。

### DOC-02 API 文档（PR）
- **标准**：`cargo doc --workspace --no-deps` 无 warning；公共 item 有文档与示例（关键路径）。
- **机制**：CI `RUSTDOCFLAGS=-D warnings`。
- **门槛**：0 warning。

---

## I. 资源上限（默认建议，需配置化并在测试中断言）

| 项 | 建议默认 | 约束 |
|---|---:|---|
| OTLP/HTTP 请求体（压缩后） | 32 MiB | 超过 → 413 |
| 解压后 body | 128 MiB | 超过 → 413，防压缩炸弹 |
| 单批字节 | 4 MiB | 可配置，有上限 |
| 单批记录数 | 10,000 | 可配置，有上限 |
| flush 间隔 | 60 s | 运行时设置 |
| flush 最大批 | 5,000 records 或字节上限 | 运行时设置 |
| 最大连接数 | 512 | 可配置；2 vCPU 标准画像 |
| reactor 线程数 | 2 | 固定，等于 vCPU |
| 查询并发 | 1 | 固定信号量；标准画像 1 个 query 线程 |
| 查询内存 | 256 MiB（DuckDB `memory_limit`） | 有 temp spill |
| 查询超时 | 30 s（详情页）/ 60 s（聚合） | 可配置 |
| 返回行/字节上限 | 10,000 行 / 32 MiB | 流式，超限截断并标注 |
| S3 上传并发 | 2 | in-flight part 数固定 |
| S3 multipart part | 8–16 MiB | 可配置，有上限 |
| 磁盘 spool（可选） | 1 GiB 环形 | 满则拒绝 |
| 进程线程总数 | ≤ 12（标准画像） | 启动时固定 |

这些是**待基准校准的建议值**，不是既成事实；测试断言“配置生效且超限被拒绝”，具体数值在 M1/M3 校准并棘轮。

---

## J. 发布检查表（Release Gate）

- [ ] 全部 PR/Nightly/Release 验收项通过，证据链接齐全
- [ ] MEM-01 24h soak 报告（2 vCPU / 1 GiB）
- [ ] PERF-01/02 与冻结 Go 基线对比报告
- [ ] PERF-03 体积/启动/空闲 RSS 记录
- [ ] REL-01/02 故障注入报告
- [ ] SEC-01/02 矩阵与 SQL 语料报告
- [ ] COMPAT-01/02/03 版本升级与回滚演练（**不含旧 duckparq 数据迁移**）
- [ ] PLAT-01 Windows 构建与基础 e2e；PLAT-02 `sim` 后端测试
- [ ] QUAL-01/02/03/04 门禁输出
- [ ] 文档、CHANGELOG、版本号、submodule pointers（含 `pandion-web`）一致
- [ ] 部署清单（Linux/Windows、镜像、扩展、S3 权限、环境变量）验证
- [ ] 回滚方案（上一版本二进制 + 数据/catalog 备份）

---

## K. 平台与可移植性

### PLAT-01 Windows 构建与运行（PR → Release）
- **标准**：Windows x86_64（MSVC）可构建 `pandion-server`/`pandion-mcp`；基础 e2e（OTLP/HTTP ingest → flush → query → REST health）通过；DuckDB/DuckLake 在 Windows 可加载（或文档化明确限制）。
- **机制**：GitHub Actions `windows-latest` 矩阵（fmt/clippy/test + 构建）；本地 Windows 冒烟脚本；路径/换行/信号/控制台处理测试。
- **门槛**：构建 0 error；基础 e2e 绿；无 Linux 专有调用泄漏（`cfg` 检查）。

### PLAT-02 I/O 后端与模拟通道（PR → Nightly）
- **标准**：同一套 ingest/协议代码可在 `native` 与 `sim` 后端运行；`sim` 后端可注入慢消费者、断连、半包、超限；Linux epoll 与 Windows IOCP 行为一致（允许文档化差异）。
- **机制**：transport trait 契约测试；`sim` 确定性测试；跨平台 CI；可选 `uring` 后端失败回退测试。
- **门槛**：协议测试在两种后端 100% 通过；`sim` 测试可复现；无平台专有类型进入 `pandion-ingest` 公共接口。
