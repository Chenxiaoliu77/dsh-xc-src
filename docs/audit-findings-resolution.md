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


---

## 2026-12-03 追加裁决（Q10 / Q9 / Q8 / Q1 / Q5）

### Q10 styles.ts 前缀不是 bug：自洽 CSS-modules 式设计

- 报告主张：`packages/builtin-plugin-model/src/client/models/styles.ts` 中 `zGbnIq_`/`zGbnIqw_`/`zGbnIqo_`/`zGbnIqd_` 是随机 magic prefix，应清理。
- 证据：文件尾部四段 `Object.fromEntries([...CSS.matchAll(...)])` 把每个 `.zGbnIq*_(\\w+)` 类名映射为 `Record<string,string>`：`modelStyles`/`welcomeStyles`/`onboardingStyles`/`onboardingDialogStyles`，再由 `modelsStylesNode = c([四段 CSS])` 一次注入。消费方（`CustomProviderCard.tsx:14`、`DeepSeekModelsEditor.tsx:7`、`EditorFooter.tsx:3`、`ModelInputTypes.tsx:5`、`ModelListEditor.tsx:18`、`ModelRow.tsx:6` 等）统一以 `import { modelStyles as styles }` 取值。前缀唯一、映射自洽、消费闭环。
- 裁决：这是手写 CSS-modules（哈希前缀 + 静态映射）的既有设计，与 cssr `c()` 注入契约绑定，非缺陷。不为凑数改动；文档化定案。

### Q9 knip 误报白名单已就位；死文件结论

- `genapi.config.ts`（CLI 运行时输入）、`restart.types.ts`（ambient Window 声明）、`src/types/deps-root.ts`（Rust 契约镜像，`apps/desktop/src-tauri/src/service/deps_root/mod.rs:57` struct + bridge `deps_root.rs:61` 返回）已写入 `knip.json` 各 workspace 的 `ignore`。bundle deps（tw-animate-css 等）是部署清单依赖，删除会破坏运行，保留。
- 真死代码已在本轮删除：`archiveSession`/`archiveWorkspace`、`TURN_NAVIGATION_*`、`isContentRiskTurnEnd` 重复份、`MODEL_EXTRAS_KEYS`、extension `apply.ts` 冗余 `export const name`、store modules barrel 的死 re-export 等（详见本轮 diff）。
- `knip` 自身在本机崩溃（`RangeError: Array buffer allocation failed`，oxc-parser raw-transfer ArrayBuffer，默认与大 heap 均崩）——工具环境问题，非代码缺陷。T4 死代码清理验收以 `typecheck` + `test:unit` 为准，不再重跑 knip。

### Q8 startCommand 是显式信任边界，非注入漏洞

- 证据：`packages/builtin-plugin-remote/src/host/service/bootstrap.utils.ts:774` `startCommandFor(profile, plan?)`，:777–778 用户自定义 `profile.startCommand` 被直接拼入远端 shell：`mkdir -p "$HOME/.dsh" && ( ${profile.startCommand} >>"$HOME/${remoteWebLog(profile.remotePort)}" 2>&1 < /dev/null & ) &`；:1011 `session.exec(startCommandFor(profile, plan))`。
- 输入来源：`schema.ts:13/33`（z.string）、`routes/index.utils.ts:89–102`（用户表单）、`machine.ts:286/304`（构建 profile，默认 `defaultStartCommandFor`）。测试 `bootstrap.utils.test.ts:115/773/782` 覆盖默认/自定义分支。
- 裁决：startCommand 是本人在自己机器上配置的启动命令，进远端 shell 属已授权信任边界（与 SSH 私钥/auth agent 同级），不是外部输入注入。不引入转义/白名单（会破坏合法自定义命令）。此项以文档固化信任模型，任何未来把 startCommand 暴露给非本人/远端下发的改动必须重新评估。

### Q1 凭据落盘：文件权限已闭环，真正加密需 OS keychain（roadmap）

- 证据：`packages/builtin-plugin-remote/src/host/config/runtime.ts:16` `const STATE_DOCUMENT = 'machines.json'`；`machine.ts:281–296` `buildProfile` 把 `secrets.password`/`passphrase` 明文写入 `MachineProfile`；`storage/driver.ts:43–52` `writeDocument` 以 `mkdirSync(..., mode: 0o700)` + `writeFileSync(temp, ..., { mode: 0o600, flag: 'wx' })` + `renameSync` 原子写盘——文件权限已是最小暴露面；`machine.ts:793–801` `redacted()` 仅对日志做 `replaceAll(secret, '***')`。
- 结论：当前是「明文内容 + 0o600 文件 + 0o700 目录」的纵深防御第一层。全仓无 keychain/keytar/safeStorage/keyring 设施，Cargo 无 keyring 依赖。
- 方案（roadmap，改动大不并入本轮）：引入 OS keychain（Windows Credential Manager / macOS Keychain / Linux libsecret），`secrets` 只存句柄，读取时解密注入内存；迁移流程兼容旧 `machines.json`（一次性搬移 + 备份）；失败降级为当前 0o600 明文并告警。验收：`git grep -c 'password.*JSON.stringify' = 0`，keychain 读写单测覆盖三平台。最小闭环已达成（权限 + 日志打码），真加密列入后续专项。

