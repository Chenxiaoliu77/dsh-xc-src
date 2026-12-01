//! 历史残留清扫：按 dsh 安装入口路径匹配各平台孤儿服务实例，
//! 复用端口先回收、再按入口路径终止对应进程树。

use super::*;

#[cfg(windows)]
pub(crate) fn terminate_stale_harness_processes_at(dsh_bin: &Path) -> Result<(), String> {
    let core_dir = dsh_bin
        .ancestors()
        .find(|dir| {
            dir.parent().and_then(Path::file_name) == Some(std::ffi::OsStr::new("dependencies"))
        })
        .and_then(Path::to_str);
    let output = windows_process_snapshot(None, core_dir)?;
    let dsh_bin = dsh_bin
        .to_str()
        .ok_or("HARNESS_SWEEP_FAILED: invalid entry path")?;
    let instance = super::super::instances::instance();
    let owned_pid = instance
        .process
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .as_ref()
        .map(|process| process.pid);
    // 结束进程后不再固定补睡：端口释放实测是毫秒级（taskkill 返回后约 1ms），
    // 而紧随其后的启动会以 `wait_for_port_release` 等到端口真正回落，固定睡眠
    // 只是把这段滞后放大成白等。
    let targets = orphan_harness_pids(&output, dsh_bin, owned_pid);
    for &(pid, created) in &targets {
        terminate_confirmed_process(pid, created)?;
    }
    for line in String::from_utf8_lossy(&output).lines() {
        if orphan_harness_pids(line.as_bytes(), dsh_bin, owned_pid).is_empty() {
            continue;
        }
        if let Ok(entry) = serde_json::from_str::<WindowsProcessEntry>(line)
            && !targets.iter().any(|&(pid, _)| pid == entry.pid)
        {
            terminate_confirmed_process(entry.pid, entry.created)?;
        }
    }
    Ok(())
}

#[cfg(windows)]
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum OrphanDecision {
    Terminate,
    AlreadyExited,
    Mismatch,
}

#[cfg(windows)]
pub(crate) fn confirm_orphan_decision(running: bool, expected: u64, observed: u64) -> OrphanDecision {
    if expected == 0 || expected != observed {
        OrphanDecision::Mismatch
    } else if running {
        OrphanDecision::Terminate
    } else {
        OrphanDecision::AlreadyExited
    }
}

#[cfg(windows)]
pub(crate) fn terminate_confirmed_process(pid: u32, created: u64) -> Result<bool, String> {
    use windows_sys::Win32::Foundation::{CloseHandle, FILETIME, WAIT_TIMEOUT};
    use windows_sys::Win32::System::Threading::{
        GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE,
        PROCESS_TERMINATE, WaitForSingleObject,
    };

    let handle = unsafe {
        OpenProcess(
            PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE | PROCESS_TERMINATE,
            0,
            pid,
        )
    };
    if handle.is_null() {
        let error = std::io::Error::last_os_error();
        if error.raw_os_error() == Some(87) {
            return Ok(false);
        }
        return Err(format!(
            "HARNESS_CLEANUP_FAILED: cannot open confirmed orphan {pid}: {error}"
        ));
    }
    let mut creation = FILETIME {
        dwLowDateTime: 0,
        dwHighDateTime: 0,
    };
    let mut exit = creation;
    let mut kernel = creation;
    let mut user = creation;
    let queried =
        unsafe { GetProcessTimes(handle, &mut creation, &mut exit, &mut kernel, &mut user) };
    let state = unsafe { WaitForSingleObject(handle, 0) };
    if queried == 0
        || (state != WAIT_TIMEOUT && state != windows_sys::Win32::Foundation::WAIT_OBJECT_0)
    {
        unsafe { CloseHandle(handle) };
        return Err(format!(
            "HARNESS_CLEANUP_FAILED: cannot verify process {pid}"
        ));
    }
    let observed = u64::from(creation.dwHighDateTime) << 32 | u64::from(creation.dwLowDateTime);
    let decision = confirm_orphan_decision(state == WAIT_TIMEOUT, created, observed);
    let result = match decision {
        OrphanDecision::Terminate => {
            log::warn!("Terminating confirmed orphan Harness process {pid}");
            terminate_windows_process(pid, handle, kill_pid_tree).map(|()| true)
        }
        OrphanDecision::AlreadyExited => {
            log::warn!("Confirmed orphan Harness process {pid} already exited or is exiting");
            Ok(true)
        }
        OrphanDecision::Mismatch => {
            log::warn!(
                "Skipping orphan Harness process {pid}: creation time mismatch (expected {created}, observed {observed})"
            );
            Ok(false)
        }
    };
    unsafe { CloseHandle(handle) };
    result
}

