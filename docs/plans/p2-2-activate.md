# 执行计划：P2-2 远端核心切换与回滚

## Source
User request: 执行全部建议（目标/操作内容/预期成果/优先级），逐条详细实施，逻辑连贯、功能完整。
Execution source: 上一轮建议2（P1）——落地 P2-2 远端核心切换与回滚。
Anchor: docs/plans/remote-core-unification.md §0 PR 表 P2-2=NOT STARTED、前置 P2-1 #1565 MERGED；§4.3 capabilities 远端 activate/removeSlot 待补；§6.3 P2-2 依赖评审结论。

## Goal
在远端机器已有版本槽位之间切换当前核心（目录互换 + 重启远端实例 + 重建连接），回滚即切回原槽位。

## SCOPE (in)
1. packages/builtin-plugin-remote/src/shared/core.ts：REMOTE_CORE_CAPABILITIES 增 activate（removeSlot 属依赖本 PR 的 P2-3，本 PR 不加，避免能力漂移）。
2. packages/builtin-plugin-remote/src/shared/remote-endpoints.json：增 POST /api/tauri/remote/core/activate。
3. packages/builtin-plugin-remote/src/host/service/core.utils.ts：增 buildCoreActivateScript(slot) 独立脚本（占用声明 + 存在性检查 + 原子换树）。
4. packages/builtin-plugin-remote/src/host/service/core.ts：增 activate(targetId, slotKey) 行操作，复用槽位占用声明与 bootstrap 事件流。
5. packages/builtin-plugin-remote/src/host/service/machine.ts：切完调用 disconnect 触发重启/重连。
6. packages/builtin-plugin-remote/src/host/server/routes/core.activate.post.ts + index.ts/index.utils.ts/index.types.ts：新增路由与校验。
7. apps/desktop/src-tauri/src/bridge/remote.rs：REMOTE_ENDPOINTS 增 activate 端点（生成端点数==白名单守卫自动覆盖）。
8. packages/builtin-plugin-remote/src/host/service/core.test.ts：resolve capabilities 断言同步 + activate 冒烟测试。
9. docs/plans/remote-core-unification.md：§0 PR 表 P2-2 状态、§4.3 capabilities 远端 activate 行转 OK（removeSlot 行留 P2-3）、§6 阶段表 P2-2、§6.3 结论落实记录。

## OUT OF SCOPE (do not touch)
apps/desktop/src/apis/remote.ts、apps/desktop/src/ui/config/**、packages/builtin-plugin-remote/src/client/apis/**、bootstrap.utils.ts 首装路径、docs/specs/**、crates/**、README*、package.json、Cargo.toml。

## Execution Contract
# Execution Contract: P2-2 remote core activate
Each unit: preflight -> minimal edit -> verify -> checkpoint (Step/Task status/Verification/Changed/Evidence/Next). Never reset overlapping working-tree changes. Do not touch OUT OF SCOPE paths.
OUT OF SCOPE (do not touch): apps/desktop/src/apis/remote.ts, apps/desktop/src/ui/config/**, packages/builtin-plugin-remote/src/client/apis/**, packages/builtin-plugin-remote/src/host/service/bootstrap.utils.ts, docs/specs/**, crates/**, README*, package.json, Cargo.toml

## Task list (topological order)
1. capabilities + 共享端点 JSON + Rust 白名单（契约面）
2. core.utils 激活脚本 + core.activate 服务方法 + machine.disconnect 重连
3. HTTP 路由 core.activate.post + 校验/类型/注册
4. 测试同步：core.test.ts capabilities 断言 + activate 测试
5. 计划文档状态回写
6. 验证：eslint/tsc/vitest/Rust 白名单守卫/full-verify/budget
7. 提交推送双端