### Q5 大文件拆分：已于 2026-12-01 完成 R1–R3，本轮无新增

- `docs/large-file-split-roadmap.md` 记录 R1（外移测试模块）+ R2（process.rs 1406→261 行，拆 ownership/termination/windows_inspect/orphan）+ R3（internal/mod.rs 1350→215 行，拆 coordinator/flight/install/diagnostics）均已实施并验证（cargo test 1161 passed 基线不变、CI `check-test-split.mjs` 守门）。R4 shim/build.rs 生产部分留待出现独立变更热点再拆。
- 本轮 TS 侧最大文件为测试文件（`webview.test.tsx` 1696 / `webview-bridge.test.ts` 1200 / `runtime.test.ts` 1121），生产文件最大 `harness/store.ts` 1188 / `bootstrap.utils.ts` 1165 / `gateway.ts` 1025。均为既有稳定模块，本轮不新增拆分（改动面 > 收益），留作后续按变更热点触发。
---

## 2026-12-04 追加裁决（严格审查四条建议 / origin/main 定性 / 覆盖率阈值）

### 严格审查报告四条建议闭环状态

- 🔴高 origin/main 无 merge-base：见下条定性，本轮不删分支、不合并历史（不可逆 + 需维护者拍板）。
- 🟡中 unwrap 2905 处：`docs/plans/task.md:81` 已有预算治理（3200/3214、production 11/25），本轮不制造 diff；门槛=CI 加 `cargo clippy -D unwrap_used`（仅 src/），production 计数渐进归零。
- 🟡中 大文件：TS 侧最大为测试文件（`webview.test.tsx` 1696），生产最大 `harness/store.ts` 1188 / `bootstrap.utils.ts` 1165 / `gateway.ts` 1025；`docs/large-file-split-roadmap.md` R1–R3 已实施，本轮不新增拆分，按变更热点触发。
- 🟢低 覆盖率阈值：已由 50/50/45/45 上调到 `{ lines: 52, statements: 52, functions: 48, branches: 46 }`（commit b1f7239）。实测 Lines 54.01 / Statements 53.86 / Functions 50.75 / Branches 48.7，留约 2pt 缓冲；`docs/ci-gates.md` 第 6 章同步更新。

### origin/main 定性：品牌化发布并行线，非误操作分叉

- 证据（`git log refs/remotes/origin/main --name-only` 现场实测）：12 个提交全部只触及 `brand/manifest.json`、`brand/svg|native-icons|text/*`、`README.md`、`push-to-private.mjs`、`scripts/apply-brand.mjs`、`scripts/sync-kernel.mjs`、`scripts/verify-brand.mjs`、`.github/workflows/release.yml`；根提交 `a1334fe feat: DSH XC branded build pipeline (Windows)`。`ci.yml:6` 触发分支 `[main, next]`。
- 结构事实：root(source)=2c62064b…、root(origin/main)=a1334fe2…；`git merge-base` EXIT=1；left-right 70/12；双向 `is-ancestor` 均 EXIT=1。当前开发主线 `source` 与 `origin/source`、`src/main` 同指 `b1f7239`；`origin/main` 停在 `8e5f05a`。
- 裁决：这是「功能开发线（source）+ 品牌化构建/发布线（origin/main）」刻意并存的分工，不是误操作产生的孤儿分支；证据不足以判其废弃（`release.yml` 仍以 main 为触发分支）。故不删、不合并、不改 upstream。
- 发版活跃实证（2026-12-04 补，`gh api` 只读实测）：`release.yml` 配 `schedule: cron '*/10 * * * *'`（每 10 分钟）+ `push branches: [main]`；zuomian 仓最近 8 次 release.yml run 全部 `head_branch=main` / `status=completed` / `conclusion=success`，最近一次 `2026-12-03T18:17:21Z`。→ **origin/main 当前仍在活跃发版，是正式发布线，必须保留，不可删除**。
- 结论更新：此前"证据不足以判废弃"升级为"证据确证在用"。`origin/main` 与 `source` 是「发布线 / 开发线」的稳定分工，无 merge-base 是两条独立流水线的预期形态，不是待修缺陷。
- 重开门槛（仅在发版职责下线后才触发）：维护者确认 zuomian 仓停止 cron 定时发版后，才考虑 `git push origin --delete main`（删前留本地 `git branch backup/origin-main origin/main` 兜底）；在此之前保持现状。
