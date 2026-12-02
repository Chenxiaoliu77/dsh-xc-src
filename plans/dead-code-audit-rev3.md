# 死代码审计 rev3 — 收口报告

审计基线：rev2（23 项确认死符号 + 6 文件 + 17 依赖）→ 执行（daa651b）→ 回流防护与误报修正（c53d338）→ 豁免机制（2f6083b）。

## 执行成果

| 阶段 | commit | 动作 | 验证 |
| --- | --- | --- | --- |
| rev2 清理执行 | daa651b | 22 死符号 + 5 文件 + 17 依赖 + catalog/patch | eslint/tsc/vitest/full-verify 四关绿 |
| 回流防护 | c53d338 | genapi.config.ts 恢复 + stripDeadClientApis 过滤 + 6 隐式依赖恢复 | CI 15/15 绿 |
| T2 batch1 | 6bdadf1 | 13 类型去 export + redactTunnel 死码 + import 清理 | 四关绿 |
| 豁免机制 | 2f6083b | knip ignoreExportsUsedInFile×10 + genapi ignore×7；DeferredRequest 去 export | eslint/tsc 绿 |

## 误报率实测（三轮数据）

| 数据源 | flagged | 复核后真实 | 误报率 |
| --- | --- | --- | --- |
| rev2 死符号候选 | 24 | 23（PathOpenError 降级） | 4% |
| T2 batch1（无豁免 knip） | 92 | 14 | 85% |
| T2 batch2 store 组 | 34 | 0 | 100% |
| T2 batch3 散件 | 22 | 1 | 95% |

结论：knip 对「跨文件 type import」「CLI 约定式入口」「生成产物」三类场景误报率 85-100%，豁免机制（ignoreExportsUsedInFile + genapi ignore）是必配项，动刀前 rg 词边界复核是硬闸门。

## 遗留状态

- knip 残余 flagged：exports 17 + types 39（已豁免后），其中 store 组 34 个经复核 100% 为跨文件活引用，保留。
- 全量单测基线：990 passed / 4 failed（instance/plugins-sync 端口环境差异，与本轮无关）/ 44 skipped。
- 未使用文件 2 个（knip files=2）与依赖维度（deps 9/devDeps 37/unlisted 5）属下一阶段评估范围，非本轮死码口径。