#[cfg(windows)]
pub(crate) fn terminate_windows_process(
    pid: u32,
    handle: windows_sys::Win32::Foundation::HANDLE,
    kill_tree: impl FnOnce(u32),
) -> Result<(), String> {
    use windows_sys::Win32::Foundation::{ERROR_ACCESS_DENIED, WAIT_OBJECT_0, WAIT_TIMEOUT};
    use windows_sys::Win32::System::Threading::{TerminateProcess, WaitForSingleObject};
    match unsafe { WaitForSingleObject(handle, 0) } {
        WAIT_OBJECT_0 => return Ok(()),
        WAIT_TIMEOUT => {}
        _ => {
            return Err(format!(
                "HARNESS_CLEANUP_FAILED: cannot query process {pid}"
            ));
        }
    }
    kill_tree(pid);
    if unsafe { WaitForSingleObject(handle, 1000) } == WAIT_OBJECT_0 {
        return Ok(());
    }
    // issue #1074：taskkill 失败后只升级已确认的句柄，不重新按裸 PID 打开进程。
    log::warn!("Harness process {pid} survived taskkill; terminating the retained handle");
    let termination_error =
        (unsafe { TerminateProcess(handle, 1) } == 0).then(std::io::Error::last_os_error);
    let terminating = termination_error.as_ref().is_some_and(|error| error.raw_os_error() == Some(ERROR_ACCESS_DENIED as i32));
    if terminating {
        log::warn!("Harness process {pid} is already terminating; waiting for it to exit");
    }
    let wait_ms = if terminating { 15000 } else { 5000 };
    if unsafe { WaitForSingleObject(handle, wait_ms) } != WAIT_OBJECT_0 {
        if let Some(error) = termination_error {
            return Err(format!(
                "HARNESS_CLEANUP_FAILED: cannot terminate process {pid}: {error}"
            ));
        }
        return Err(format!(
            "HARNESS_CLEANUP_FAILED: process {pid} did not exit"
        ));
    }
    Ok(())
}

#[cfg(windows)]
pub(crate) fn reclaim_orphan_port(dsh_bin: &Path, port: u16) -> Result<bool, String> {
    use super::super::sweep::port_owner_pid;
    use super::super::utils::is_port_in_use;
    if !is_port_in_use(port) {
        return Ok(true);
    }
    let Some(pid) = port_owner_pid(port) else {
        log::warn!("PORT_OWNER: port={port} pid=unknown ownership=unknown");
        return Ok(false);
    };
    if super::super::instances::profiles()
        .into_iter()
        .any(|profile| super::super::instances::scope_sync(profile, owned_process_pid) == Some(pid))
    {
        return Ok(false);
    }
    let output = match windows_process_snapshot(Some(pid), None) {
        Ok(output) => output,
        Err(error) => {
            log::warn!("PORT_OWNER: port={port} pid={pid} ownership=unknown: {error}");
            return Ok(false);
        }
    };
    let entry = dsh_bin
        .to_str()
        .ok_or("HARNESS_SWEEP_FAILED: invalid entry path")?;
    let targets = orphan_harness_pids(&output, entry, owned_process_pid());
    log::warn!(
        "PORT_OWNER: port={port} pid={pid} ownership={} process={}",
        if targets.is_empty() {
            "protected-or-unknown"
        } else {
            "confirmed-orphan"
        },
        String::from_utf8_lossy(&output).trim()
    );
    if targets.is_empty() {
        return Ok(!is_port_in_use(port));
    }
    let listener = String::from_utf8_lossy(&output)
        .lines()
        .find_map(|line| serde_json::from_str::<WindowsProcessEntry>(line).ok())
        .ok_or("HARNESS_CLEANUP_FAILED: confirmed listener snapshot missing")?;
    for (root_pid, created) in targets {
        terminate_confirmed_process(root_pid, created)?;
    }
    let terminated = terminate_confirmed_process(listener.pid, listener.created)?;
    if wait_for_port_release(port, PORT_RELEASE_WAIT) {
        return Ok(true);
    }
    if !terminated || port_owner_pid(port) != Some(pid) {
        log::warn!(
            "PORT_OWNER: port={port} ownership changed after orphan check; preserving new listener"
        );
        return Ok(false);
    }
    Err(format!(
        "HARNESS_CLEANUP_FAILED: confirmed orphan listener {pid} did not release port {port}"
    ))
}

