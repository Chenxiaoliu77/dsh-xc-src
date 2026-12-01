//! 进程树终止：只结束本应用当前进程创建并仍持有的 Harness 进程树，
//! 跨进程组转发时保留原始持有者证据，退出状态按管道回落。

use super::*;

/// 只结束本应用当前进程创建并仍持有的 Harness 进程树。
///
/// 返回是否真的结束了一个进程：调用方据此决定要不要等端口释放。没有持有进程时
/// 是纯 no-op，不该白等——退出与安装器路径都在用户可见的关键路径上。
pub(crate) fn terminate_owned_process() -> Result<bool, ()> {
    // 一次性取出 PID+句柄（成对），杜绝「PID 已清空/句柄未清」的漏杀窗口
    let Some(owned) = take_owned_process() else {
        return Ok(false);
    };

    #[cfg(windows)]
    {
        let handle = owned.handle.as_raw_handle();
        if let Err(error) = terminate_windows_process(owned.pid, handle, kill_pid_tree) {
            log::error!("{error}");
            log::error!("Harness process {} is still running after stop", owned.pid);
            let instance = super::super::instances::instance();
            let mut guard = instance
                .process
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            if guard.is_none() {
                *guard = Some(owned);
            }
            return Err(());
        }
    }

    #[cfg(unix)]
    {
        kill_pid_tree(owned.pid);
    }

    Ok(true)
}

/// 结束进程树（Windows `taskkill /PID <pid> /T /F`；Unix 负 PID 进程组，与
/// 启动时 `process_group(0)` 对应）。调用方需先确认 PID 确实指向目标进程。
pub(crate) fn kill_pid_tree(pid: u32) {
    #[cfg(windows)]
    {
        let mut cmd = Command::new("taskkill");
        cmd.args(["/PID", &pid.to_string(), "/T", "/F"]);
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
        cmd.stdout(Stdio::null());
        cmd.stderr(Stdio::null());
        match cmd.output() {
            Ok(output) if output.status.success() => {}
            Ok(output) => log::error!(
                "Failed to stop Harness process tree {pid}: taskkill exited with {}",
                output.status
            ),
            Err(e) => log::error!("Failed to stop Harness process tree {pid}: {e}"),
        }
    }

    #[cfg(unix)]
    {
        // Harness 根进程启动在独立进程组中，负 PID 只作用于该进程树；手动通过
        // CLI 拉起的外围 dsh 进程未必有独立进程组（组信号报错），此时回退直接
        // 杀 PID——PID 的归属已由调用方确认（路径匹配或 .harness.pid 双重确认），
        // 绝不会误杀未知进程。
        let group = format!("-{pid}");
        let group_term_ok = Command::new("kill")
            .args(["-TERM", "--", &group])
            .output()
            .map(|output| output.status.success())
            .unwrap_or(false);
        if !group_term_ok {
            let _ = Command::new("kill")
                .args(["-TERM", "--", &pid.to_string()])
                .output();
        }
        std::thread::sleep(std::time::Duration::from_millis(300));
        let group_kill_ok = Command::new("kill")
            .args(["-KILL", "--", &group])
            .output()
            .map(|output| output.status.success())
            .unwrap_or(false);
        if !group_kill_ok {
            let _ = Command::new("kill")
                .args(["-KILL", "--", &pid.to_string()])
                .output();
        }
    }
}
