# 巨型文件拆分 Roadmap

本文件基于 2026-12-01 的实测行号与符号清单，规划三个超大 Rust 源文件的拆分。只做规划，不在本轮执行拆分——拆分本身改动面大、需逐文件独立 PR 与验证。

## 现状（实测）

| 文件 | 总行数 | 生产代码 | 测试代码 | cfg(test) 边界 |
| --- | --- | --- | --- | --- |
| apps/desktop/src-tauri/src/service/workflow/process.rs | 3590 | 1405 | 2185 | `#[cfg(test)] mod tests` @ L1406 |
| apps/desktop/src-tauri/src/service/plugin/internal/mod.rs | 2351 | 1279 | 948 | `#[cfg(test)] mod tests` @ L1349 |
| apps/desktop/src-tauri/src/service/cli/shim/build.rs | 2311 | 811 | 1500 | `#[cfg(test)] mod tests` @ L812 |

关键事实：**三个文件的体积主要由测试撑起**（测试合计 4633 行 > 生产合计 3495 行）。因此拆分优先级不是"生产逻辑太乱"，而是"测试与生产混杂、单文件编译单元过大"。第一步应是把 `mod tests` 外移到同目录的 `<name>_tests.rs`（edition 2024 惯用法：源文件末尾保留 `#[cfg(test)] mod tests;`，由编译器默认解析到同名子目录，模块层级与 `super` 语义不变），再谈生产逻辑分组。

## 拆分策略（按收益/风险排序）

### R1 外移测试模块（最先做，零行为改动）

状态：已实施（2026-12-01）。外移前后测试函数数完全对齐（process 47 / internal 28 / build 42），由 `.github/scripts/check-test-split.mjs` 在 CI 守门。

三个文件各把 `mod tests` 块外移到独立文件：

- process.rs L1406–3590 → `process/tests.rs`，原处 `#[cfg(test)] mod tests;`
- internal/mod.rs L1349–2351 → 同目录 `internal/tests.rs`
- shim/build.rs L812–2311 → 同目录 `build/tests.rs`

收益：三个生产文件立刻降到 ≤1405 行；测试独立编译单元，增量编译更快。风险：极低——纯移动，符号可见性不变（`use super::*` 需随路径调整）。验收：`cargo test` 全绿且测试数不减。

### R2 process.rs 生产逻辑分组（1405 行 → 5 模块）

状态：已实施（2026-12-01）。process.rs 1406 行 → 261 行；新建 process/ 下 ownership.rs（280）/termination.rs（90）/windows_inspect.rs（422）/orphan.rs（371）四模块。cargo check --locked 零 warning，cargo test --lib 1161 passed/0 failed/1 ignored 与基线一致。三个源码文本断言测试改为指向符号实际所在文件（orphan.rs / windows_inspect.rs），断言语义不变。

按实测函数边界，生产部分天然分成五组：

| 模块 | 行区间 | 主要符号 |
| --- | --- | --- |
| `ownership.rs` | 85–218 | register_owned_process*, take_owned_process*, LaunchGuard::drop, core_transition_lock, acquire_core_transition, has_owned_process, owned_process_pid, split_exit_code, signal_description |
| `termination.rs` | 305–392 | terminate_owned_process |
| `windows_inspect.rs` | 394–857 | parse_ps_line, command_line_has_argument*, is_windows_harness_command_line, windows_harness_arguments, decode_windows_command_line, path_within, windows_process_cwd, windows_holds_core, windows_process_snapshot |
| `orphan.rs` | 857–1178 | confirm_orphan_decision, terminate_confirmed_process, windows_relay_arguments, orphan_root, orphan_harness_pids |
| `mod.rs`（保留公共 API） | 1178–1405 | core_dir_holders, is_harness_command_line, terminate_stale_harness_processes, stop, stop_instance_for_installer, stop_for_installer, stop_on_exit |

依赖方向：mod.rs → 各子模块；windows_inspect.rs 依赖 ownership.rs 的数据结构；其余平级。无需改外部调用（公共 API 留在 mod.rs）。验收：`cargo check --locked` + `cargo test` 全绿、unwrap budget 只降不升。

### R3 internal/mod.rs 生产逻辑分组（1279 行 → 4 模块）

状态：已实施（2026-12-01）。internal/mod.rs 1350 行 → 215 行；新建 internal/ 下 coordinator.rs/flight.rs/install.rs/diagnostics.rs 四模块。cargo check --locked 零 warning，cargo test --lib 1161 passed/0 failed/1 ignored 与基线一致。共享类型 EnsureCoordinator/EnsureSubscription/InternalPluginPhaseDetail 与 InternalPluginCheck 字段提升 pub(crate) 消可见性告警，ensure/cancel 靠 glob re-export 保对外导出。

