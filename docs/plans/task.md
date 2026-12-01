# Execution Contract: 三条收尾建议全量执行

Date: 2026-11-30

## Goal
按上一轮报告批准的三条建议，逐条实施、逐条验证并留下可复核证据。

## Success Criteria
1. 有真实失败路径的生产 unwrap 被安全替换，budget check 只降不升且 cargo check --locked 通过
2. check-mobile-release.mjs 在无 tag 场景不再打印 fatal 噪音且 exit 0
3. 三个闸门 job 的预算/校验输出写入 GITHUB_STEP_SUMMARY，YAML 解析通过
4. 每个 subtask 有备份、De-Sloppify 审查与 Execution Context Snapshot

## Scope Boundaries
IN SCOPE:
- apps/desktop/src-tauri/src/desktop/window.rs（serde_json::to_string 两处）
- apps/desktop/src-tauri/src/logger/mod.rs（两处 unwrap）
- .github/scripts/check-mobile-release.mjs（无 tag 噪音）
- .github/workflows/ci.yml（三个 gate 输出接 summary）
- .github/workflows/release.yml（verify-assets 两个 gate 输出接 summary）
- docs/plans/task.md、scripts/backup-task-state.sh（执行基础设施）
OUT OF SCOPE (do not touch):
- git add / git commit / git push（执行期安全边界；实施成果已在交付期由 b13add8 提交推送至 origin/source 与 src/main，不在本执行契约内追加）
- 静态 Regex::new 字面量的 unwrap（零收益改写，保持原样）
- 公开仓 CI run #12 的环境性失败（本机已证伪，不改码）
- 插件相关代码与构建命令（Dev 热重载保护）
- archive/ 目录

## Escalation Threshold
STOP and re-plan if：任一 subtask 需要修改 OUT OF SCOPE 文件、耗时超过预估 50%、或出现无法用本机证据判定的根因。

## Task Queue

| ID | Subtask | Depends On | Review Gate? | Status |
| --- | --- | --- | --- | --- |
| 1 | 分层处理剩余 17 处生产 unwrap（先点名 4 处） | — | yes | completed |
| 2 | 消除 check-mobile-release.mjs 无 tag fatal 噪音 | 1 | yes | completed |
| 3 | 推广 tee -a $GITHUB_STEP_SUMMARY 到其他 gate | 2 | yes | completed |
| 4 | 全量复核：验证矩阵 + De-Sloppify + 快照 | 3 | yes | completed |

## Dependency Graph
1 → 2 → 3 → 4

## Execution Context Snapshot

### Task 2 — 消除 CI 无 tag fatal 噪音（completed）
- Decisions: 根因是 bumpp 的 execSync 在 fixture 无 tag 时把 `git describe` 的 fatal 直接写到宿主 stderr；用「fixture 先 init/commit/tag，再 versionBump」从源头消除，而非在脚本里过滤 stderr。第一次尝试在 run() 里过滤 spawnSync 的 stderr 无效（bumpp 是独立子进程），已回撤。
- Files modified: .github/scripts/check-mobile-release.mjs（git 时序前移 + 删除重复 init 块 + run() 恢复原状 + tag 行改模板字面量）。
- State to carry forward: stderr 0 字节、exit 0、eslint 0；Task1 的 4 处 unwrap 替换保持不变，当时预算为 3202/3214 production 13/25；后续治理已降至 3200/3214 production 11/25。
- Test status: `node .github/scripts/check-mobile-release.mjs` RC=0 STDERR_BYTES=0；`./node_modules/.bin/eslint .github/scripts/check-mobile-release.mjs` ESLINT_RC=0。
- Backup: .temp/task-backups/20261130-121953（FILES=4）。
- Next unblocked task: Task 3（推广 tee -a $GITHUB_STEP_SUMMARY 到其他 gate）。

Do NOT assume the in_progress task is complete.

## Execution Context Snapshot

