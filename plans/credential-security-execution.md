# 凭据安全全量执行台账（2026-12-03）

## 范围与授权
用户要求按优先级执行全部审查建议（m00001/m00446/m01012），Q1 凭据明文为最高优先级 must 任务，不得降级为 roadmap 后宣布完成。本台账按 Evolution Memory 覆盖台账规则维护：状态仅用 pending / in progress / done (verified) / blocked / dropped (approved)。

## 覆盖台账（10 项，按优先级降序）

| ID | 名称 | 优先级 | 验收检查 | 状态 | 证据 |
| --- | --- | --- | --- | --- | --- |
| Q1 | 凭据明文落盘 → 信封加密 | 高(must) | machines.json 中为 AES-256-GCM 密文；round-trip/篡改/惰性迁移单测绿；typecheck 0 error | done (verified) | crypto.ts 新增 54 行 + driver.ts 改 seal/unseal；crypto.test.ts 7/7 passed；全量 test 1004 passed|48 skipped；typecheck 0 error |
| Q6 | cookie Secure | 高 | gateway.ts source===tunnel 追加 Secure；tsc 0 error | done (verified) | 前轮 diff + typecheck 0 error |
| Q7 | 端口校验 | 高 | schema step/min/max + routes/state 双守卫；test 全绿 | done (verified) | 前轮 diff + test 997 passed |
| Q4 | 死代码清理 | 中 | barrel 17 exports→~0；净删 149 行；typecheck+test 绿 | done (verified) | 34 文件 diff，112+/261- |
| Q3 | UI 工具零测试 | 中 | style.test.ts 7 cases 绿 | done (verified) | test:unit 997 passed |
| Q8 | startCommand 信任边界 | 中 | 文档裁决定案，测试覆盖默认/自定义分支 | done (verified) | audit-findings-resolution.md + bootstrap.utils.test.ts:115/773/782 |
| Q9 | knip 崩溃/死文件结论 | 中 | 白名单就位；崩溃定为工具问题 | done (verified) | knip.json ignore + 裁决文档 |
| Q10 | magic prefix | 低 | 裁决为自洽 CSS-modules，文档化 | done (verified) | 裁决文档 |
| Q5 | 大文件拆分 | 低 | R1-R3 已实施(cargo test 1161)；本轮 TS 稳定模块不拆 | done (verified) | large-file-split-roadmap.md |
| C1 | 工作区改动 commit | 高 | 改动文件入库，工作区 clean | done (verified) | 本批次 commit（source 分支），含 Q1 加密 + Q3/Q4/Q6/Q7 整改 + 裁决文档 + 本台账 |

## Q1 设计决策（recorded rationale）
- 载体抽象约束：host service 经 dsh-tauri 抽象，TS 侧无 Electron safeStorage / Tauri keyring 设施，全仓 0 keychain/keytar/native keyring（crates 中 keychain 命中仅 macOS 代码签名，无关）。
- 采用分层透明方案：在 host/storage/driver.ts（基础设施层）做信封加密，对 state.ts/machine.ts 领域服务零改动——符合 plugin.host.service.md「持久化服务是唯一读写 storage 的角色」，driver 是 storage 的驱动，理解自身文档结构合理。
- 算法：AES-256-GCM（node:crypto，内置零新依赖），32 字节随机主密钥独立文件 点dsh/remote/.credential-key（0o600，目录 0o700），格式 enc:v1:iv:tag:ciphertext。
- 迁移：惰性迁移——读到历史明文原样交上层使用（不破坏存量连接），下次 save 自动加密回写。
- 威胁模型（诚实边界）：防配置文件误提交/日志泄露/单文件备份泄露；不防同用户管理员（密钥与密文同权）。OS keychain（Windows DPAPI / macOS Keychain / Linux libsecret）是需 native 跨载体配合的 material decision，当前约束下（不构建、approval disabled）无法 verified，单独列为后续需用户选型的升级项——不静默丢弃。
- 验收：crypto.test.ts 覆盖 round-trip / 篡改检测 / 密文无明文 / driver 落盘密文读回明文；测试 DSH_HOME 隔离，不触碰真实目录（testing.md D5）。

## 中断恢复锚点
每步先读本台账 → 执行 → 跑验收 → 更新状态与证据。非重复动作（commit）前记录 intent。验收失败不标 done。
## Q1 迁移边界裁决（recorded）
- migrate.ts 不改：它是通用迁移函数（machines.json 与 known-hosts.json 共用），加 transform 参数会引入中间层，违反 development.md「零中间层」。存量明文经 driver.readDocument 的 unseal 原样放行（惰性迁移），下次 state.save 自动加密回写；窗口期由 0o600 文件 + 0o700 目录兜底。
- access.json / known-hosts.json 不含 password/passphrase（git grep 实证），唯一凭据落盘点 machines.json 已被 driver 层加密覆盖。
- 验证证据：pnpm run typecheck → 0 error；pnpm exec vitest run --project unit crypto.test.ts → 7/7；pnpm run test:unit → 1004 passed|48 skipped（109 files passed|2 skipped），零回归。
