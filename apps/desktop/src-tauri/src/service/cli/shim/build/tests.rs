    use super::super::test_util::{
        sample_app_dir, sample_dsh_home, sample_shim_paths, shim_paths_for, temp_dir,
    };
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn dsh_shims_omit_native_bridge_for_directory_core() {
        let paths = sample_shim_paths();
        for content in [
            build_cmd_shim(&paths, &sample_dsh_home()),
            build_ps1_shim(&paths, &sample_dsh_home()),
            #[cfg(not(windows))]
            build_sh_shim(&paths, &sample_dsh_home()),
        ] {
            assert!(!content.contains("--require"), "{content}");
            assert!(!content.contains("asar-native.cjs"), "{content}");
            assert!(content.contains("--input-type=module"), "{content}");
        }
    }

    #[test]
    fn dsh_shims_require_native_bridge_for_asar_core() {
        let mut paths = sample_shim_paths();
        paths.dsh_bin = sample_app_dir().join("core.asar/lib/bin.js");
        for (content, launch) in [
            (
                build_cmd_shim(&paths, &sample_dsh_home()),
                r#""%NODE%" --require "%~dp0asar-native.cjs" --input-type=module"#,
            ),
            (
                build_ps1_shim(&paths, &sample_dsh_home()),
                "& $node --require (Join-Path $PSScriptRoot 'asar-native.cjs') --input-type=module",
            ),
            #[cfg(not(windows))]
            (
                build_sh_shim(&paths, &sample_dsh_home()),
                r#"exec "$NODE" --require "$(dirname "$0")/asar-native.cjs" --input-type=module"#,
            ),
        ] {
            assert!(content.contains(launch), "{content}");
        }
    }

    #[cfg(windows)]
    #[test]
    fn cmd_shim_contains_baked_paths() {
        let paths = sample_shim_paths();
        let content = build_cmd_shim(&paths, &sample_dsh_home());
        assert!(content.contains(r"C:\Users\test\AppData\Roaming"));
        // 解析后的依赖入口直接烘焙进 shim（不再有 APP_DIR 相对拼接）
        assert!(content.contains(&paths.dsh_bin.to_string_lossy().to_string()));
        assert!(content.contains(&paths.node_bin.to_string_lossy().to_string()));
        assert!(content.contains(r"C:\Users\test\.dsh"));
        assert!(!content.contains("data/dsh"));
        assert!(content.contains("%*"));
    }

    #[test]
    fn cmd_shim_escapes_percent() {
        let dir = PathBuf::from(r"C:\Users\100%test\AppData\Roaming\dsh-tauri");
        let content = build_cmd_shim(&shim_paths_for(&dir), &sample_dsh_home());
        assert!(content.contains("100%%test"));
        assert!(!content.contains(r#"set "APP_DIR=C:\Users\100%test""#));
    }

    #[cfg(windows)]
    #[test]
    fn node_cmd_shim_strips_verbatim_prefix() {
        let mut paths = sample_shim_paths();
        paths.node_bin =
            PathBuf::from(r"\\?\G:\DSH XC\runtime\win32-x64\DSH Tauri.exe");
        let content = build_node_cmd_shim(&paths);
        assert!(content.contains(
            r#"set "NODE_BIN=G:\DSH XC\runtime\win32-x64\DSH Tauri.exe""#
        ));
        assert!(!content.contains(r#"set "NODE_BIN=\\?\"#));
    }

    /// 真实执行生成的 `node.cmd`：解析顺序为 DSH_NODE → PATH 上用户自己的
    /// node（排除自身 shim 目录）→ 烘焙 Electron。
    /// issue #1486：没有 DSH_NODE 的终端/其它应用必须落回系统 node，而不是被
    /// 随包 Electron 接管；转发用户 node 时不得追加 `--expose-internals`，也不得
    /// 让 `ELECTRON_RUN_AS_NODE` 泄漏给它拉起的 Electron 应用。
    #[cfg(windows)]
    #[tokio::test]
    async fn node_cmd_shim_resolves_runtime_in_real_cmd() {
        let dir = tempfile::tempdir().unwrap();
        let root = dunce::canonicalize(dir.path()).unwrap();
        let selected = root.join("selected node.cmd");
        let unicode = root.join("运行时");
        std::fs::create_dir(&unicode).unwrap();
        let unicode_node = unicode.join("node.cmd");
        let baked = root.join("baked node.cmd");
        let path_dir = root.join("path");
        std::fs::create_dir(&path_dir).unwrap();
        let path_node = path_dir.join("node.cmd");
        for (node, marker) in [
            (&selected, "SELECTED"),
            (&unicode_node, "UNICODE"),
            (&baked, "BAKED"),
        ] {
            std::fs::write(
                node,
                format!("@echo off\r\necho {marker} %ELECTRON_RUN_AS_NODE% %*\r\nexit /b 37\r\n"),
            )
            .unwrap();
        }
        std::fs::write(
            &path_node,
            "@echo off\r\necho USER_NODE [%ELECTRON_RUN_AS_NODE%] %*\r\nexit /b 37\r\n",
        )
        .unwrap();
        let missing = root.join("missing.exe");
        let verbatim = std::fs::canonicalize(&unicode_node).unwrap();
        let shim = root.join("node.cmd");
        let system32 = PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("System32");
        // 自身 shim 目录（root）始终排在 PATH 首位：解析必须先跳过它再取用户 node。
        for (override_node, baked_node, with_user_node, expected) in [
            (
                Some(selected.as_path()),
                baked.as_path(),
                true,
                "SELECTED 1 --expose-internals probe-1452 \"two words\"",
            ),
            (
                Some(selected.as_path()),
                missing.as_path(),
                true,
                "SELECTED 1 --expose-internals probe-1452 \"two words\"",
            ),
            (
                Some(verbatim.as_path()),
                missing.as_path(),
                true,
                "UNICODE 1 --expose-internals probe-1452 \"two words\"",
            ),
            (
                None,
                baked.as_path(),
                false,
                "BAKED 1 --expose-internals probe-1452 \"two words\"",
            ),
            (
                Some(missing.as_path()),
                baked.as_path(),
                false,
                "BAKED 1 --expose-internals probe-1452 \"two words\"",
            ),
            (
                None,
                baked.as_path(),
                true,
                "USER_NODE [] probe-1452 \"two words\"",
            ),
            (
                None,
                missing.as_path(),
                true,
                "USER_NODE [] probe-1452 \"two words\"",
            ),
            (None, missing.as_path(), false, ""),
            (Some(missing.as_path()), missing.as_path(), false, ""),
        ] {
            let mut paths = shim_paths_for(&root);
            paths.node_bin = baked_node.to_path_buf();
            std::fs::write(&shim, build_node_cmd_shim(&paths)).unwrap();
            let path = if with_user_node {
                std::env::join_paths([&root, &path_dir, &system32]).unwrap()
            } else {
                std::env::join_paths([&root, &system32]).unwrap()
            };
            let mut command = tokio::process::Command::new(system32.join("cmd.exe"));
            command
                .args(["/d", "/c"])
                .arg(&shim)
                .args(["probe-1452", "two words"])
                .env("PATH", path)
                .env_remove("DSH_NODE")
                .env_remove("ELECTRON_RUN_AS_NODE")
                .kill_on_drop(true);
            if let Some(node) = override_node {
                command.env("DSH_NODE", node);
            }
            let output = tokio::time::timeout(std::time::Duration::from_secs(10), command.output())
                .await
                .expect("node.cmd must terminate")
                .unwrap();
            let stdout = String::from_utf8_lossy(&output.stdout);
            let stderr = String::from_utf8_lossy(&output.stderr);
            if expected.is_empty() {
                assert_eq!(output.status.code(), Some(1), "{stdout} {stderr}");
                assert!(stderr.contains("[node] Runtime not found"), "{stderr}");
            } else {
                assert_eq!(
                    output.status.code(),
                    Some(37),
                    "{expected}: {stdout} {stderr}"
                );
                assert_eq!(stdout.trim(), expected, "{stdout} {stderr}");
            }
        }
    }

    #[test]
    fn cmd_shims_use_crlf_line_endings() {
        for (name, content) in [
            (
                "dsh.cmd",
                build_cmd_shim(&sample_shim_paths(), &sample_dsh_home()),
            ),
            ("node.cmd", build_node_cmd_shim(&sample_shim_paths())),
            ("pnpm.cmd", build_pnpm_cmd_shim(&sample_shim_paths())),
            ("npx.cmd", build_npx_cmd_shim(&sample_shim_paths())),
            ("npm.cmd", build_npm_cmd_shim(&sample_shim_paths())),
        ] {
            assert!(content.contains("@echo off"), "{name}: missing header");
            let bytes = content.as_bytes();
            for (index, byte) in bytes.iter().enumerate() {
                if *byte == b'\n' {
                    assert!(
                        index > 0 && bytes[index - 1] == b'\r',
                        "{name}: unpaired LF at byte {index}"
                    );
                }
                if *byte == b'\r' {
                    assert_eq!(
                        bytes.get(index + 1),
                        Some(&b'\n'),
                        "{name}: unpaired CR at byte {index}"
                    );
                }
            }
        }
    }

    #[test]
    fn normalize_cmd_line_endings_converts_lone_lf_and_is_idempotent() {
        assert_eq!(normalize_cmd_line_endings("a\nb".into()), "a\r\nb");
        assert_eq!(normalize_cmd_line_endings("a\r\nb".into()), "a\r\nb");
        assert_eq!(
            normalize_cmd_line_endings("a\r\nb\nc".into()),
            "a\r\nb\r\nc"
        );
    }

    #[cfg(windows)]
    #[test]
    fn windows_shims_configure_bundled_git_without_shadowing_system_git() {
        let dsh_cmd = build_cmd_shim(&sample_shim_paths(), &sample_dsh_home());
        let dsh_ps1 = build_ps1_shim(&sample_shim_paths(), &sample_dsh_home());
        let pnpm_cmd = build_pnpm_cmd_shim(&sample_shim_paths());
        let pnpm_ps1 = build_pnpm_ps1_shim(&sample_shim_paths());

        let git_dir = sample_shim_paths()
            .bundled_git_dir
            .expect("bundled MinGit dir");
        let git_dir_text = git_dir.to_string_lossy().to_string();
        for content in [&dsh_cmd, &pnpm_cmd] {
            assert!(content.contains("git --exec-path 2^>nul"));
            assert!(content.contains("git-remote-https.exe"));
            // 捆绑 Git 目录直接内联进 PATH 注入行：导出 GIT_DIR 会污染子进程
            // （Git 把该变量当成仓库目录，`git init`/`git status` 直接失败）
            assert!(!content.contains("set \"GIT_DIR="));
            assert!(!content.contains("%GIT_DIR%"));
            assert!(content.contains(&format!("if exist \"{git_dir_text}\\git.exe\"")));
            assert!(content.contains(&format!("set \"PATH={git_dir_text};%PATH%\"")));
            assert!(content.contains(&git_dir_text));
            let system_probe = content.find("git --exec-path").expect("system Git probe");
            // 捆绑 Git 只在系统 Git 缺 HTTPS helper 时才注入 PATH：探测必须在前
            let bundled_git = content
                .find("if not defined SYSTEM_GIT_WORKS")
                .expect("bundled Git activation");
            assert!(system_probe < bundled_git);
        }
        for content in [&dsh_ps1, &pnpm_ps1] {
            assert!(content.contains("& git --exec-path 2> $null"));
            assert!(content.contains("git-remote-https.exe"));
            assert!(content.contains(&git_dir_text));
            assert!(content.contains("$env:PATH = $gitDir + ';' + $env:PATH"));
        }
    }

    /// 生成的 `dsh.cmd` 必须能真正跑起来，且不给子进程留下 `GIT_DIR`。
    ///
    /// 内联捆绑 Git 目录后，批处理里不再有 `set "GIT_DIR=..."`：`setlocal` 对未定义
    /// 变量不做展开，残留的 `%GIT_DIR%` 会让判断行退化成相对当前盘根的空路径。
    /// 这里用真实的 `cmd.exe` 跑一遍生成的 shim，由替身 node 回报它看到的变量值。
    #[cfg(windows)]
    #[test]
    fn generated_dsh_cmd_runs_and_leaves_no_git_dir() {
        let dir = temp_dir("cmd-git-dir");
        let paths = shim_paths_for(&dir);
        let git_dir = paths.bundled_git_dir.clone().expect("bundled MinGit dir");
        std::fs::create_dir_all(&git_dir).unwrap();
        std::fs::write(git_dir.join("git.exe"), b"MZ").unwrap();
        std::fs::create_dir_all(paths.dsh_bin.parent().unwrap()).unwrap();
        std::fs::write(&paths.dsh_bin, "// stub").unwrap();

        let node = dir.join("fake-node.cmd");
        std::fs::write(
            &node,
            "@echo off\r\necho GIT_DIR=[%GIT_DIR%]\r\nexit /b 0\r\n",
        )
        .unwrap();

        let shim = dir.join("dsh.cmd");
        std::fs::write(&shim, build_cmd_shim(&paths, &sample_dsh_home())).unwrap();

        let mut command = std::process::Command::new("cmd");
        command.args(["/C", shim.to_str().unwrap(), "--print-git-dir"]);
        // 父进程带哨兵值：shim 若还导出捆绑目录，子进程看到的就不是它。
        // PATH 只留 System32：本机安装的 dsh shim 会被优先转发（用户优先级），
        // 那样测的就不是本次生成的脚本了。
        command.env("GIT_DIR", "sentinel-from-parent");
        command.env("DSH_NODE", &node);
        let system_root = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".to_string());
        command.env("PATH", Path::new(&system_root).join("System32"));
        let output = command.output().unwrap();
        let stdout = String::from_utf8_lossy(&output.stdout);

        assert!(
            output.status.success(),
            "generated dsh.cmd exited with {:?}: {stdout}",
            output.status
        );
        assert!(
            stdout.contains("GIT_DIR=[sentinel-from-parent]"),
            "the shim rewrote GIT_DIR of its child process: {stdout}"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn pnpm_cmd_shim_contains_user_precedence() {
        let paths = sample_shim_paths();
        let content = build_pnpm_cmd_shim(&paths);
        assert!(content.contains("pnpm command shim"));
        assert!(content.contains(&paths.pnpm_bin.to_string_lossy().to_string()));
        assert!(content.contains("where pnpm"));
        assert!(content.contains("SELF_PREFIX"));
        assert!(content.contains(r#""%USER_PNPM%" %*"#));
        assert!(content.contains(":use_user"));
        assert!(content.contains(&paths.node_bin.to_string_lossy().to_string()));
        // 应用内部安装可经 DSH_PREFER_BUNDLED_PNPM=1 强制捆绑版（须在用户搜索前生效）
        assert!(content.contains("DSH_PREFER_BUNDLED_PNPM"));
        let env_at = content.find("DSH_PREFER_BUNDLED_PNPM").unwrap();
        let exact_at = content.find("if defined DSH_PNPM (").unwrap();
        let user_at = content.find("where pnpm").unwrap();
        assert!(env_at < exact_at && exact_at < user_at);
        assert_eq!(content.matches("if defined DSH_PNPM (").count(), 1);
    }

    /// 生成的 `npx.cmd` 必须能真正跑起来：所选 node 目录没有 npm 时回落到
    /// 捆绑运行时的 cli，由替身 node 回报它拿到的 cli 入口与参数。
    #[cfg(windows)]
    const NPM_SHIM_HANG_GUARD: std::time::Duration = std::time::Duration::from_secs(120);

    #[cfg(windows)]
    async fn run_npm_shim_fixture(
        shim: &Path,
        node: &Path,
        path: &std::ffi::OsStr,
    ) -> std::process::Output {
        std::fs::write(
            shim.parent().unwrap().join("git.cmd"),
            "@echo off\r\nexit /b 1\r\n",
        )
        .unwrap();
        let system_root = std::env::var_os("SystemRoot").unwrap();
        let system32 = PathBuf::from(system_root).join("System32");
        let mut command = if shim.extension().unwrap() == "ps1" {
            let mut command = tokio::process::Command::new(
                system32.join("WindowsPowerShell/v1.0/powershell.exe"),
            );
            command.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"]);
            command
        } else {
            let mut command = tokio::process::Command::new(system32.join("cmd.exe"));
            command.args(["/d", "/c"]);
            command
        };
        use std::os::windows::process::CommandExt;
        command.as_std_mut().creation_flags(0x08000000);
        tokio::time::timeout(
            NPM_SHIM_HANG_GUARD,
            command
                .arg(shim)
                .arg("--version")
                .current_dir(shim.parent().unwrap())
                .env("DSH_NODE", node)
                .env("PATH", path)
                .env_remove("DSH_NPM_SHIM_CHAIN")
                .kill_on_drop(true)
                .output(),
        )
        .await
        .unwrap_or_else(|_| {
            panic!(
                "{} shim must terminate within {NPM_SHIM_HANG_GUARD:?}",
                shim.display()
            )
        })
        .unwrap()
    }

    #[cfg(windows)]
    #[tokio::test]
    async fn npm_shims_stop_forwarding_when_the_same_candidate_reenters() {
        let dir = tempfile::tempdir().unwrap();
        let root = dunce::canonicalize(dir.path()).unwrap();
        let shim_dir = root.join("desktop bin");
        let user_dir = root.join("user bin");
        std::fs::create_dir_all(&shim_dir).unwrap();
        std::fs::create_dir_all(&user_dir).unwrap();
        let node = root.join("node.cmd");
        std::fs::write(&node, "@echo off\r\nexit /b 1\r\n").unwrap();
        let system32 = PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("System32");
        let path = std::env::join_paths([&shim_dir, &user_dir, &system32]).unwrap();
        let paths = shim_paths_for(&root.join("missing app"));
        for (name, cmd, ps1) in [
            (
                "npx",
                build_npx_cmd_shim(&paths),
                build_npx_ps1_shim(&paths),
            ),
            (
                "npm",
                build_npm_cmd_shim(&paths),
                build_npm_ps1_shim(&paths),
            ),
        ] {
            std::fs::write(
                user_dir.join(format!("{name}.cmd")),
                format!("@echo off\r\necho FORWARDER\r\n{name} %*\r\n"),
            )
            .unwrap();
            for (extension, content) in [("cmd", cmd), ("ps1", ps1)] {
                let shim = shim_dir.join(format!("{name}.{extension}"));
                std::fs::write(&shim, content).unwrap();
                let output = run_npm_shim_fixture(&shim, &node, &path).await;
                assert_eq!(
                    output.status.code(),
                    Some(1),
                    "{shim:?}: {}",
                    String::from_utf8_lossy(&output.stderr)
                );
                assert_eq!(
                    String::from_utf8_lossy(&output.stdout)
                        .matches("FORWARDER")
                        .count(),
                    1,
                    "{shim:?}"
                );
                assert!(
                    String::from_utf8_lossy(&output.stderr).contains("NPM_REENTRY_LIMIT"),
                    "{shim:?}: {}",
                    String::from_utf8_lossy(&output.stderr)
                );
            }
        }
    }

    #[cfg(windows)]
    #[tokio::test]
    async fn npm_shims_allow_forwarding_to_a_different_candidate() {
        let dir = tempfile::tempdir().unwrap();
        let root = dunce::canonicalize(dir.path()).unwrap();
        let shim_dir = root.join("desktop bin");
        let first_dir = root.join("first user bin");
        let second_dir = root.join("second user bin");
        for path in [&shim_dir, &first_dir, &second_dir] {
            std::fs::create_dir_all(path).unwrap();
        }
        let node = root.join("node.cmd");
        std::fs::write(&node, "@echo off\r\nexit /b 1\r\n").unwrap();
        let system32 = PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("System32");
        let path = std::env::join_paths([&shim_dir, &first_dir, &second_dir, &system32]).unwrap();
        let next_path = std::env::join_paths([&shim_dir, &second_dir, &system32]).unwrap();
        let paths = shim_paths_for(&root.join("missing app"));
        for (name, cmd, ps1) in [
            (
                "npx",
                build_npx_cmd_shim(&paths),
                build_npx_ps1_shim(&paths),
            ),
            (
                "npm",
                build_npm_cmd_shim(&paths),
                build_npm_ps1_shim(&paths),
            ),
        ] {
            std::fs::write(
                first_dir.join(format!("{name}.cmd")),
                format!(
                    "@echo off\r\nset \"PATH={}\"\r\n{name} %*\r\n",
                    next_path.to_string_lossy()
                ),
            )
            .unwrap();
            std::fs::write(
                second_dir.join(format!("{name}.cmd")),
                "@echo off\r\necho TARGET=[%~1]\r\nexit /b 37\r\n",
            )
            .unwrap();
            for (extension, content) in [("cmd", cmd), ("ps1", ps1)] {
                let shim = shim_dir.join(format!("{name}.{extension}"));
                std::fs::write(&shim, content).unwrap();
                let output = run_npm_shim_fixture(&shim, &node, &path).await;
                assert_eq!(
                    output.status.code(),
                    Some(37),
                    "{shim:?}: {}",
                    String::from_utf8_lossy(&output.stderr)
                );
                assert_eq!(
                    String::from_utf8_lossy(&output.stdout).trim(),
                    "TARGET=[--version]",
                    "{shim:?}"
                );
            }
        }
    }

    /// 真实执行生成的 `npx.ps1`：DSH_NODE 指向的目录没有 npm 时回落到捆绑 cli。
    /// issue #130：真实执行生成的 cmd shim，确保用户 pnpm 的失败码不会因 cmd
    /// 括号块预展开 `%ERRORLEVEL%` 而被吞成 0。
    ///
    /// 临时目录必须取规范长路径：CI（windows-latest）的 TEMP 是 8.3 短路径
    /// （`C:\Users\RUNNER~1\...`），而 `where pnpm` 一律回长路径，shim 的自身
    /// 排除比对（`%~dp0` 对 `where` 输出）随即失效、把自身当用户 pnpm 转发一次，
    /// 本用例断言的「直达用户 pnpm」路径就不会被走到。
    #[cfg(windows)]
    #[test]
    fn pnpm_cmd_shim_propagates_user_exit_code_in_real_cmd() {
        let dir = dunce::canonicalize(temp_dir("pnpm-exit-code")).unwrap();
        let shim_dir = dir.join("desktop-bin");
        let user_dir = dir.join("user-bin");
        std::fs::create_dir_all(&shim_dir).unwrap();
        std::fs::create_dir_all(&user_dir).unwrap();
        let shim = shim_dir.join("pnpm.cmd");
        std::fs::write(
            &shim,
            build_pnpm_cmd_shim(&shim_paths_for(&dir.join("app"))),
        )
        .unwrap();
        std::fs::write(
            user_dir.join("pnpm.cmd"),
            "@echo off\r\necho REAL_USER_PNPM\r\nexit /b 37\r\n",
        )
        .unwrap();
        let system_root = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
        let system32 = PathBuf::from(&system_root).join("System32");
        let path = std::env::join_paths([&shim_dir, &user_dir, &system32]).unwrap();
        let output = std::process::Command::new(system32.join("cmd.exe"))
            .args(["/d", "/c"])
            .arg(&shim)
            .arg("--version")
            .env("PATH", path)
            .env("SystemRoot", system_root)
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(37));
        assert!(String::from_utf8_lossy(&output.stdout).contains("REAL_USER_PNPM"));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// issue #121：选定 pnpm 即使不在子进程 PATH 中，也必须由 shim 执行。
    #[cfg(windows)]
    #[test]
    fn pnpm_cmd_shim_uses_selected_pnpm_with_restricted_path() {
        let dir = temp_dir("pnpm-selected");
        let selected = dir.join("selected pnpm.cmd");
        std::fs::write(
            &selected,
            "@echo off\r\necho SELECTED_PNPM %*\r\nexit /b 37\r\n",
        )
        .unwrap();
        let selected = dunce::canonicalize(&selected).unwrap();
        assert!(!selected.to_string_lossy().starts_with(r"\\?\"));
        let shim = dir.join("pnpm.cmd");
        std::fs::write(
            &shim,
            build_pnpm_cmd_shim(&shim_paths_for(&dir.join("app"))),
        )
        .unwrap();
        let system_root = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
        let system32 = PathBuf::from(&system_root).join("System32");
        let output = std::process::Command::new(system32.join("cmd.exe"))
            .args(["/d", "/c"])
            .arg(&shim)
            .arg("probe-121")
            .env("PATH", &system32)
            .env("SystemRoot", system_root)
            .env("DSH_PNPM", &selected)
            .env("DSH_PREFER_BUNDLED_PNPM", "1")
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(37));
        assert!(String::from_utf8_lossy(&output.stdout).contains("SELECTED_PNPM probe-121"));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// 回归：脚本内嵌套的 pnpm（`pnpm run` 再调 pnpm）会继承上一跳置位的重入
    /// 保护变量。捆绑版缺失时保护无法终止转发链，只有回退用户 pnpm 才对——
    /// 否则 `pnpm dev:desktop` 里的 `pnpm dev:plugins` 直接报 pnpm not found。
    #[cfg(windows)]
    #[test]
    fn pnpm_cmd_shim_keeps_user_fallback_when_guard_set_without_bundle() {
        let dir = temp_dir("pnpm-guard-no-bundle");
        let selected = dir.join("selected pnpm.cmd");
        std::fs::write(
            &selected,
            "@echo off\r\necho SELECTED_PNPM %*\r\nexit /b 37\r\n",
        )
        .unwrap();
        let selected = dunce::canonicalize(&selected).unwrap();
        let shim = dir.join("pnpm.cmd");
        std::fs::write(
            &shim,
            build_pnpm_cmd_shim(&shim_paths_for(&dir.join("app"))),
        )
        .unwrap();
        let system_root = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
        let system32 = PathBuf::from(&system_root).join("System32");
        let output = std::process::Command::new(system32.join("cmd.exe"))
            .args(["/d", "/c"])
            .arg(&shim)
            .arg("probe-guard")
            .env("PATH", &system32)
            .env("SystemRoot", system_root)
            .env("DSH_PNPM", &selected)
            .env("DSH_PNPM_SHIM_GUARD", "1")
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(37));
        assert!(
            String::from_utf8_lossy(&output.stdout).contains("SELECTED_PNPM probe-guard"),
            "unexpected stdout: {}",
            String::from_utf8_lossy(&output.stdout)
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    /// 两个变量同时存在且捆绑文件可用时，显式的捆绑策略必须优先。
    #[cfg(windows)]
    #[test]
    fn pnpm_cmd_shim_prefers_existing_bundle_over_selected_path() {
        let dir = temp_dir("pnpm-both-vars");
        let app_dir = dir.join("app");
        let pnpm_bin = app_dir.join("dependencies/pnpm/bin/pnpm.cjs");
        std::fs::create_dir_all(pnpm_bin.parent().unwrap()).unwrap();
        std::fs::write(&pnpm_bin, "fixture").unwrap();
        let selected = dir.join("selected.cmd");
        let node = dir.join("node.cmd");
        std::fs::write(&selected, "@echo off\r\necho SELECTED\r\n").unwrap();
        std::fs::write(&node, "@echo off\r\necho BUNDLED %*\r\nexit /b 0\r\n").unwrap();
        let shim = dir.join("pnpm.cmd");
        std::fs::write(&shim, build_pnpm_cmd_shim(&shim_paths_for(&app_dir))).unwrap();
        let system_root = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
        let system32 = PathBuf::from(&system_root).join("System32");
        let output = std::process::Command::new(system32.join("cmd.exe"))
            .args(["/d", "/c"])
            .arg(&shim)
            .arg("both-vars")
            .env("PATH", &system32)
            .env("SystemRoot", system_root)
            .env("DSH_NODE", &node)
            .env("DSH_PNPM", &selected)
            .env("DSH_PREFER_BUNDLED_PNPM", "1")
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(output.status.success());
        assert!(stdout.contains("BUNDLED"));
        assert!(!stdout.contains("SELECTED"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn pnpm_ps1_shim_contains_user_precedence() {
        let paths = sample_shim_paths();
        let content = build_pnpm_ps1_shim(&paths);
        assert!(content.contains("Get-Command pnpm -All"));
        assert!(content.contains("$PSScriptRoot"));
        assert!(content.contains("$userPnpm.Source"));
        assert!(content.contains("@args"));
        assert!(content.contains(&format!(
            "$nodeBin = '{}'",
            paths.node_bin.to_string_lossy()
        )));
        assert!(content.contains("$env:DSH_PREFER_BUNDLED_PNPM"));
        assert!(content.contains("$env:DSH_PNPM"));
        let bundled_at = content.find("$useBundled =").unwrap();
        let exact_at = content.find("& $env:DSH_PNPM @args").unwrap();
        let path_at = content.find("Get-Command pnpm -All").unwrap();
        assert!(bundled_at < exact_at && exact_at < path_at);
    }

    #[cfg(windows)]
    #[test]
    fn pnpm_ps1_shim_dispatches_exact_path_with_spaces_args_and_exit_code() {
        let dir = temp_dir("pnpm-ps1-selected");
        let selected = dir.join("selected pnpm.cmd");
        std::fs::write(&selected, "@echo off\r\necho SELECTED:%*\r\nexit /b 37\r\n").unwrap();
        let shim = dir.join("pnpm.ps1");
        std::fs::write(
            &shim,
            build_pnpm_ps1_shim(&shim_paths_for(&dir.join("app"))),
        )
        .unwrap();
        let system_root = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
        let powershell =
            PathBuf::from(&system_root).join("System32/WindowsPowerShell/v1.0/powershell.exe");
        let output = std::process::Command::new(powershell)
            .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"])
            .arg(&shim)
            .args(["alpha beta", "gamma"])
            .env("DSH_PNPM", &selected)
            .env("DSH_PREFER_BUNDLED_PNPM", "1")
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(37));
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(
            stdout.contains("SELECTED:\"alpha beta\" gamma"),
            "unexpected stdout: {stdout:?}"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[cfg(windows)]
    #[test]
    fn pnpm_ps1_shim_prefers_existing_bundle_over_selected_path() {
        let dir = temp_dir("pnpm-ps1-both-vars");
        let app_dir = dir.join("app");
        let pnpm_bin = app_dir.join("dependencies/pnpm/bin/pnpm.cjs");
        std::fs::create_dir_all(pnpm_bin.parent().unwrap()).unwrap();
        std::fs::write(&pnpm_bin, "fixture").unwrap();
        let selected = dir.join("selected.cmd");
        let node = dir.join("node.cmd");
        std::fs::write(&selected, "@echo off\r\necho SELECTED\r\n").unwrap();
        std::fs::write(&node, "@echo off\r\necho BUNDLED %*\r\nexit /b 0\r\n").unwrap();
        let shim = dir.join("pnpm.ps1");
        std::fs::write(&shim, build_pnpm_ps1_shim(&shim_paths_for(&app_dir))).unwrap();
        let system_root = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
        let powershell =
            PathBuf::from(&system_root).join("System32/WindowsPowerShell/v1.0/powershell.exe");
        let output = std::process::Command::new(powershell)
            .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"])
            .arg(&shim)
            .arg("both-vars")
            .env("DSH_NODE", &node)
            .env("DSH_PNPM", &selected)
            .env("DSH_PREFER_BUNDLED_PNPM", "1")
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(
            output.status.success(),
            "stderr: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(stdout.contains("BUNDLED"), "unexpected stdout: {stdout:?}");
        assert!(!stdout.contains("SELECTED"));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// 回归：ps1 侧同样禁止在捆绑版缺失时按重入保护直落捆绑版。
    #[cfg(windows)]
    #[test]
    fn pnpm_ps1_shim_keeps_user_fallback_when_guard_set_without_bundle() {
        let dir = temp_dir("pnpm-ps1-guard-no-bundle");
        let selected = dir.join("selected pnpm.cmd");
        std::fs::write(&selected, "@echo off\r\necho SELECTED:%*\r\nexit /b 37\r\n").unwrap();
        let shim = dir.join("pnpm.ps1");
        std::fs::write(
            &shim,
            build_pnpm_ps1_shim(&shim_paths_for(&dir.join("app"))),
        )
        .unwrap();
        let system_root = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
        let powershell =
            PathBuf::from(&system_root).join("System32/WindowsPowerShell/v1.0/powershell.exe");
        let output = std::process::Command::new(powershell)
            .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"])
            .arg(&shim)
            .arg("probe-guard")
            .env("DSH_PNPM", &selected)
            .env("DSH_PNPM_SHIM_GUARD", "1")
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(37));
        assert!(
            String::from_utf8_lossy(&output.stdout).contains("SELECTED:probe-guard"),
            "unexpected stdout: {}",
            String::from_utf8_lossy(&output.stdout)
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    /// 回归：`$env:` 写入是进程级的，转发后必须还原重入保护——否则同一次
    /// PowerShell 会话里后续每个 pnpm 都直落捆绑版，捆绑缺失时误报未安装。
    #[cfg(windows)]
    #[test]
    fn pnpm_ps1_shim_restores_reentry_guard_after_forwarding() {
        let dir = temp_dir("pnpm-ps1-guard-restore");
        let target = dir.join("target.cmd");
        std::fs::write(&target, "@echo off\r\nexit /b 0\r\n").unwrap();
        let shim = dir.join("pnpm.ps1");
        std::fs::write(
            &shim,
            build_pnpm_ps1_shim(&shim_paths_for(&dir.join("app"))),
        )
        .unwrap();
        let driver = dir.join("driver.ps1");
        std::fs::write(
            &driver,
            format!(
                "& '{}' probe\n'GUARD=[' + $env:DSH_PNPM_SHIM_GUARD + ']'\nexit 0\n",
                shim.display()
            ),
        )
        .unwrap();
        let system_root = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
        let powershell =
            PathBuf::from(&system_root).join("System32/WindowsPowerShell/v1.0/powershell.exe");
        let run = |guard: Option<&str>| {
            let mut command = std::process::Command::new(&powershell);
            command
                .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"])
                .arg(&driver)
                .env("DSH_PNPM", &target)
                .env_remove("DSH_PNPM_SHIM_GUARD");
            if let Some(guard) = guard {
                command.env("DSH_PNPM_SHIM_GUARD", guard);
            }
            String::from_utf8_lossy(&command.output().unwrap().stdout).into_owned()
        };
        assert!(run(None).contains("GUARD=[]"), "guard not dropped");
        assert!(run(Some("0")).contains("GUARD=[0]"), "guard not restored");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn pnpm_sh_shim_contains_user_precedence() {
        let paths = sample_shim_paths();
        let content = build_pnpm_sh_shim(&paths);
        assert!(content.starts_with("#!/bin/sh"));
        assert!(content.contains(r#"exec "$dir/pnpm" "$@""#));
        assert!(content.contains("SELF_DIR"));
        assert!(content.contains(r#"exec "$NODE" "$PNPM_BIN" "$@""#));
        assert!(content.contains(&format!("NODE_BIN='{}'", paths.node_bin.to_string_lossy())));
        assert!(content.contains("DSH_PREFER_BUNDLED_PNPM"));
        assert!(content.contains(r#"exec "$DSH_PNPM" "$@""#));
        let bundled_at = content.find("USE_BUNDLED=").unwrap();
        let exact_at = content.find(r#"exec "$DSH_PNPM" "$@""#).unwrap();
        let path_at = content.find("for dir in $PATH").unwrap();
        assert!(bundled_at < exact_at && exact_at < path_at);
    }

    #[cfg(unix)]
    #[test]
    fn pnpm_sh_shim_dispatches_exact_path_with_spaces_args_and_exit_code() {
        use std::os::unix::fs::PermissionsExt;

        let dir = temp_dir("pnpm-sh-selected");
        let selected = dir.join("selected pnpm");
        std::fs::write(
            &selected,
            "#!/bin/sh\nprintf 'SELECTED:%s\\n' \"$*\"\nexit 37\n",
        )
        .unwrap();
        let mut permissions = std::fs::metadata(&selected).unwrap().permissions();
        permissions.set_mode(0o700);
        std::fs::set_permissions(&selected, permissions).unwrap();
        let shim = dir.join("pnpm");
        std::fs::write(&shim, build_pnpm_sh_shim(&shim_paths_for(&dir.join("app")))).unwrap();
        let mut permissions = std::fs::metadata(&shim).unwrap().permissions();
        permissions.set_mode(0o700);
        std::fs::set_permissions(&shim, permissions).unwrap();

        let output = std::process::Command::new(&shim)
            .args(["alpha beta", "gamma"])
            .env("PATH", "/usr/bin:/bin")
            .env("DSH_PNPM", &selected)
            .env("DSH_PREFER_BUNDLED_PNPM", "1")
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(37));
        assert_eq!(
            String::from_utf8_lossy(&output.stdout),
            "SELECTED:alpha beta gamma\n"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[cfg(unix)]
    #[test]
    fn pnpm_sh_shim_prefers_existing_bundle_over_selected_path() {
        use std::os::unix::fs::PermissionsExt;

        let dir = temp_dir("pnpm-sh-both-vars");
        let app_dir = dir.join("app");
        let pnpm_bin = app_dir.join("dependencies/pnpm/bin/pnpm.cjs");
        std::fs::create_dir_all(pnpm_bin.parent().unwrap()).unwrap();
        std::fs::write(&pnpm_bin, "fixture").unwrap();
        let selected = dir.join("selected");
        let node = dir.join("node");
        std::fs::write(&selected, "#!/bin/sh\necho SELECTED\n").unwrap();
        std::fs::write(&node, "#!/bin/sh\necho BUNDLED \"$@\"\n").unwrap();
        for path in [&selected, &node] {
            let mut permissions = std::fs::metadata(path).unwrap().permissions();
            permissions.set_mode(0o700);
            std::fs::set_permissions(path, permissions).unwrap();
        }
        let shim = dir.join("pnpm");
        std::fs::write(&shim, build_pnpm_sh_shim(&shim_paths_for(&app_dir))).unwrap();
        let mut permissions = std::fs::metadata(&shim).unwrap().permissions();
        permissions.set_mode(0o700);
        std::fs::set_permissions(&shim, permissions).unwrap();

        let output = std::process::Command::new(&shim)
            .arg("both-vars")
            .env("PATH", "/usr/bin:/bin")
            .env("DSH_NODE", &node)
            .env("DSH_PNPM", &selected)
            .env("DSH_PREFER_BUNDLED_PNPM", "1")
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(output.status.success());
        assert!(stdout.contains("BUNDLED"));
        assert!(!stdout.contains("SELECTED"));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// 三个平台的 pnpm shim 都必须带重入保护（见各模板注释）。
    #[test]
    fn pnpm_shims_guard_against_reentrant_forwarding() {
        let app_dir = sample_app_dir();
        for (name, content) in [
            ("pnpm.sh", build_pnpm_sh_shim(&shim_paths_for(&app_dir))),
            ("pnpm.cmd", build_pnpm_cmd_shim(&shim_paths_for(&app_dir))),
            ("pnpm.ps1", build_pnpm_ps1_shim(&shim_paths_for(&app_dir))),
        ] {
            assert!(
                content.contains("DSH_PNPM_SHIM_GUARD"),
                "{name}: missing re-entry guard"
            );
        }
        // cmd 在入口一次判断 + 一次置位。
        let cmd = build_pnpm_cmd_shim(&shim_paths_for(&app_dir));
        assert_eq!(cmd.matches("DSH_PNPM_SHIM_GUARD").count(), 2);
        assert_eq!(cmd.matches("set \"DSH_PNPM_SHIM_GUARD=1\"").count(), 1);
    }

    /// 回归 issue #130：用户 pnpm 的退出码必须原样透出，因此 `exit /b %ERRORLEVEL%`
    /// 必须紧跟转发语句、且不得落进括号块（块解析会提前展开 `%ERRORLEVEL%`，把失败码
    /// 吞成 0/1）。
    ///
    /// 同时锁死 issue #715 的修复：转发**不得用 `call`**——批处理会把原始 `%*` 再展开
    /// 一次，`call` 即多出一层解释，使 execa 已按单层转义好的 `^` 翻倍成 `^^`。
    #[test]
    fn cmd_shim_forwarding_keeps_exit_code_and_never_uses_call() {
        let content = build_pnpm_cmd_shim(&sample_shim_paths());
        for target in [r#""%DSH_PNPM%""#, r#""%USER_PNPM%""#] {
            let expected = format!("{target} %*\r\nexit /b %ERRORLEVEL%\r\n");
            assert!(
                content.contains(&expected),
                "`{target} %*` must be followed directly by `exit /b %ERRORLEVEL%`"
            );
            assert!(
                !content.contains(&format!("call {target}")),
                "`call {target}` re-expands %* and doubles carets (issue #715)"
            );
        }
    }

    /// execa 的 `cmd.exe` 元字符转义：每个元字符前缀一个 `^`。
    /// 见 execa `lib/arguments/command-file.js` 的 `escapeMetaChars`。
    #[cfg(windows)]
    fn execa_escape_meta_chars(value: &str) -> String {
        const META_CHARS: &str = "()][%!^\"`<>&|;, *?";
        let mut escaped = String::with_capacity(value.len());
        for character in value.chars() {
            if META_CHARS.contains(character) {
                escaped.push('^');
            }
            escaped.push(character);
        }
        escaped
    }

    /// execa 对单个参数的转义。目标是 `.cmd`/`.bat` 时它会**双重**转义——只为
    /// 「批处理会用 `%*` 再展开一次参数」这一层做补偿。测试参数不含反斜杠，
    /// 故略去 execa 的反斜杠加倍步骤。
    #[cfg(windows)]
    fn execa_escape_argument(raw: &str) -> String {
        execa_escape_meta_chars(&execa_escape_meta_chars(&format!("\"{raw}\"")))
    }

    /// 回归 issue #715 / #716：`dsh plugin add` 由 `@deepseek-ai/dsh-plugin-manager`
    /// 经 execa 启动 pnpm，execa 解析到的是本 shim（`.cmd`），因此只按**单层**批处理
    /// 转义参数。shim 若用 `call` 转发就多出一层 `%*` 再展开，`^` 被翻倍成 `^^`，pnpm
    /// 报 `ERR_PNPM_SPEC_NOT_SUPPORTED_BY_ANY_RESOLVER`，预设插件整批装不上。
    /// 这里按 execa 的转义规则构造命令行并真实执行 shim，断言目标收到的参数逐字节不变。
    #[cfg(windows)]
    #[test]
    fn pnpm_cmd_shim_forwards_execa_escaped_caret_spec_unchanged() {
        use std::os::windows::process::CommandExt;

        let dir = temp_dir("pnpm-caret-forward");
        let target = dir.join("user pnpm.cmd");
        std::fs::write(
            &target,
            "@echo off\r\necho TARGET_ARGS=[%*]\r\nexit /b 0\r\n",
        )
        .unwrap();
        let shim = dir.join("pnpm.cmd");
        std::fs::write(
            &shim,
            build_pnpm_cmd_shim(&shim_paths_for(&dir.join("app"))),
        )
        .unwrap();

        let spec = "dsh-better-sidebar@^0.21.1";
        // execa 的命令行形如 `"<转义后的文件> <转义后的参数...>"`（整体再包一层引号）
        let command_line = format!(
            "\"{}\"",
            [
                execa_escape_meta_chars(&shim.to_string_lossy()),
                execa_escape_argument("add"),
                execa_escape_argument(spec),
            ]
            .join(" ")
        );

        let system_root = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
        let system32 = PathBuf::from(&system_root).join("System32");
        let output = std::process::Command::new(system32.join("cmd.exe"))
            .args(["/d", "/s", "/c"])
            .raw_arg(&command_line)
            .env("DSH_PNPM", &target)
            .env("SystemRoot", &system_root)
            .output()
            .unwrap();

        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(
            stdout.contains(spec),
            "forwarded arguments must keep the single caret, got: {stdout:?}"
        );
        assert!(
            !stdout.contains("^^"),
            "the shim must not re-expand %* into a doubled caret, got: {stdout:?}"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    /// 回归：`DSH_PNPM` 指向的 shim 若按 PATH 解析回本 shim（mise shims 的真实
    /// 行为，见 `cli::path::pnpm` 的 mise 目录回退），没有重入保护时两者会互相
    /// `exec` 形成死循环——安装子进程永不退出，应用表现为永久卡在
    /// 「Loading internal plugins…」且后端日志一行输出都没有。有保护时必须有界
    /// 结束并回退捆绑 pnpm。
    #[cfg(unix)]
    #[test]
    fn pnpm_sh_shim_breaks_self_referential_forward_loop() {
        use std::os::unix::fs::PermissionsExt;

        let dir = temp_dir("pnpm-sh-reentry");
        let app_dir = dir.join("app");
        let pnpm_bin = app_dir.join("dependencies/pnpm/bin/pnpm.cjs");
        std::fs::create_dir_all(pnpm_bin.parent().unwrap()).unwrap();
        std::fs::write(&pnpm_bin, "fixture").unwrap();

        let bin_dir = dir.join("bin");
        let loop_dir = dir.join("loop-bin");
        std::fs::create_dir_all(&bin_dir).unwrap();
        std::fs::create_dir_all(&loop_dir).unwrap();

        let node = dir.join("node");
        std::fs::write(&node, "#!/bin/sh\necho BUNDLED \"$@\"\n").unwrap();
        // 本 shim 落在 PATH 中，等价于桌面端把自身 shim 目录前置到子进程 PATH。
        let shim = bin_dir.join("pnpm");
        std::fs::write(&shim, build_pnpm_sh_shim(&shim_paths_for(&app_dir))).unwrap();
        // 模拟 mise shim：自身没有实现，只把调用交回 PATH 上的 pnpm。
        let forwarder = loop_dir.join("pnpm");
        std::fs::write(&forwarder, "#!/bin/sh\nexec pnpm \"$@\"\n").unwrap();

        for path in [&node, &shim, &forwarder] {
            let mut permissions = std::fs::metadata(path).unwrap().permissions();
            permissions.set_mode(0o700);
            std::fs::set_permissions(path, permissions).unwrap();
        }

        let path_env = std::env::join_paths([
            bin_dir.clone(),
            loop_dir.clone(),
            PathBuf::from("/usr/bin"),
            PathBuf::from("/bin"),
        ])
        .unwrap();
        let child = std::process::Command::new(&shim)
            .arg("reentry")
            .env("PATH", &path_env)
            .env("DSH_NODE", &node)
            .env("DSH_PNPM", &forwarder)
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null())
            .spawn()
            .unwrap();
        // exec 保留 pid，因此超时后按 pid 一定杀得中循环中的那个进程。
        let pid = child.id();

        let (sender, receiver) = std::sync::mpsc::channel();
        let waiter = std::thread::spawn(move || {
            let output = child.wait_with_output();
            let _ = sender.send(output);
        });
        let output = match receiver.recv_timeout(std::time::Duration::from_secs(20)) {
            Ok(output) => output.unwrap(),
            Err(_) => {
                let _ = std::process::Command::new("kill")
                    .args(["-9", &pid.to_string()])
                    .status();
                let _ = waiter.join();
                let _ = std::fs::remove_dir_all(&dir);
                panic!(
                    "self-referential pnpm shim chain must terminate instead of looping forever"
                );
            }
        };
        let _ = waiter.join();

        assert!(output.status.success());
        assert!(
            String::from_utf8_lossy(&output.stdout).contains("BUNDLED"),
            "re-entered shim must fall back to the bundled pnpm"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    /// issue #1486：没有 DSH_NODE 时 Unix 启动器转发 PATH 上用户自己的 node
    /// （跳过自身 shim 目录），转发时不带 `--expose-internals`、不置
    /// `ELECTRON_RUN_AS_NODE`——那两个开关属于随包 Electron。
    #[cfg(unix)]
    #[test]
    fn node_sh_shim_forwards_to_the_user_node_on_path_without_dsh_node() {
        use std::os::unix::fs::PermissionsExt;

        let dir = temp_dir("node-sh-user-node");
        let bin_dir = dir.join("bin");
        let user_dir = dir.join("user");
        std::fs::create_dir_all(&bin_dir).unwrap();
        std::fs::create_dir_all(&user_dir).unwrap();
        let baked = dir.join("baked-node");
        std::fs::write(&baked, "#!/bin/sh\necho BAKED \"$@\"\n").unwrap();
        let user_node = user_dir.join("node");
        std::fs::write(
            &user_node,
            "#!/bin/sh\necho USER_NODE \"[${ELECTRON_RUN_AS_NODE-}]\" \"$@\"\nexit 37\n",
        )
        .unwrap();
        let shim = bin_dir.join("node");
        let mut paths = shim_paths_for(&dir.join("app"));
        paths.node_bin = baked.clone();
        std::fs::write(&shim, build_node_sh_shim(&paths)).unwrap();
        for path in [&baked, &user_node, &shim] {
            let mut permissions = std::fs::metadata(path).unwrap().permissions();
            permissions.set_mode(0o700);
            std::fs::set_permissions(path, permissions).unwrap();
        }

        let output = std::process::Command::new(&shim)
            .args(["probe", "two words"])
            .env(
                "PATH",
                std::env::join_paths([
                    bin_dir.clone(),
                    user_dir.clone(),
                    PathBuf::from("/usr/bin"),
                    PathBuf::from("/bin"),
                ])
                .unwrap(),
            )
            .env_remove("DSH_NODE")
            .env_remove("ELECTRON_RUN_AS_NODE")
            .output()
            .unwrap();

        assert_eq!(output.status.code(), Some(37));
        assert_eq!(
            String::from_utf8_lossy(&output.stdout),
            "USER_NODE [] probe two words\n"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    /// issue #121：桌面端注入的 DSH_NODE（预检解析出的 node 路径）必须在
    /// 本地 node / 捆绑运行时解析之前被采用——shim 与应用预检保持一致。
    #[test]
    fn ps1_shim_prefers_dsh_node_before_local_node() {
        let content = build_ps1_shim(&sample_shim_paths(), &sample_dsh_home());
        let dsh_node_at = content.find("$env:DSH_NODE").unwrap();
        let baked_at = content.find("$node = $nodeBin").unwrap();
        assert!(
            dsh_node_at < baked_at,
            "DSH_NODE must be checked before the baked runtime"
        );
        // Same verbatim-prefix stripping as the CMD shim.
        assert!(content.contains("StartsWith"));
        assert!(content.contains("Substring(4)"));
    }

    #[test]
    fn sh_shim_prefers_dsh_node_before_local_node() {
        #[cfg(not(windows))]
        {
            let content = build_sh_shim(&sample_shim_paths(), &sample_dsh_home());
            let dsh_node_at = content.find("$DSH_NODE").unwrap();
            let baked_at = content.find(r#"$NODE_BIN"#).unwrap();
            assert!(
                dsh_node_at < baked_at,
                "DSH_NODE must be checked before the baked runtime"
            );
            assert!(content.contains("export ELECTRON_RUN_AS_NODE=1"));
        }
    }

    /// 三种 shim 的版本门槛必须与应用预检及当前 DSH engines 保持一致。
    /// cmd shim 不得把 Node 预发布版本误判为满足稳定版 engines 范围。
    #[cfg(windows)]
    #[test]
    fn ps1_shim_escapes_quotes() {
        let dir = PathBuf::from(r"C:\Users\o'brien\AppData\Roaming\dsh-tauri");
        let content = build_ps1_shim(&shim_paths_for(&dir), &sample_dsh_home());
        assert!(content.contains(r"o''brien"));
        // dsh_home 同样走 ps1 转义
        assert!(content.contains(r"C:\Users\test\.dsh"));
    }

    #[test]
    fn cmd_shim_prefers_user_dsh() {
        let content = build_cmd_shim(&sample_shim_paths(), &sample_dsh_home());
        assert!(content.contains("USER_DSH"));
        assert!(content.contains(r#"call "%USER_DSH%" %*"#));
        assert!(content.contains("SELF_PREFIX"));
        // 用户 dsh 优先转发应出现在烘焙运行时启动之前
        let user_at = content.find("USER_DSH").unwrap();
        let launch_at = content.find("\n:launch").unwrap();
        assert!(user_at < launch_at);
        // 运行时是 Electron：必须显式进入 Node 模式，否则会拉起 GUI。
        assert!(content.contains(r#"set "ELECTRON_RUN_AS_NODE=1""#));
    }

    #[test]
    fn ps1_shim_prefers_user_dsh() {
        let content = build_ps1_shim(&sample_shim_paths(), &sample_dsh_home());
        assert!(content.contains("Get-Command dsh -All"));
        assert!(content.contains("$userDsh.Source"));
        assert!(content.contains("$PSScriptRoot"));
        // DSH_HOME 绑定只在捆绑启动分支注入（转发用户 dsh 时保留用户环境）
        let user_at = content.find("$userDsh").unwrap();
        let home_at = content.find("$env:DSH_HOME = $dshHome").unwrap();
        assert!(user_at < home_at);
    }

    #[test]
    fn sh_shim_prefers_user_dsh() {
        #[cfg(not(windows))]
        {
            let content = build_sh_shim(&sample_shim_paths(), &sample_dsh_home());
            assert!(content.contains(r#"exec "$dir/dsh" "$@""#));
            assert!(content.contains(r#"[ "$dir/dsh" -ef "$0" ]"#));
            // 用户 dsh 优先 > 注入 DSH_HOME
            let user_at = content.find(r#""$dir/dsh""#).unwrap();
            let home_at = content.find("export DSH_HOME").unwrap();
            assert!(user_at < home_at);
        }
    }

    /// shim 也要让核心信任系统 CA store：桌面端 Rust 侧读的是系统信任库，
    /// Node 默认只信自带 CA 列表，走 TLS 中间人的代理时核心会校验失败
    /// （issue #1530）。开关追加在用户自己的 NODE_OPTIONS 之后，不能覆盖它。
    #[test]
    fn shim_appends_the_system_ca_switch_to_node_options() {
        let cmd = build_cmd_shim(&sample_shim_paths(), &sample_dsh_home());
        assert!(cmd.contains(r#"set "NODE_OPTIONS=%NODE_OPTIONS% --use-system-ca""#));
        let ps1 = build_ps1_shim(&sample_shim_paths(), &sample_dsh_home());
        assert!(ps1.contains(r#"$env:NODE_OPTIONS = "$env:NODE_OPTIONS --use-system-ca""#));
        #[cfg(not(windows))]
        {
            let sh = build_sh_shim(&sample_shim_paths(), &sample_dsh_home());
            assert!(sh.contains(r#"export NODE_OPTIONS="${NODE_OPTIONS:-} --use-system-ca""#));
        }
    }

    /// node 启动器会转发用户自己的 node（可能不认识该开关，未知开关会让 Node
    /// 直接以 "bad option" 退出），因此不得带上系统信任库开关。
    #[test]
    fn node_launcher_shim_keeps_node_options_untouched() {
        let cmd = build_node_cmd_shim(&sample_shim_paths());
        assert!(!cmd.contains("--use-system-ca"));
        #[cfg(not(windows))]
        {
            let sh = build_node_sh_shim(&sample_shim_paths());
            assert!(!sh.contains("--use-system-ca"));
        }
    }

    /// PowerShell 没有 cmd 的 `setlocal`：`$env:` 写入是进程级的，脚本返回后仍在
    /// 调用者的会话里。留着开关会让用户随后跑的 node（早于 22.15 时不认这个选项）
    /// 直接退出，因此 PS1 shim 必须记住原值并在返回前还原。
    #[test]
    fn powershell_shims_restore_node_options_before_returning() {
        for content in [
            build_ps1_shim(&sample_shim_paths(), &sample_dsh_home()),
            build_pnpm_ps1_shim(&sample_shim_paths()),
        ] {
            assert!(
                content.contains("$dshNodeOptionsBefore = $env:NODE_OPTIONS"),
                "{content}"
            );
            assert!(content.contains("} finally {"), "{content}");
            assert!(
                content.contains("Remove-Item Env:NODE_OPTIONS"),
                "{content}"
            );
        }
        #[cfg(windows)]
        for content in [
            build_npm_cli_ps1_shim(&sample_shim_paths(), "npm", "npm-cli.js"),
            build_npm_cli_ps1_shim(&sample_shim_paths(), "npx", "npx-cli.js"),
        ] {
            assert!(
                content.contains("$dshNodeOptionsBefore = $env:NODE_OPTIONS"),
                "{content}"
            );
            assert!(content.contains("} finally {"), "{content}");
        }
    }

    /// npm/npx shim 找不到可用的 npm cli 时会转发用户自己的 npm：那是用户的运行时，
    /// 可能早于 22.15 而不认这个开关（未知开关会让 Node 直接退出），转发前必须把
    /// 调用者原来的 NODE_OPTIONS 原样还回去——改写它会误伤路径里恰好含该开关的文件名。
    #[test]
    fn npm_shims_hand_the_caller_node_options_back_unchanged() {        for content in [
            build_npm_cli_cmd_shim(&sample_shim_paths(), "npm", "npm-cli.js"),
            build_npm_cli_cmd_shim(&sample_shim_paths(), "npx", "npx-cli.js"),
        ] {
            assert!(
                content.contains(r#"set "DSH_NODE_OPTIONS_BEFORE=%NODE_OPTIONS%""#),
                "{content}"
            );
            let forward = content.find(":npm_forward_user").expect("forward branch");
            let restore = content[forward..]
                .find("DSH_NODE_OPTIONS_BEFORE")
                .expect("the caller's value is restored");
            let invoke = content[forward..].find("\"%USER_NPM%\" %*").expect("invoke");
            assert!(restore < invoke, "{content}");
            // 不得改写调用者的取值：路径里可能出现同名片段。
            assert!(!content.contains(": --use-system-ca="), "{content}");
        }
        #[cfg(windows)]
        for content in [
            build_npm_cli_ps1_shim(&sample_shim_paths(), "npm", "npm-cli.js"),
            build_npm_cli_ps1_shim(&sample_shim_paths(), "npx", "npx-cli.js"),
        ] {
            let forward = content.find("$userCommand").expect("forward branch");
            let restore = content[forward..]
                .find("$dshNodeOptionsBefore")
                .expect("the caller's value is restored");
            let invoke = content[forward..]
                .find("& $userCommand.Source @args")
                .expect("invoke");
            assert!(restore < invoke, "{content}");
            assert!(!content.contains("-replace"), "{content}");
        }
    }

    /// 真实执行生成的 npm cmd shim：转发到用户自己的 npm 时，调用者原来的
    /// NODE_OPTIONS 必须原样送达——既不能带上我们注入的开关，也不能被改写（路径里
    /// 可能恰好含同名片段的文件名，见 #1534 的评审意见）。
    #[cfg(windows)]
    #[test]
    fn npm_cmd_shim_hands_the_callers_node_options_to_the_user_npm() {
        let dir = dunce::canonicalize(temp_dir("npm-node-options")).unwrap();
        let shim_dir = dir.join("desktop-bin");
        let user_dir = dir.join("user-bin");
        std::fs::create_dir_all(&shim_dir).unwrap();
        std::fs::create_dir_all(&user_dir).unwrap();
        let mut paths = shim_paths_for(&dir.join("app"));
        paths.node_bin = dir.join("node-stub.cmd");
        std::fs::write(&paths.node_bin, "@echo off\r\nexit /b 0\r\n").unwrap();
        std::fs::write(
            shim_dir.join("npm.cmd"),
            build_npm_cli_cmd_shim(&paths, "npm", "npm-cli.js"),
        )
        .unwrap();
        std::fs::write(
            user_dir.join("npm.cmd"),
            "@echo off\r\necho USER_NPM_NODE_OPTIONS=[%NODE_OPTIONS%]\r\n",
        )
        .unwrap();
        let system_root = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
        let system32 = PathBuf::from(&system_root).join("System32");
        let path = std::env::join_paths([&shim_dir, &user_dir, &system32]).unwrap();
        let run = |node_options: Option<&str>| {
            let mut command = std::process::Command::new(system32.join("cmd.exe"));
            command
                .args(["/d", "/c"])
                .arg(shim_dir.join("npm.cmd"))
                .env("PATH", &path)
                .env("SystemRoot", &system_root);
            match node_options {
                Some(value) => {
                    command.env("NODE_OPTIONS", value);
                }
                None => {
                    command.env_remove("NODE_OPTIONS");
                }
            }
            command.output().unwrap()
        };
        let stdout =
            String::from_utf8_lossy(&run(Some(r"--require=C:\modules\--use-system-ca-hook.js")).stdout)
                .to_string();
        assert!(
            stdout.contains(r"USER_NPM_NODE_OPTIONS=[--require=C:\modules\--use-system-ca-hook.js]"),
            "unexpected stdout: {stdout:?}"
        );
        let stdout = String::from_utf8_lossy(&run(None).stdout).to_string();
        assert!(
            stdout.contains("USER_NPM_NODE_OPTIONS=[]"),
            "unexpected stdout: {stdout:?}"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    /// 同上，PowerShell 版本：`$env:` 是进程级的，还原必须同样逐字生效。
    #[cfg(windows)]
    #[test]
    fn npm_ps1_shim_hands_the_callers_node_options_to_the_user_npm() {
        let dir = dunce::canonicalize(temp_dir("npm-ps1-node-options")).unwrap();
        let shim_dir = dir.join("desktop-bin");
        let user_dir = dir.join("user-bin");
        std::fs::create_dir_all(&shim_dir).unwrap();
        std::fs::create_dir_all(&user_dir).unwrap();
        let mut paths = shim_paths_for(&dir.join("app"));
        paths.node_bin = dir.join("node-stub.cmd");
        std::fs::write(&paths.node_bin, "@echo off\r\nexit /b 0\r\n").unwrap();
        std::fs::write(
            shim_dir.join("npm.ps1"),
            build_npm_cli_ps1_shim(&paths, "npm", "npm-cli.js"),
        )
        .unwrap();
        std::fs::write(
            user_dir.join("npm.cmd"),
            "@echo off\r\necho USER_NPM_NODE_OPTIONS=[%NODE_OPTIONS%]\r\n",
        )
        .unwrap();
        let system_root = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
        let system32 = PathBuf::from(&system_root).join("System32");
        let path = std::env::join_paths([&shim_dir, &user_dir, &system32]).unwrap();
        let powershell = system32.join("WindowsPowerShell/v1.0/powershell.exe");
        let run = |node_options: Option<&str>| {
            let mut command = std::process::Command::new(&powershell);
            command
                .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"])
                .arg(shim_dir.join("npm.ps1"))
                .env("PATH", &path)
                .env("SystemRoot", &system_root);
            match node_options {
                Some(value) => {
                    command.env("NODE_OPTIONS", value);
                }
                None => {
                    command.env_remove("NODE_OPTIONS");
                }
            }
            command.output().unwrap()
        };
        let stdout =
            String::from_utf8_lossy(&run(Some(r"--require=C:\modules\--use-system-ca-hook.js")).stdout)
                .to_string();
        assert!(
            stdout.contains(r"USER_NPM_NODE_OPTIONS=[--require=C:\modules\--use-system-ca-hook.js]"),
            "unexpected stdout: {stdout:?}"
        );
        let stdout = String::from_utf8_lossy(&run(None).stdout).to_string();
        assert!(
            stdout.contains("USER_NPM_NODE_OPTIONS=[]"),
            "unexpected stdout: {stdout:?}"
        );
        let _ = std::fs::remove_dir_all(dir);
    }
