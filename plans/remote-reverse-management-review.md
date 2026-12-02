# P3 远端插件与档案反向管理 — 评审报告

状态：评审产出（NOT STARTED → 设计评审完成，待用户批准实施）。前置：P2-2/P2-3 已实施（remote core activate/removeSlot）。

## 1. 需求定义

「反向管理」= 把同步面板从单向（本机 → 远端推送）升级为双向：在宿主 UI 上查看远端机器当前的插件版本、档案（profile/会话归档）状态，并执行远端侧的卸载/清理操作。计划文档 §325 标注改动面「是（最大）」。

## 2. 现状能力盘点（只读实测）

- 远端能力声明：shared/core.ts `REMOTE_CORE_CAPABILITIES = ['listVersions','installVersion','activate','removeSlot']`（P2-2/P2-3 后）；无插件反向查询能力。
- 桥接层：bridge/remote.rs REMOTE_ENDPOINTS 白名单 + remote-endpoints.json 双闸门（含 Rust 守卫测试 remote_whitelist_matches_generated_endpoints）。
- 远端探测原语：core.utils.ts `remoteCopiesProbeCommand()` 探测 $HOME/.dsh-desktop/dependencies 目录；bootstrap.utils.ts `buildCoreVersionInstallScript`/REINSTALL 幂等。
- 服务端路由：`core.*` 六条（P2-2/P2-3 新增 activate/remove）；`machines.*` 十一条；`sync.apply`/`sync.preview` 单向同步。
- 任务流：tasks.ts（create/append/since/forget）+ ::dsh 事件流 + events.ts 环形缓冲，反向操作可完整复用。

## 3. 缺口分析

| 缺口 | 位置 | 说明 |
| --- | --- | --- |
| 远端插件枚举接口 | 无 | 需要 remote 端探测已部署插件版本/槽位（复用 remoteCopiesProbeCommand 模式扩展） |
| 远端档案枚举接口 | 无 | 需探测远端 profile/会话归档目录，权限与隐私边界需先定义 |
| capabilities 扩展 | shared/core.ts | 新能力进 REMOTE_CORE_CAPABILITIES 或独立 REMOTE_PLUGIN_CAPABILITIES，UI 按 capability 裁剪 |
| 白名单同步 | remote.rs + remote-endpoints.json + index.types.ts | 每条新路由三处同步 + Rust 守卫测试 |
| 反向卸载安全边界 | 无 | 远端侧删除操作必须避开活动槽位/占用声明锁（复用 P2-3 的 remoteSlotClaimShell + active 不可删守卫） |

## 4. 风险与裁决点

1. **改动面最大**：触及 genapi 生成产物（client/apis）+ Rust 白名单 + UI 聚合层三链路，建议按「先枚举（只读）后操作（写）」两阶段提交。
2. **隐私边界**：远端档案枚举暴露用户会话数据，需在 capabilities 里显式开关，默认关闭。
3. **与 sync 单向流的冲突**：反向卸载后 sync marker 会判定需要重推——需定义「远端清空 = 本机是否重新推送」的语义（建议：保持现状，反向卸载只用于回收空间，marker 逻辑不动）。
4. **计划文档 §432 已预留裁决**：是否需要「远端插件列表」接口先于 P2 落地，取决于用户是否真的需要——实施前需用户确认需求优先级。

## 5. 建议实施顺序（待批准）

1. 阶段 A（只读）：远端插件/档案枚举接口 + capabilities 声明 + UI 只读展示。
2. 阶段 B（写操作）：远端插件卸载（复用槽位守卫）+ 档案清理（默认关闭，capability 开关）。
3. 每阶段独立 PR，全量验证四关 + 三端推送。
