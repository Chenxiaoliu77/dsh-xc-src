# Deployment

发布链路分三步：本地版本抬升 → CI 前置校验 → 发布后端到端复查。每一步都有明确闸门，
严禁跳步；首次发布时 release 由 `finalize` 创建，前置阶段查远端必然 404。

## 1. 版本抬升（单点化）

版本由 `scripts/release-identity.mjs` 裁决的 5 文件定义；用 `scripts/stamp-version.mjs`
一次性写入，随后 `cargo update -p <主包名>` 同步 Cargo.lock 主包块。
验证：`node --input-type=module -e "import { readReleaseIdentity } from './scripts/release-identity.mjs'; console.log(JSON.stringify(readReleaseIdentity(process.cwd()).versions))"`。

## 2. 构建与产物

Windows 安装包用 `tauri build --bundles nsis`；`--bundles all` 在本机因 WiX 下载截断失败。
产物：`apps/desktop/src-tauri/target/release/bundle/nsis/DSH XC_<version>_x64-setup.exe`。
`scripts/rename-release-assets.mjs` 负责改名为 `Deepseek.Harness.Desktop_<version>_x64-setup.exe`，
并写同名 `.sha256`（格式 `<64hex> *<filename>`），上传到 release。

## 3. 三层闸门（顺序不可颠倒）

1. PR / 常规 CI（`ci.yml`）：`version-consistency`、`asset-gate-selftest`、
   `unwrap-budget` 三个 gate job 全部 success。
2. 发布前置（`release.yml` 的 `verify-assets` job）：下载全部 `release-*` 产物，
   跑 self-test 后用 `--dir` 逐个校验安装包与 `.sha256` 配对；`finalize` 依赖它且要求 success。
   关键约束：此阶段只做本地校验，不查远端。
3. 发布后（`verify-release-assets.yml`，触发 `release: published`）：下载真实 release 产物，
   校验字节哈希与 release 正文哈希；失败写 job summary 并按精确标题查重开 issue。

本地复现命令见 `docs/ci-gates.md`。

## 4. 双端推送与回滚基线

提交推 `origin/source` 与 `src/main`，用 `git ls-remote` 核对两端 SHA 一致。
每次发布保留上一版安装包作为回滚基线，删除旧包用精确路径 `stat` 逐个确认，
避免误删。当前回滚基线：`0.34.1`（126949150 字节，SHA-256 `8b8e8a0bb6e5fec0e26f975d5ecd21d5a8f2698b2009432b2662ae22185a5926`）。

### 4.1 基线恢复（受控回滚）

本地基线损坏、误删或哈希不符时，只从远端 release 资产恢复，不从本地未验证副本恢复。远端资产是唯一权威源。

1. 核实本地状态：`stat -c %s <file>` 与 `sha256sum <file>`，与上面权威值比对；一致则无需恢复。
2. 取远端资产：
   ```bash
   env -u HTTPS_PROXY -u HTTP_PROXY -u https_proxy -u http_proxy \
     gh release download v0.34.1 \
     --repo Chenxiaoliu77/dsh-xc-release \
     --pattern 'Deepseek.Harness.Desktop_0.34.1_x64-setup.exe' \
     --dir <target>
   ```
3. 复验：大小须为 126949150 字节、SHA-256 须为 `8b8e8a0bb6e5fec0e26f975d5ecd21d5a8f2698b2009432b2662ae22185a5926`。
4. 任一项不符立即停止，不落地、不覆盖现有文件；确认一致后才替换基线并重新核对双端指针。

## 5. 更新源一致性

更新源常量必须指向自有仓库，禁止回退到上游：

- `REPO_URL = https://github.com/Chenxiaoliu77/dsh-xc-release`
- `DSH_CORE_URL = https://github.com/Chenxiaoliu77/dsh-xc-kernel/releases/latest/download/`
- 源码公开仓 `https://github.com/Chenxiaoliu77/dsh-xc-src`，私有源 `dsh-xc-zuomian`。

端点验证口径：`releases.atom` 200、kernel latest 302 到 `dsh-0.2.3-alpha.2`、setup 302 到 CDN。
任何更新源改动都必须同步 `docs/ARCHITECTURE.md` 与 `CHANGELOG.md`，并跑端到端端点检查。

### 5.1 kernel release 归档统一

`dsh-xc-kernel` 的 release 归档口径：

- 内核 tag（`dsh-<版本>-<run>`）一律以正式 release 发布（`prerelease=false`），保证 `releases/latest` 端点始终指向最新可用内核；alpha/rc 属内核测试节奏，不做 prerelease 标记。
- 若将历史 tag 改为 `prerelease=true`，当全部 release 均为 prerelease 时 `latest` 端点会 404，更新兜底链（`service/update/meta.rs` 的 atom → latest 降级路径）随之断裂——禁止。
- 桌面端固定 tag 下载（`logs.utils.ts` 的 `releases/download/<tag>`）与 latest 端点并存：前者锚定已验证版本，后者服务新装机拉取最新内核，两者不可混用。
- 归档操作后必须复验三端点：`releases.atom` 200、kernel latest 302、setup 302。