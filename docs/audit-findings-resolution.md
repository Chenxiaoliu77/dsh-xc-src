# 五维审查发现裁决记录（2026-12-01）

2026-12-01 五维审查报告给出 P1/P2/P3 建议。逐条以当前代码证据复核，结论只认实测，不认报告措辞。本记录固化裁决依据，避免同类误报反复出现。

## P1

### Q1 unwrap 棘轮口径：证伪，基线不动

- 报告主张：production=11 虚高，真实生产仅 1 处，testRanges 有 bug，须修脚本降到 1。
- 证据：诊断脚本列出 11 处全部为真实生产代码 —— apps/desktop/src-tauri/src/bridge/remote.rs:302（Url::parse 静态 URL）、service/plugin/internal/mod.rs:548（begin_cancel）、service/plugin/recovery/extract.rs:30/36/40（静态 Regex）、service/plugin/recovery/mod.rs:144（静态 Regex）、service/plugin/update.rs:157（codeload Regex）、service/profile/mod.rs:171（LazyLock Regex）、service/workflow/utils.rs:142（token redaction Regex）、utils/mod.rs:236/261（join_paths）。testRanges fixture 4/4 PASS，含异名 mod、cfg(all(test,unix))、cfg_attr 非门控、生产在测试块之后。
- 裁决：口径正确。改 testRanges 压低数字等于改评分器宣布通过，属红线。scripts/unwrap-budget.json 基线不动。

### Q2 ci-gates 补章：已落地

- docs/ci-gates.md 第 1 节补 native job 的 Dev webview probe self-test 条目，明确 11 组离线 fixture（竞态空 targets / about 版本缺失 / 中文 UI bodyLen=201 / 阈值 50 边界）；真实 CDP 回归保留 live 模式，不作 CI 门禁（无 running dev + 3081 环境硬接必 flake）。本地复现命令同步补入。
- 验证：verify-dev-webview.mjs --self-test 11/11 PASS；git diff --check RC=0。

### Q3 panic 改 Result：部分证伪，范围调整

- 报告主张：5 处命令入口 panic 须改 Result。
- 证据：其中 3 处在 #[cfg(test)] 测试代码 —— service/data_dir/env.rs:239（home restoration timed out）、:262（unknown mode）、desktop/autostart.rs:207（system_test_result 辅助函数），非生产路径。真正生产仅 config/setting.rs:381（set_store_dat_setting）与 :391（update_store_dat_setting）两处，均为刻意便捷包装，已有失败版本 try_update_store_dat_setting(config/setting.rs:395) -> Result<Setting,String>，注释明确供需回滚流程使用，避免 panic 越过回滚。
- 调用面：update_store_dat_setting 共 25 处，bridge 签名不一（set_language -> ()、set_force_xwayland -> Result<bool,String>、set_local_plugin_hmr -> Result<LocalHmrStatus,String>）。改为真 Result 须逐处改签名，回归风险大。
- 裁决：保留该设计，不制造 25 处签名改动的假 diff。

## P2

### P2-1 单测端口门控：已完成，不做

- packages/builtin-plugin-remote/src/host/utils/plugins-sync.test.ts:241 已有 describe.skipIf(!SHELL_AVAILABLE)，:345/:398 按工具可用性门控；instance.test.ts 同理。CI 相应 job 全绿。本机 4 例失败系端口/进程环境污染，非代码缺陷。
- 裁决：再加门控等于放宽测试，属红线。不动。

### P2-2 Vite manualChunks：已完成

- apps/desktop/vite.config.ts 已有 ui（@heroui/@react-aria/@react-stately）与 react（react/react-dom/scheduler）两组 manualChunks。
- 裁决：无需重复落地。

### P2-3 大文件拆分：留作 roadmap

- process.rs 3590 行、plugin internal/mod.rs 2351 行、shim build.rs 2311 行。改动面大、与当前闸门/能力冻结无耦合，单列后续 roadmap，不并入本轮。

## P3

- HANDOVER.md：用户明确要求保留的交付物，不 untrack。
- target/debug 13G：D 盘剩 1.5T（已用 59%），不告急；target/release 3.6G 是 0.34.1 回滚基线，保留。debug 可按需 `cargo clean --profile dev`（下次编译重编约 1 分 13 秒），非必须。
- console.* / innerHTML：生产 innerHTML 仅 apps/desktop/src/layout/navbar/sidebar-fullwindow.ts:185 一处，写固定 ICON 常量，非 XSS 面；无实际风险，不为凑数改动。

## 结论

本轮真实落地仅 Q2（P1-2）一项。其余经实测裁决为已完成、误报、刻意设计或用户保留项。全部数字以当前工作树为准，不复用旧报告结论。