| 模块 | 行区间 | 主要符号 |
| --- | --- | --- |
| `coordinator.rs` | 129–357 | EnsureCoordinator, ensure_lock, repair_loader_state, ensure_fingerprint |
| `flight.rs` | 357–639 | ensure_scoped, subscribe_or_start, receive_current_or_next_flight, wait_for_owner_release, receive_flight_result, run_ensure_operation, wait_for_ensure_operation, emit_phase |
| `install.rs` | 670–1070 | prepare_internal_plugins, require_running_plugins_ready, prepare_internal_plugins_for_install, ensure_inner, finish_internal_install |
| `diagnostics.rs` | 1070–1348 | unlinked_internal_entries, presets_missing_from_manifest, 各类失败分类函数, materialize_internal_links, remove_legacy_* |

现状已有 `mod manifest` 与 `mod materialize` 两个子模块（L37–38），R3 是继续同一模式而非引入新架构。验收同上。

### R4 shim/build.rs（811 行生产，暂不拆）

生产部分是 62 个纯函数（各平台 shim 文本构建：cmd/ps1/sh × dsh/pnpm/node/npm/npx），彼此高度内聚、无状态，拆分收益低于 R1–R3。**仅做 R1 外移测试**即可；生产分组留待确实出现独立变更热点时再做。

**R4 评估记录（2026-12-01）**：实测生产部分 811 行、17 个顶层 shim 构建函数（`build_cmd_shim`/`build_ps1_shim`/`build_sh_shim`/`build_pnpm_*`/`build_node_*`/`build_npm_*`/`build_npx_*`，含 `build_npm_cli_*` 私有辅助），全部无状态纯文本构建、单一职责，无跨域依赖、无状态共享，无独立变更热点。结论：**维持不拆**——拆分只会增加文件数与导入层级，不产生任何内聚收益；触发条件（出现独立变更热点或某类 shim 函数显著增长）未满足。

## 执行顺序与依赖

1. R1（三文件测试外移）→ 已实施（2026-12-01），零行为改动，随 CI 守门脚本一同提交
2. R2（process.rs 生产分组）→ 已实施（2026-12-01），依赖 R1 完成，独立 PR
3. R3（internal/mod.rs 生产分组）→ 已实施（2026-12-01），依赖 R1 完成，与 R2 无依赖，串行以便回归定位
4. R4 → 仅 R1，无固定时间

## 不做什么

- 不动 vendored 目录（vendor/tauri-runtime 等），其代码归属上游
- 不在拆分 PR 里顺手改逻辑、改 unwrap、改错误处理——拆分必须零行为改动，否则回归无法归因
- 不碰 Rust 侧 bridge 端点白名单与能力声明（与文件拆分无耦合）
- 不为"降行数"把函数硬塞进不合适模块——按依赖内聚分组，行数只是结果

## 验收总则

每个拆分 PR 必须满足：`cargo check --locked` RC=0、`cargo test` 测试数不减、unwrap budget `total/production` 只降不升、`git diff --check` RC=0、全仓 eslint（若涉 TS 无）RC=0、双端推送后指针一致。任一不满足即回退该 PR，不带着红灯进下一个。

## 下一步建议

1. **P1** 本轮 R1 外移（三文件）+ CI 守门脚本 + roadmap 状态同步，验证全绿后提交推送双端
2. **P2** R2 拆 process.rs 生产逻辑为 5 模块（ownership/termination/windows_inspect/orphan/mod），独立 PR —— 已实施（2026-12-01）
3. **P3** R3 拆 internal/mod.rs 生产逻辑为 4 模块，与 R2 串行以便回归定位 —— 已实施（2026-12-01）

## 行数守卫与复审节奏

守卫：`.github/scripts/check-file-split.mjs` + ci.yml `file-split-guard` job（run 46600482280 实测绿灯）。

当前 LIMITS：process.rs 400 / internal/mod.rs 400（当前实测 261 / 215，余量约 1.6 倍）。

复审节奏：

- 每次新增拆分点（或某文件接近上限 90%，即 360 行）时复审 LIMITS 表：新拆的文件加入守卫，逼近上限的文件提前介入拆分。
- 修改守卫阈值须同步本文件与本节记录，且负向验证一次（人为超限确认 FAIL）再合入。
- R4 触发条件维持：出现独立变更热点或某类 shim 函数显著增长时重启评估，评估结论回写 R4 段。

专项收口：大文件拆分（R1-R4）已于 2026-12-01 全部闭环，状态记录见 docs/plans/task.md「Follow-up Closure」。