#[cfg(windows)]
#[derive(serde::Deserialize, serde::Serialize)]
pub(crate) struct WindowsProcessEntry {
    pub(crate) pid: u32,
    pub(crate) created: u64,
    #[serde(rename = "commandLine")]
    pub(crate) command_line: String,
    #[serde(default)]
    pub(crate) ancestors: Vec<WindowsProcessAncestor>,
    #[serde(default, rename = "ancestorsTruncated")]
    pub(crate) ancestors_truncated: bool,
    #[serde(default, rename = "holdsCore")]
    pub(crate) holds_core: bool,
}

#[cfg(windows)]
#[derive(Clone, serde::Deserialize, serde::Serialize)]
pub(crate) struct WindowsProcessAncestor {
    pub(crate) pid: u32,
    pub(crate) created: u64,
    pub(crate) name: String,
    #[serde(rename = "commandLine")]
    pub(crate) command_line: Option<String>,
}

#[cfg(windows)]
pub(crate) fn windows_relay_arguments(
    ancestor: &WindowsProcessAncestor,
    dsh_bin: &str,
) -> Option<Vec<String>> {
    if !ancestor.name.eq_ignore_ascii_case("cmd.exe") {
        return None;
    }
    let command = ancestor.command_line.as_deref()?;
    if command.contains(['&', '|', '<', '>', '^', '%', '\n', '\r']) {
        return None;
    }
    let prefix = regex::Regex::new(
        r#"(?i)^\s*(?:"(?:[^"\r\n]*\\)?cmd(?:\.exe)?"|(?:[^\s"]*\\)?cmd(?:\.exe)?)\s+/c\s+"#,
    )
    .ok()?;
    let matched = prefix.find(command)?;
    windows_harness_arguments(&command[matched.end()..], dsh_bin)
}

#[cfg(windows)]
pub(crate) fn orphan_root(
    pid: u32,
    created: u64,
    arguments: &[String],
    mut child_is_relay: bool,
    ancestors: &[WindowsProcessAncestor],
    dsh_bin: &str,
    owned_pid: Option<u32>,
) -> Option<(u32, u64)> {
    let mut root = (pid, created);
    let mut descendant = created;
    let mut seen = vec![pid];
    for ancestor in ancestors {
        if ancestor.created > descendant {
            break;
        }
        let relay = windows_relay_arguments(ancestor, dsh_bin).as_deref() == Some(arguments);
        let shim = child_is_relay
            && ancestor.name.eq_ignore_ascii_case("node.exe")
            && ancestor.command_line.as_deref().is_some_and(|command| {
                windows_harness_arguments(command, dsh_bin).as_deref() == Some(arguments)
            });
        if ancestor.created == 0
            || Some(ancestor.pid) == owned_pid
            || seen.contains(&ancestor.pid)
            || !(relay || shim)
        {
            return None;
        }
        seen.push(ancestor.pid);
        root = (ancestor.pid, ancestor.created);
        descendant = ancestor.created;
        child_is_relay = relay;
    }
    (Some(root.0) != owned_pid).then_some(root)
}

// issue #1122：只穿过同一命令的 cmd 转发层及其直接 node 垫片，仍须向上确认真实宿主。
// issue #1266：会话子进程命令行不含入口，但持有核心目录时，从其最近的入口祖先起按同一规则找根。
#[cfg(windows)]
pub(crate) fn orphan_harness_pids(output: &[u8], dsh_bin: &str, owned_pid: Option<u32>) -> Vec<(u32, u64)> {
    let mut targets: Vec<(u32, u64)> = Vec::new();
    for entry in String::from_utf8_lossy(output)
        .lines()
        .filter_map(|line| serde_json::from_str::<WindowsProcessEntry>(line).ok())
    {
        if entry.created == 0 || entry.ancestors_truncated || Some(entry.pid) == owned_pid {
            continue;
        }
        let root = if let Some(arguments) = windows_harness_arguments(&entry.command_line, dsh_bin)
        {
            orphan_root(
                entry.pid,
                entry.created,
                &arguments,
                false,
                &entry.ancestors,
                dsh_bin,
                owned_pid,
            )
        } else if entry.holds_core {
            entry
                .ancestors
                .iter()
                .enumerate()
                .find_map(|(index, ancestor)| {
                    let relay = windows_relay_arguments(ancestor, dsh_bin);
                    let arguments = relay.clone().or_else(|| {
                        ancestor
                            .command_line
                            .as_deref()
                            .and_then(|command| windows_harness_arguments(command, dsh_bin))
                    })?;
                    Some(orphan_root(
                        ancestor.pid,
                        ancestor.created,
                        &arguments,
                        relay.is_some(),
                        &entry.ancestors[index + 1..],
                        dsh_bin,
                        owned_pid,
                    ))
                })
                .flatten()
        } else {
            None
        };
        if let Some(root) = root
            && !targets.contains(&root)
        {
            targets.push(root);
        }
    }
    targets
}
