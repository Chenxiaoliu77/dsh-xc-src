//! Harness 进程生命周期：本应用持有的根进程登记（PID + Windows 句柄成对存储）、
//! 启动守卫、进程树终止与退出状态回落，以及按 dsh 安装路径清扫历史残留的
//! 孤儿服务实例（各平台都按入口路径清扫：Windows 需穿过垫片的 `cmd.exe /C node`
//! 转发层判断持有者，Unix 的匹配与父进程状态无关，转发层自身也会被命中）。

#[cfg(test)]
use crate::AppHandle;
use crate::config;
use std::fs;
#[cfg(windows)]
use std::os::windows::io::{AsRawHandle, OwnedHandle};
use std::path::Path;
use std::process::Command;
#[cfg(windows)]
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};

use super::status;
use super::sweep::harness_pid_path;
use super::utils::wait_for_port_release;

mod ownership;
pub use ownership::*;
mod termination;
pub(crate) use termination::*;
mod windows_inspect;
pub(crate) use windows_inspect::*;
mod orphan;
pub(crate) use orphan::*;

pub fn core_dir_holders(core_dir: &Path) -> Vec<String> {
    #[cfg(windows)]
    {
        let Some(core_dir) = core_dir.to_str() else {
            return Vec::new();
        };
        let Ok(output) = windows_process_snapshot(None, Some(core_dir)) else {
            return Vec::new();
        };
        String::from_utf8_lossy(&output)
            .lines()
            .filter_map(|line| serde_json::from_str::<WindowsProcessEntry>(line).ok())
            .filter(|entry| entry.holds_core)
            .map(|entry| {
                let parent = entry.ancestors.first().map_or(0, |ancestor| ancestor.pid);
                format!("pid={} ppid={parent}", entry.pid)
            })
            .collect()
    }
    #[cfg(not(windows))]
    {
        let _ = core_dir;
        Vec::new()
    }
}

/// 判断命令行是否为「从本应用 dsh 安装目录启动的 Harness 服务」。
///
/// 除入口路径外同时核对桌面端服务启动参数，避免清扫时误伤用户并行执行的
/// `dsh plugin` 等短命令。
#[cfg_attr(windows, allow(dead_code))] // 仅 Unix 清场分支与测试使用
fn is_harness_command_line(cmdline: &str, dsh_bin: &str) -> bool {
    command_line_has_argument(cmdline, dsh_bin)
        && !command_line_has_argument_after(cmdline, dsh_bin, "plugin")
        && command_line_has_argument(cmdline, "--profile")
        && command_line_has_argument(cmdline, "--port")
}