### Task 3 — 推广 tee -a $GITHUB_STEP_SUMMARY（completed）
- Decisions: 四处 gate step 统一改成 `set -o pipefail` + `... | tee -a "$GITHUB_STEP_SUMMARY"`，与 Task1 落地的 unwrap step 形态一致；pipeline 用 pipefail 保留原命令退出码，避免 tee 吞失败。
- Files modified: .github/workflows/ci.yml（version-consistency:67、asset-gate-selftest:83）；.github/workflows/release.yml（verify-assets self-test:209、verify pairs:214）。
- State to carry forward: ci.yml jobs=9 teeSteps=3、release.yml jobs=6 teeSteps=2，YAML parse 通过；Task1/2 成果不变。
- Test status: .temp/verify-tee-yaml.sh 解析 ci/release 全绿并逐条打印 5 处 tee step；verify-local-assets --self-test PASS。
- Backup: .temp/task-backups/20261130-122045（FILES=6）。
- Next unblocked task: Task 4（全量复核 + handoff YAML）。

Do NOT assume the in_progress task is complete.
## Execution Context Snapshot

### Task 4 — 全量复核（completed）
- Decisions: 验证矩阵全绿即完成任务；eslint RC=2 已定位为误把 .sh 脚本名写成 .mjs 传给 eslint（脚本不存在），对实际改动的 3 个 .mjs 跑 eslint 为 0；子模块 CRLF 噪音已 checkout 恢复。
- Files modified: docs/plans/task.md（状态与快照）；无新增业务代码。
- State to carry forward: 实施期工作树为 5 个业务改动 + 2 个新增基础设施文件，diff --check 0，budget 3200/3214 production 11/25 improved=14（含后续 icon unwrap 兜底），cargo check --locked RC=0，全部 gate tee summary YAML parse 通过；成果已由 b13add8 在交付期提交推送双端。
- Test status: .temp/full-verify.sh 全绿；.temp/cargo-check-ratchet.sh CARGO_CHECK_RC=0；eslint 3 个 .mjs 全 0；diff --check 0。
- Backup: .temp/task-backups/20261130-122200（FILES=5）。
- Next unblocked task: 无；全部任务完成，进入 handoff。

Do NOT assume the in_progress task is complete.

## Handoff

交付期补记：2026-11-30 由 b13add8 提交并推送 origin/source 与 src/main，双端指针一致；当前 unwrap 预算 3200/3214 production 11/25 improved=14，版本身份 0.34.1 五文件一致。

```yaml
next_skill: verification-loop
status: completed
plan_path: docs/plans/task.md
tasks_completed: [1, 2, 3, 4]
all_gates_cleared: true
all_steps_verified: true
de_sloppify_run: true
delivery_commit: b13add8
current_unwrap_budget: 3200/3214 production 11/25 improved=14
```

## Follow-up Closure: 大文件拆分专项（R1-R4）

Date: 2026-12-01

状态：**已闭环**。四阶段全部实施或评估收口：

- R1 外移三个测试模块（process/internal/build tests.rs）——已完成（commit b537ce9 链路）
- R2 拆 process.rs 生产逻辑 4 子模块——已完成（commit e1489cd，1406→261 行，1161 单测零行为改动）
- R3 拆 internal/mod.rs 生产逻辑 4 子模块——已完成（commit e1489cd，1350→215 行，零行为改动）
- R4 shim/build.rs 评估——维持不拆（17 个无状态纯文本构建函数、无独立变更热点，评估留痕见 docs/large-file-split-roadmap.md）

防回流守卫：.github/scripts/check-file-split.mjs（process.rs/internal/mod.rs 各 400 行上限）+ ci.yml file-split-guard job，已在 run 46600482280 实测绿灯（split files stay split = success）。守卫正负双向本机验证通过（261/215 PASS、人为抬升 461 行 FAIL）。

交付 commit：df6e019（roadmap）→ b537ce9（R1）→ e1489cd（R2+R3）→ 9871258（文档头+守卫+R4 留痕），origin/source 与 src/main 双端同指针。

后续维护口径：新增拆分点时把文件加进 check-file-split.mjs 的 LIMITS 表即可；R4 触发条件=出现独立变更热点或某类 shim 函数显著增长（见 roadmap R4 段）。
