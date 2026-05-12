# CLAUDE.md — Retrace Agent

回溯树驱动的缓存优先多重 ReAct Agent。

## 技术栈

- **语言**: Rust (edition 2024, stable 1.95.0+)
- **运行时**: tokio 1.52.3 (async-first, `#[tokio::main]`)
- **LLM 框架**: rig-core 0.36.0
- **RPC**: tonic 0.14.6 + prost 0.14.3 (gRPC server streaming)
- **错误处理**: anyhow 1.0.102 (app) + thiserror 2.0.18 (lib)
- **日志**: tracing 0.1.44 + tracing-subscriber 0.3.23

## 编码规范

### 硬性规则
- `#![forbid(unsafe_code)]` — 零 unsafe
- `#![deny(clippy::all, clippy::pedantic)]` — 严格 clippy
- 所有 `pub async fn` 必须写 `# Safety` / `# Errors` / `# Panics` doc comment
- 禁止 `unwrap()` — 生产代码用 `?` 或 `expect()`，测试可用 `unwrap()`
- 禁止 `std::sync::Mutex` — 用 `tokio::sync::Mutex`
- 禁止 `println!` — 用 `tracing::info!` / `debug!` / `error!`
- 禁止 `thread::sleep` — 用 `tokio::time::sleep`

### TDD
- **严格 RED-GREEN-REFACTOR** — 先写测试 → 确认失败 → 最小代码 → 确认通过 → 重构
- 测试文件命名: `tests/<module>_test.rs`（独立 tests/ 目录，不用 inline `#[cfg(test)]`）
- 每个 `pub fn` 至少一个测试
- 运行: `cargo test` / `cargo clippy -- -D warnings` / `cargo fmt --check`

### 项目结构
```
src/
├── main.rs           # 入口
├── config.rs         # 配置加载
├── agent/
│   ├── mod.rs
│   └── loop.rs       # ReAct 循环
├── tools/
│   ├── mod.rs
│   └── trait.rs      # Tool trait
├── rpc/
│   ├── mod.rs
│   └── service.rs    # gRPC service impl
└── providers/
    ├── mod.rs
    ├── trait.rs      # Provider trait
    └── deepseek.rs   # DeepSeek provider (stub)
```