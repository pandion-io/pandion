# wasm / Wisp 可行性 spike（P1-006，Tier 2）

- 状态：结论已记录（2026-12-15），v1 不阻塞
- 关联：[ARCH-TODO A-IO1/A-PLAT1](../ARCH-TODO.md)、[PLATFORMS.md](PLATFORMS.md)

## 结论

1. **不变目标**：wasm/wisp 仅作为实验性 transport/ingest 子集，不包含
   DuckDB/DuckLake 或 Turso 查询引擎（已由 A-QRY1 记录：DuckDB 不能作为
   Rust wasm module 加载）。
2. **候选后端**：
   - `wasi:http`（`wasm32-wasip2` + `wstd`）：适合作为 HTTP 组件入口，但需要
     WIT/组件宿主，不适用于现有原生 reactor 路径；
   - Wisp-over-WebSocket：浏览器无法直接开 TCP，Wisp 在单个 WebSocket 上多路复用
     TCP/UDP，适合边缘/浏览器代理，但语义是流代理，不是原生 socket。
3. **实现边界**：`pandion-runtime` 已保留 `TransportKind::{WasiHttp, Wisp}` 占位；
   不把平台代码带进 `pandion-ingest`。落地前需新的 ARCH-TODO 条目与 `wasm32-wasip2`
   目标编译验证（本地 rustup 当前未安装该 target）。
4. **风险**：wasm 生态中 HTTP 组件与原生 `Listener`/`Connection` trait 形状不同，
   未来可能走独立 `HttpRequestHandler` 适配而不是强套字节流 trait。
5. **决策**：v1 不交付 wasm 制品；保留 `sim` 后端用于确定性传输测试，原生
   Linux/Windows 为 Tier 1。

## 后续触发条件

- 产品明确需要浏览器内/边缘部署的 transport；或
- 需要把 ingest 子集编译为 WASI HTTP 组件供外部宿主调用。

届时先做最小 `wasi:http` demo 与二进制体积/内存测量，再决定是否升级为 Tier 1/2 支持。
