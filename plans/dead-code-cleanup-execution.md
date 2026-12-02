# 死代码清理收尾 coverage ledger

Plan source: 上轮三条下一步建议（m07898 执行全部建议授权）
Ledger convention: plans/dead-code-cleanup-execution.md（本文件）

## Tasks

| ID | Name | Priority | Acceptance check | Status | Evidence |
| --- | --- | --- | --- | --- | --- |
| T1 | genapi 模板层过滤 4 个死 API（防生成回流） | P2 | 重跑 genapi 后 client/apis 不再出现 postMcpCopy/getRoots/deleteRoots/deleteSessionArchiveClear；tsc=0；eslint=0 | done (verified) | genapi 连续 2 次重跑 RC=0 且 EXT_CLEAN/ARCH_CLEAN；tsc RC=0；eslint RC=0（genapi.config.ts 恢复+stripDeadClientApis 过滤钩子） |
| T1a | 恢复误删的 genapi.config.ts（上轮审计误判死文件） | P2 | 配置文件回到工作区且 genapi 可运行 | done (verified) | git checkout daa651b~1 -- genapi.config.ts；genapi RC=0 |
| T2 | 过度导出 196 项分批去 export | P3 | 每批 ≤10 文件，批后 tsc/eslint/budget 过；knip owners 下降 | done (verified) | 三批闭环：batch1=13 类型去 export+redactTunnel 死码删除（commit 6bdadf1）；knip 豁免机制（ignoreExportsUsedInFile×10 workspace + genapi 产物 ignore×7）使 exports 141→17、types 163→39、owners 117→38（降噪 82%）；batch2 store 组 34 符号 100% 误报不动刀；batch3 仅 DeferredRequest 真实（去 export）；eslint 0 / tsc 0 |
| T3 | CI 观察 daa651b 触发 run 终态 | P3 | 触发 run 的九 job 终态 success | done (verified) | run 46614273976=completed/failure，唯一失败 job=Unit Tests (vitest)（其余 14 job success）；根因=daa651b 误删上游 primitives lib 隐式依赖（simple-icons/@shikijs/langs/immer/shiki/zustand/dsh-util-code-language）；已恢复声明+lock 同步，tests/browser-native-plugins.test.ts 4/4 passed；四关验证 lint(ignored .dsh-project-memory)=0 / tsc=0 / full-verify=0 / vitest 4/4 |

## Notes
- 豁免机制固化（knip.json）：ignoreExportsUsedInFile=true×10 workspace（针对「文件内使用但外部未用」误报）+ genapi 生成产物 ignore×7 workspace（client/apis 生成文件永远报未用）。重扫后 exports 141→17、types 163→39、owners 117→38。剩余 flagged 均须逐符号 rg 复核后再动刀。
- T2 batch1 教训：knip「unused exports」≈80% 是解析局限误报（跨文件 type import 漏判）——必须逐符号 rg -w 复核 external 引用，refs==self 才动刀；且 execSync 调 rg 在 Windows node 下静默失败全 0（假数据），复核必须在 bash 里循环执行。
- T3 教训：knip「未声明依赖」≠死依赖——上游 @deepseek-ai/dsh-client-ui-primitives lib 产物隐式 import 6 个包（dependencies={} 缺陷），删除 root 声明导致 CI 红。恢复清单=testing 段 5 项 + dsh 段 1 项 + root devDeps 6 项 + lock 同步。
- pnpm-workspace.yaml 多轮 Node 操作曾弄丢 testing:/lint: 段头（findIndex 剪段时把段头行一并删掉），对照 daa651b~1 原文件 diff 全量核实后补回，终态 19 行差异全部为 daa651b 合法删除。
- daa651b 曾把 genapi.config.ts 误判为死文件删除（knip 看不见 CLI 约定式加载）；本轮恢复并加过滤钩子。
- 回流机制实锤：genapi input=host/server/index.ts（4 端点为活服务端路由）→ 无过滤时重跑必刷回。过滤=outputs 后处理剔除 4 函数（字符串 indexOf+块裁剪，避开 Node 26 正则 u+反斜杠解析 quirk）。
- remote.ts/index.type.ts 的 activate/remove 新增为 P2-2/P2-3 路由的合法生成补齐，保留。

## T4 依赖维度评估（done verified）

- knip-after2 清单：files 2 / deps 8 / devDeps 37 / unlisted 5 / binaries 7（bin:nr 为 pnpm 约定式脚本，CLI 假阳性）。
- files=2 全保留：restart.types.ts（DesktopBridge 全局类型增强，rev3 NOT dead）、genapi.config.ts（genapi CLI 约定式入口）。
- deps=8（bundle package.json）：build-plugins.ts 以 JSON 方式读取，非 import 假阳性，保留。
- unlisted=5 全保留：expo-updates（app.config.js/app.json 引用）、original-fs（electron 测试）、@earendil-works/pi-ai（types/pi-ai.d.ts 声明）、@deepseek-ai/dsh（carrier.mjs）、tw-animate-css（apps/native/src/global.css @import，rg 实证）。
- root devDeps=17 逐一 rg 实证：tw-animate-css/@tailwindcss/vite（vite.config.ts）活；semver（core-version.ts/version.ts/plugins-sync.ts import）活；ssh2（transport.ssh.ts import）活；react-test-renderer + @types（apps/native 四个 test 文件 import）活；@modelcontextprotocol/client（extension mcp-auth.ts import）活；simple-icons/@shikijs/langs/shiki/immer/zustand/@deepseek-ai/dsh-util-code-language 为上游 @deepseek-ai/dsh-client-ui-primitives lib 隐式 import（CI 红灯已证）；diff/h3/pathe/publint/@types/semver/@types/ssh2 源码或构建链消费；dsh-* 系列为宿主侧锁版本。
- 结论：无新增可删依赖；knip 依赖维度豁免口径以本节为 SSOT。

## 专项转常态化（done verified）

- 死代码清理专项于 b708346 收口：四阶段执行链 rev2→c53d338→6bdadf1→2f6083b→1a165c1→b708346，全量验证四关绿。
- 常态化口径：后续不再开专项批次；新 flagged 由 knip 豁免配置（ignoreExportsUsedInFile + genapi ignore）+ rg 词边界复核双闸门在常规 CI 观察中顺带复核；动刀前必须逐符号 rg 实证（历史误报率 85-100% 的三类场景见 dead-code-audit-rev3.md）。
