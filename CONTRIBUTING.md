# Contributing

本项目为 Electron + Tauri 双层架构桌面客户端，仓库根目录是 pnpm workspace，
`crates/` 下子仓库与主仓库统一提交、统一推送。动手前先读 `AGENTS.md` 的规范路由矩阵，
按修改路径叠加 `docs/specs/` 下对应规范；通用改动以 `docs/specs/development.md` 为基线。

## 分支与提交

- 主仓库分支 `source`，公开源码镜像 `dsh-xc-src` 的 `main`；两者必须指向同一 commit。
- 提交信息遵循 Conventional Commits：`feat|fix|refactor|docs|chore|perf(scope): 描述`。
- 一次提交只做一件事；发布版本抬升单独成 commit，不夹带功能改动。
- 提交前工作树必须干净，子仓库指针按 `AGENTS.md` 的 INFO 条款一并更新。

## 本地验证（提交前必跑）

```bash
node .github/scripts/verify-local-assets.mjs --self-test
node scripts/check-unwrap-budget.mjs check
node --input-type=module -e "import { readReleaseIdentity } from './scripts/release-identity.mjs'; console.log(JSON.stringify(readReleaseIdentity(process.cwd()).versions))"
node .github/scripts/check-mobile-release.mjs
./node_modules/.bin/eslint .
cargo check --locked --manifest-path apps/desktop/src-tauri/Cargo.toml
```

完整等价验证脚本为 `.temp/full-verify.sh`（本地草稿区，不跟踪）。CI 等价命令：
`eslint . --ignore-pattern '.dsh-project-memory/**'`；`.dsh-project-memory` 由本机记忆插件生成，
未跟踪且不进 CI checkout，本地全量 lint 必须排除它。

## 版本单点化

版本身份由 5 个文件共同裁决，必须一致：`package.json`、
`apps/desktop/package.json`、`apps/desktop/src-tauri/Cargo.toml`、
`apps/desktop/src-tauri/Cargo.lock`（主包块）、`apps/desktop/src-tauri/tauri.conf.json`。
统一入口是 `scripts/release-identity.mjs` 的 `readReleaseIdentity()` 与
`scripts/stamp-version.mjs`；CI 的 `version-consistency` job 会校验。
禁止手工单点改版本号，避免 Cargo.lock 漂移导致发布产物带错版本。

## 双端推送

提交后同时推私有源 `origin/source` 与公开源 `src/main`，两端指针必须一致：

```bash
git push origin source
git push src main:main
git ls-remote origin refs/heads/source
git ls-remote src refs/heads/main
```

推送走 TUN 透明代理，清空 `HTTPS_PROXY`/`HTTP_PROXY`；凭据取 git credential manager，
`HOME=C:/Users/Administrator`，`GIT_CONFIG_GLOBAL` 指向隔离的 credential 配置。
本机脚本 `.temp/push-both.sh` 封装了上述口径。推送后用 `git ls-remote` 核对两端 SHA，
不看 push 输出（常被代理吞掉）。

## 发布

发布闸门顺序、三层校验与回滚基线见 `docs/ci-gates.md` 和 `docs/deployment.md`。
PR 阶段跑 `ci.yml`（含 unwrap 棘轮、版本一致性、闸门 self-test）；
发布前置跑 `release.yml` 的 `verify-assets`（只校验本地产物，不查远端）；
发布后由 `verify-release-assets.yml` 做端到端复查并按需开 issue 告警。