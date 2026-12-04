# CI Gates

发布资产完整性采用三层闸门，避免「前置查远端 404」这类设计缺陷再次出现。

## 1. PR / 常规 CI（`ci.yml`）

- `version-consistency` job：调用 `readReleaseIdentity()` 校验全部版本文件一致。
- `asset-gate-selftest` job：`node .github/scripts/verify-local-assets.mjs --self-test`，四组 fixture（正常 / 指纹篡改 / 指纹缺失 / 嵌套目录）。
- `native` job：`Dev webview probe self-test` step 跑 `node .github/scripts/verify-dev-webview.mjs --self-test`，11 组离线 fixture（竞态空 targets / about 版本缺失 / 中文 UI bodyLen=201 / 阈值 50 边界等）固化白屏回归判定逻辑。真实 CDP 回归保留 live 模式，需 running dev + dsh web(3081)，不作为 CI 门禁（无此环境硬接必 flake）。
- 上述 job 均 `needs: pre_job`，跳过标志由 skip-duplicate-actions 控制。

## 2. 发布前置闸门（`release.yml` 的 `verify-assets` job）

- `needs: [prepare, build-macos, build-windows, build-linux]`。
- 下载全部 `release-*` 产物后，先跑 self-test，再跑 `--dir release-assets` 逐个校验安装包与同名 `.sha256` 配对。
- `finalize` job 的 `needs` 包含 `verify-assets`，且 `if` 要求 `needs.verify-assets.result == 'success'`。

**关键约束**：前置闸门只做本地产物校验，不做远端校验。首次发布时 release 由 `finalize` 创建，此刻查远端必然 404。远端校验由第 3 层承担。

## 3. 发布后端到端复查（`verify-release-assets.yml`）

- 触发：`release: published` 或手动 `workflow_dispatch`（指定 tag）。
- `verify-release-assets.mjs --tag` 下载真实产物，校验字节哈希与 release 正文哈希。
- 校验 step 设 `continue-on-error: true`，收尾 step 写 job summary；失败时按精确标题查重开 issue（`gh api "repos/${GH_REPO}/issues?state=open&per_page=100"`），规避 `gh issue list --search` 的索引延迟窗口。

## 本地复现

```
node .github/scripts/verify-local-assets.mjs --self-test
node .github/scripts/verify-local-assets.mjs --dir <产物目录>
node .github/scripts/verify-dev-webview.mjs --self-test
node --input-type=module -e "import { readReleaseIdentity } from './scripts/release-identity.mjs'; console.log(JSON.stringify(readReleaseIdentity(process.cwd()).versions))"
```
## 4. dev/prod WebviewSetup 形态差异（白屏回归契约）

桌面主窗口有两套互斥形态，改 `apps/desktop/src-tauri/src/desktop/builder.rs` 时必须对齐，否则 dev 版白屏：

| 形态 | 触发条件 | WebviewSetup | 内容承载 |
| --- | --- | --- | --- |
| 生产 / 注入态 | `!debug_assertions` 或 `dsh-shell-dev` feature 或无 `dev_url` | `.browser_host()` 租约模式 | ShellInjection 注入，主窗口直接导航 |
| 开发 / webview-tag 态 | `debug_assertions && !dsh-shell-dev && dev_url.is_some()` | 不启用 browser_host | 页面内 `<webview src>` 承载 dsh web |

**双根因（commit c7cbd11 修复，勿回退）**：
1. dev 误启用 `browser_host()` 租约 → 页面 `<webview>` 从未 `acquire()` 租约 → `will-attach-webview` 被 `preventDefault` → guest 帧不加载（白屏）。
2. dev `get_runtime_info` 的 `service_url` 无 token → 页面级直连 dsh web 被认证拒绝（About 同时显示 `-`）。

**守卫契约**：
- 形态判定由 `builder.rs` 同文件纯函数 `use_browser_host(debug, shell_dev, has_dev_url)` 单点裁决，WebviewSetup 分支与 ShellInjection 分支共用，真值表单测守护。
- 该函数由编译期 `cfg!(debug_assertions)` 派生，release 恒返回 true → 生产路径字节级不变。
- dev 分支注入的 token 来自内核启动输出 `auth::launch_url(port)`，非硬编码。
- 禁止源码反查型测试（见 `docs/specs/testing.md` D1）；改形态必须更新真值表而非改断言。

**回归验证**：dev 版起后用 CDP 取 guest target + 宿主帧 `get_desktop_about`，断言 version=0.34.1、repo 指向自有仓、界面非白。


## 5. CI 状态巡检工具与接入裁决

`.github/scripts/ci-status.mjs` 是 CI 状态的一键巡检工具：`node ci-status.mjs <完整40位sha>`，输出四态裁决并配 exit code（PASS=0 / FAIL=1 / PENDING=0 / SUPERSEDED=0，run 整体 cancelled 且无失败 job 时判 SUPERSEDED 而非 FAIL，cancelled 的 job 视为顶替中性），可用于本地或脚本串联。

- `head_sha` 过滤要求完整 40 位 SHA，短 SHA 一律返回 NO_RUN。
- **不接入 ci.yml**：工具依赖 git credential 取 token，且 FAIL/PENDING 的 exit code 会干扰 workflow job 自身的结论语义；巡检定位是本地/事后工具，不是流水线闸门。
- run 整体 `conclusion=cancelled` 通常是新推送顶替（同分支并发组），不等于失败；逐 job 终态才是判定依据。

## 6. 依赖安全与覆盖率门禁（2026-12-03 新增）

- `.github/dependabot.yml` 覆盖三生态：npm（根目录，weekly/monday，open-pull-requests-limit 10，按 `dsh-runtime` / `build-and-test` / `types` 分组）、cargo（`/apps/desktop/src-tauri`，weekly/monday，limit 5）、github-actions（根目录，weekly/monday，limit 5）。
- `.github/workflows/ci.yml` 的 `unit` job 在 typecheck 前新增 `Dependency CVE audit (production, critical)` step，命令 `pnpm audit --prod --audit-level critical`：只扫生产依赖、只卡 critical 级漏洞，避免 dev 依赖噪声让 CI 长期红灯。
- `vitest.config.ts` coverage thresholds 初设 `{ lines: 50, statements: 50, functions: 45, branches: 45 }`；2026-12-04 按实测基线（Lines 54.01 / Statements 53.86 / Functions 50.75 / Branches 48.7）上调为 `{ lines: 52, statements: 52, functions: 48, branches: 46 }`（留约 2pt 缓冲）。覆盖率低于阈值时 `pnpm exec vitest run --coverage` 非零退出。
- 本地核验：`pnpm exec vitest run --coverage`（阈值门禁离线可跑；`pnpm audit` 依赖 registry 可达，本机网络受限时以 CI runner 结果为准）。
