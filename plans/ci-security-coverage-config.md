# 9 维审查 Top1/Top3 配置落地台账

HEAD: b8a645e（本次落地提交）｜基线 ad974e9｜日期 2026-12-03

## 范围

九维审查 Top5 中可当场落地、可验证的纯配置建议（Top1 CVE 自动扫描门禁 / Top3 覆盖率门禁）。Top2(K1 OS keychain)、Top5(RC 依赖升级) 受客观条件限制不在本台账范围。

## 执行状态

| 操作 ID | 目标 | 操作内容 | 预期成果 | 状态 | 验收证据 |
| --- | --- | --- | --- | --- | --- |
| OP-0 | 探测 pnpm audit 基线 | 后台 `pnpm audit --audit-level high` | 拿到本机 CVE 基线 | blocked | registry 网络被阻，两次 wait 超时、文件 0 字节；已 job_kill。CI runner 有网络，门禁不依赖本地基线 |
| OP-1 | dependabot.yml | 新增 .github/dependabot.yml，npm/cargo/github-actions 三生态 weekly | 依赖 CVE 自动 PR | done (verified) | git show b8a645e 含新文件；结构校验 version:2 + 3 ecosystem 命中 |
| OP-2 | CI CVE 门禁 | ci.yml unit job typecheck 前加 `pnpm audit --prod --audit-level critical` | critical CVE 阻断 PR | done (verified) | git diff :290-296 三行；commit b8a645e |
| OP-3 | 覆盖率门禁 | vitest.config.ts coverage.thresholds = lines50/statements50/functions45/branches45 | 覆盖率回退阻断 PR | done (verified) | 基线实测 lines54.01/statements53.86/functions50.75/branches48.7；带阈值重跑 COV_THRESHOLD_EXIT=0 |
| OP-4 | jsx-a11y lint | 评估离线落地可行性 | 无障碍 lint 规则 | blocked | eslint-plugin-jsx-a11y 未安装、无网络安装；53 个 tsx 组件；给方案不强推 |
| OP-5 | 回归验证 | 当场重跑 typecheck + test:unit | 零回归 | done (verified) | TYPECHECK_EXIT=0；TEST_EXIT=0，110 passed\|2 skipped，1006 passed\|48 skipped（15:40:11 实测） |

## 覆盖率阈值设定依据

基线（json-summary total）：lines 54.01% / statements 53.86% / functions 50.75% / branches 48.7%。阈值设为 50/50/45/45，留约 4 个百分点缓冲，避免测试波动误报；带阈值实测 COV_THRESHOLD_EXIT=0 验证门禁可通过。

## 重开门槛

OP-0/OP-4 均因本机无 registry 网络被阻。重开条件：CI runner（有网络）首次运行 dependabot/audit，或安装 eslint-plugin-jsx-a11y 后启用规则。