/// 结束所有从本应用 dsh 安装目录启动的 Harness 服务进程（含历史崩溃残留的孤儿实例）。
///
/// 只停本应用当前持有的进程不够：`.harness.pid` 标记只记录最近一次会话的 PID，
/// 应用多次崩溃/强杀（任务管理器结束等）会遗留多个孤儿 dsh 进程、端口一路漂移
/// （3080→3081→…），`sweep_orphan_harness` 每次只能回收最近一个，更早的孤儿
/// 会持续占用 `dependencies/dsh` 目录的文件句柄（node 以该目录为 cwd 且模块
/// DLL 加载在内存），更新切换目录时触发 os error 32（INSTALL_BACKUP_FAILED）。
///
/// Windows 只结束同入口、同参数且穿过 cmd/node 转发链后已无真实宿主的服务。
/// Unix 保持原有 release 路径匹配行为：枚举 `ps` 按入口路径与启动参数匹配命令行，
/// 与父进程是否存活无关——垫片/shell 包装层的命令行同样带着入口路径与服务参数，
/// 因此转发层与其下方的真身会被分别命中，不存在 Windows 的转发层漏杀问题
/// （debug 构建跳过该分支，只按 `.harness.pid` 标记回收）。
pub fn terminate_stale_harness_processes(app_handle: &crate::AppHandle) -> Result<(), String> {
    if super::instances::profiles()
        .into_iter()
        .any(|profile| super::instances::scope_sync(profile, has_owned_process))
    {
        return Ok(());
    }
    #[cfg(windows)]
    {
        terminate_stale_harness_processes_at(&config::get_dsh_binary_path(app_handle))?;
    }
    #[cfg(not(windows))]
    {
        if cfg!(debug_assertions) {
            return Ok(());
        }
        // Unix 同样需要按路径清扫：打开中的文件允许重命名确实不阻塞更新切换，
        // 但崩溃/强杀残留的孤儿 dsh 实例会持续监听端口，下一次启动只能一路
        // 漂移端口（3080→3081→…）并被持久化，表现为「更新后端口递增」
        // （issue #91）。用 `ps -ww -axo pid=,command=` 枚举完整命令行（`-ww`
        // 防止 macOS 按终端宽度截断长路径），按参数边界匹配本应用 dsh 入口与
        // 服务参数，不会误杀用户其它 node/dsh 命令，因此可安全地全部结束。
        let dsh_bin = config::get_dsh_binary_path(app_handle);
        let Some(dsh_bin_str) = dsh_bin.to_str() else {
            return Err("HARNESS_SWEEP_FAILED: invalid entry path".to_string());
        };
        let Ok(output) = Command::new("ps")
            .args(["-ww", "-axo", "pid=,command="])
            .output()
        else {
            return Err("HARNESS_SWEEP_FAILED: cannot enumerate service processes".to_string());
        };
        for line in String::from_utf8_lossy(&output.stdout).lines() {
            let Some((pid, cmdline)) = parse_ps_line(line) else {
                continue;
            };
            if !is_harness_command_line(cmdline, dsh_bin_str) {
                continue;
            }
            log::warn!("Terminating stale Harness service process {pid} (from dsh install dir)");
            kill_pid_tree(pid);
        }
    }
    Ok(())
}

#[cfg(unix)]
pub(super) fn warn_if_inotify_watch_limit_low() {
    let Some(limit) = crate::config::linux_inotify_max_user_watches() else {
        return;
    };
    if limit < crate::config::MIN_INOTIFY_MAX_USER_WATCHES {
        log::warn!(
            "Linux inotify.max_user_watches is {} (below recommended {}); dsh web may crash with ENOSPC (issue #116). To fix, run `sudo sysctl fs.inotify.max_user_watches={}` and write the same value to /etc/sysctl.conf to persist.",
            limit,
            crate::config::MIN_INOTIFY_MAX_USER_WATCHES,
            crate::config::MIN_INOTIFY_MAX_USER_WATCHES,
        );
    }
}

/// 停止 Harness 服务
pub async fn stop<R: tauri::Runtime>(app_handle: crate::AppHandle<R>) -> Result<(), String> {
    let profile = super::instances::current_profile()
        .unwrap_or_else(|| crate::service::profile::active_profile(&app_handle));
    super::instances::scope(profile.clone(), async move {
        log::info!("Stopping Harness service...");
        // 重置启动守卫，确保后续 launch 可以重新拉起；仅结束持有的根进程树。
        // 进程终止涉及 WaitForSingleObject（至多 5s）与 taskkill/kill 等同步阻塞
        // 调用，移出 Tokio 执行线程避免卡住其他并发任务（WARN-7/P2-#20）。
        launch_guard().store(false, Ordering::SeqCst);
        let terminated = tauri::async_runtime::spawn_blocking(move || {
            super::instances::scope_sync(profile, terminate_owned_process)
        })
        .await
        .map_err(|e| format!("STOP_FAILED: {e}"))?
        .map_err(|()| "STOP_FAILED: Harness process did not stop".to_string())?;
        // 清理孤儿清扫标记：正常停止的实例不应被下次启动当作残留
        let _ = fs::remove_file(harness_pid_path(&app_handle));

        let port = super::instances::port(&app_handle);
        #[cfg(windows)]
        let entry = crate::service::core::active_dsh_binary(&app_handle);
        let profile = super::instances::current_profile()
            .unwrap_or_else(|| crate::service::profile::active_profile(&app_handle));
        tauri::async_runtime::spawn_blocking(move || {
            super::instances::scope_sync(profile, || -> Result<(), String> {
                if terminated && wait_for_port_release(port, PORT_RELEASE_WAIT) {
                    return Ok(());
                }
                #[cfg(windows)]
                reclaim_orphan_port(&entry, port)?;
                Ok(())
            })
        })
        .await
        .map_err(|error| format!("STOP_FAILED: {error}"))??;

        status::set_status(status::Status::Stopped);
        status::emit_status(&app_handle);
        Ok(())
    })
    .await
}

