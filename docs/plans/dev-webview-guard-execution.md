# dev WebviewSetup 形态差异固化 — 执行台账

## Objective（目标）
承接 commit c7cbd11（dev 白屏双根因修复），把一次性人工 CDP 取证固化为可复用的知识、抽检与自动化契约，防止后续改 builder.rs 再踩同一坑。

## Scope（范围）
- 纳入：docs/ci-gates.md（形态差异文档）、帮助菜单三链接抽检、builder.rs 同文件形态判定纯函数 + 单测、提交推送双端。
- 排除：不改生产 browser_host 行为、不改运行中的 dev 实例、不动子仓库指针、不改 docs/specs/ 规范文档（已固定禁止修改）。

## Assumptions（假设）
1. HEAD=c7cbd11、分支 source、双端同 SHA、工作树仅子模块 CRLF 噪音（已核实）。
2. 三条建议=已批准计划（用户 m06034「执行全部建议」直接授权）。
3. testing.md 禁止源码反查型测试 → 建议 3 改用真值表纯函数契约测试。
4. development.md 零中间层 → 判定函数定义在消费它的 builder.rs 同文件内，不新建文件。

## Phases & Tasks（阶段与任务清单）

| ID | 优先级 | 阶段 | 依赖 | 并行 | 任务 | Done-when（可观测验收） |
| --- | --- | --- | --- | --- | --- | --- |
| T1 | P2/高 | 文档固化 | 无 | 可与 T2 并行 | 在 docs/ci-gates.md 增「dev/prod WebviewSetup 形态差异」章节，写清双根因与守卫契约 | 章节存在且含双根因关键词；git diff --check RC=0 |
| T2 | P3/中 | 链接抽检 | 无 | 可与 T1 并行 | 抽检帮助菜单三链接（documentation/desktop-feedback/harness-feedback）自有 URL 可达 | 三 URL HTTP 200 或有明确结论；证据入 ledger |
| T3 | P3/中 | 自动化守卫 | T1 | 否 | builder.rs 增同文件纯判定函数 + 8 组真值表单测，覆盖 dev/prod 全部形态 | cargo test 该用例 pass；8 组合全覆盖；budget 只降不升；cargo check RC=0 |
| T4 | 交付 | 全量验证+推送 | T1,T2,T3 | 否 | full-verify 全绿 → 提交 → 推双端 → 交付报告 | 双端同 SHA；工作树净；三段式+我的建议+最优选择 |

## Checkpoints（阶段门控）
- CP1（T1+T2 后）：文档与抽检均有证据，方可进 T3。
- CP2（T3 后）：cargo test + cargo check + budget 三绿，方可进 T4。
- CP3（T4 后）：双端同 SHA + 工作树净 + 交付文本输出，方可宣布完成。

## Change Policy（变更策略）
- 常规可逆（文档措辞、测试命名、纯函数等价改写）：在授权内自行裁决并记录。
- 越界（改生产 browser_host 行为、动子模块指针、改规范文档、扩大范围）：停止受影响任务，上报决策。

## Replanning Triggers（重规划触发）
- cargo test 真值表任一组合不符预期 → 停 T3，回读 cfg 语义。
- 链接抽检发现自有 URL 不可达 → 停 T2，上报是否改链接。
- 双端推送失败 → 停 T4，按 partial effects 核对后再决定重试。

## Objective Traceability（目标追溯）
T1→防回归知识；T2→链接正确性验证；T3→把人工取证固化为 CI 可跑契约；T4→端到端闭环。全部指向 Objective。

## Execution Ledger（执行记录）

| ID | 状态 | 证据 | 边界检查 |
| --- | --- | --- | --- |
| T1 | done | git diff --check RC=0；ci-gates.md:32-51「dev/prod WebviewSetup 形态差异」章节含双根因/守卫契约/回归验证 | 无生产行为改动，仅文档追加，边界内 |
| T2 | done | curl -sL（清代理走 TUN）：dsh-xc-src#readme=200、dsh-xc-src/issues=200（两菜单项共用该 URL） | 只读 GET，无副作用，边界内 |
| T3 | done | cargo test --locked webview_mode_tests：1 passed/0 failed（8 组真值表）；cargo check --locked RC=0（22.52s）；budget 3200/3214 production 11/25 improved=14 不升；git diff --check RC=0 | 同文件纯函数无新中间层、0 注释、不碰生产 browser_host 行为，边界内 |
| T4 | done | full-verify.sh RC=0（node --check ×4、budget 3200/3214、release identity 0.34.1 五文件、check-mobile rc=0、selftest 四例、YAML parse ×3）；全仓 eslint RC=0；git diff --check RC=0；提交与双端推送见交付报告 | 仅 3 文件在授权范围内（builder.rs、ci-gates.md、本台账）；未改生产行为/子模块指针/规范文档，边界内 |