/// 交付安装包前的同步停服：结束持有的 Harness 进程树 → 等端口释放 → 清清扫标记。
///
/// 安装器（Windows 的 `CheckIfAppIsRunning` → taskkill、macOS 安装脚本的
/// `CheckIfAppIsRunning`）会强杀桌面端进程，让应用走不到正常退出路径；桌面端一旦
/// 先消失，它持有的 Harness 子进程就变成孤儿继续占着配置端口，更新后新实例启动
/// 撞上 EADDRINUSE（表现为「更新后进不去」）。因此**打开安装包之前**必须先停服，
/// 这是平台无关的要求，不能只在某一条调用路径上做。
///
/// 同步、可在退出路径调用（无 async 运行时依赖）：进程从 SIGKILL 返回那一刻已死，
/// 但内核回收监听套接字仍有短暂滞后，故结束过进程后补一次有界等待，让紧随其后的
/// 安装器/新实例看到端口已释放。没持有进程时不等待，避免在用户可见路径上白耗。
fn stop_instance_for_installer(app_handle: &crate::AppHandle) -> Result<(), String> {
    stop_instance_at(
        &harness_pid_path(app_handle),
        super::instances::port(app_handle),
        #[cfg(windows)]
        &crate::service::core::active_dsh_binary(app_handle),
    )
}

pub(super) fn stop_instance_at(
    pid_path: &Path,
    port: u16,
    #[cfg(windows)] entry: &Path,
) -> Result<(), String> {
    let terminated = terminate_owned_process()
        .map_err(|()| "STOP_FAILED: Harness process did not stop".to_string())?;
    #[cfg(not(windows))]
    if !terminated {
        return Ok(());
    }
    #[cfg(windows)]
    let _ = terminated;
    let _ = fs::remove_file(pid_path);
    if !wait_for_port_release(port, PORT_RELEASE_WAIT) {
        #[cfg(windows)]
        {
            reclaim_orphan_port(entry, port)?;
        }
    }
    log::info!("Harness stopped for installer handoff");
    Ok(())
}

/// 应用退出时同步回收 Harness 进程。
///
/// 退出路径上不更新状态，只结束当前应用持有的 Harness 进程树（与安装器交接共用
/// [`stop_for_installer`]，保证两条路径行为一致）。
pub fn stop_for_installer(app_handle: &crate::AppHandle) -> Result<(), String> {
    let mut profiles = super::instances::profiles();
    if profiles.is_empty() {
        profiles.push(crate::service::profile::active_profile(app_handle));
    }
    let mut result = Ok(());
    for profile in profiles {
        if let Err(error) =
            super::instances::scope_sync(profile, || stop_instance_for_installer(app_handle))
        {
            result = Err(error);
        }
    }
    result
}

pub fn stop_on_exit(app_handle: &crate::AppHandle) {
    super::instances::begin_shutdown();
    if let Err(error) = stop_for_installer(app_handle) {
        log::error!("Harness exit cleanup failed: {error}");
    }
}

#[cfg(test)]
mod tests;
