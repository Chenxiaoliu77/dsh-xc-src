//! Windows 平台的持有者判定：解析进程命令行、识别 `cmd.exe /C node`
//! 转发层并穿透到真实 node 进程，核对持有者与父进程归属。

use super::*;

/// 解析 `ps -axo pid=,command=` 的一行：返回 `(PID, 命令行)`。
///
/// 输出形如 `   12345 node /path/to/bin.js --profile web ...`（PID 前可能有
/// 前导空格、行尾有换行）。PID 缺失或不可解析的行返回 None（跳过该行）。
#[cfg_attr(windows, allow(dead_code))] // 仅 Unix 清场分支与测试使用
pub(crate) fn parse_ps_line(line: &str) -> Option<(u32, &str)> {
    let trimmed = line.trim_start();
    let split = trimmed.find(|c: char| c.is_whitespace())?;
    let pid = trimmed[..split].trim().parse::<u32>().ok()?;
    Some((pid, trimmed[split..].trim_start()))
}

/// 判断命令行中是否包含一个完整参数。
///
/// `ps` 会把 argv 用空格拼成命令行，但不会给本身含空格的参数补引号，因此不能
/// 用 `split_whitespace` 还原参数。改为在原始命令行中匹配完整字符串，并校验
/// 前后为空白或行边界；这样 macOS 的 `Library/Application Support` 路径也能
/// 正确识别，同时不会把路径前缀相似的其他参数误判为目标。
#[cfg_attr(windows, allow(dead_code))] // 仅 Unix 清场分支与测试使用
pub(crate) fn command_line_has_argument(cmdline: &str, argument: &str) -> bool {
    if argument.is_empty() {
        return false;
    }

    cmdline.match_indices(argument).any(|(start, matched)| {
        let before_is_boundary = cmdline[..start]
            .chars()
            .next_back()
            .is_none_or(char::is_whitespace);
        let end = start + matched.len();
        let after_is_boundary = cmdline[end..]
            .chars()
            .next()
            .is_none_or(char::is_whitespace);
        before_is_boundary && after_is_boundary
    })
}

/// 判断一个参数是否紧跟在另一个完整参数之后。
#[cfg_attr(windows, allow(dead_code))] // 仅 Unix 清场分支与测试使用
pub(crate) fn command_line_has_argument_after(cmdline: &str, preceding: &str, argument: &str) -> bool {
    if preceding.is_empty() || argument.is_empty() {
        return false;
    }

    cmdline.match_indices(preceding).any(|(start, matched)| {
        let end = start + matched.len();
        let rest = cmdline[end..].trim_start_matches(char::is_whitespace);
        rest.strip_prefix(argument)
            .is_some_and(|tail| tail.chars().next().is_none_or(char::is_whitespace))
    })
}

#[cfg(all(windows, test))]
pub(crate) fn is_windows_harness_command_line(cmdline: &str, dsh_bin: &str) -> bool {
    windows_harness_arguments(cmdline, dsh_bin).is_some()
}

#[cfg(windows)]
pub(crate) fn windows_harness_arguments(cmdline: &str, dsh_bin: &str) -> Option<Vec<String>> {
    let normalized = cmdline.replace('/', "\\");
    let path = dsh_bin.replace('/', "\\");
    // node 选项（`--max-old-space-size` 等）合法地夹在 node 与入口之间（issue #751）。
    let entry = if path.chars().any(char::is_whitespace) {
        format!(r#""{}""#, regex::escape(&path))
    } else {
        format!(r#"(?:"{}"|{})"#, regex::escape(&path), regex::escape(&path))
    };
    let boundary = format!(
        r#"(?i)^\s*(?:"(?:[^"\r\n]*\\)?node(?:\.exe)?"|(?:[^\s"]*\\)?node(?:\.exe)?)(?:\s+(?:"-[^"\r\n]*"|-[^\s"]*(?:"[^"\r\n]*")?))*\s+{entry}\s+--profile\s+(?:"[^"\r\n]+"|[^\s"]+)(?:\s+--patch\s+(?:"[^"\r\n]+"|[^\s"]+))?\s+--port\s+\d+\s+--no-open\s*$"#
    );
    let pattern = regex::Regex::new(&boundary).ok()?;
    if !pattern.is_match(&normalized) {
        return None;
    }
    let token = regex::Regex::new(r#"(?:[^\s"]+|"[^"\r\n]*")+"#).ok()?;
    Some(
        token
            .find_iter(&normalized)
            .skip(1)
            .map(|argument| argument.as_str().replace('"', ""))
            .collect(),
    )
}

#[cfg(windows)]
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct WindowsCommandLine {
    pub(crate) length: u16,
    pub(crate) maximum_length: u16,
    pub(crate) buffer: *const u16,
}

#[cfg(windows)]
pub(crate) fn decode_windows_command_line(buffer: &[usize], returned: usize) -> Option<String> {
    let header = std::mem::size_of::<WindowsCommandLine>();
    if returned < header || returned > std::mem::size_of_val(buffer) {
        return None;
    }
    let command = unsafe { std::ptr::read(buffer.as_ptr().cast::<WindowsCommandLine>()) };
    let base = buffer.as_ptr() as usize;
    let start = command.buffer as usize;
    if command.length % 2 != 0
        || command.maximum_length % 2 != 0
        || command.length > command.maximum_length
        || !start.is_multiple_of(std::mem::align_of::<u16>())
        || start < base.checked_add(header)?
        || start.checked_add(usize::from(command.maximum_length))? > base.checked_add(returned)?
    {
        return None;
    }
    let units = unsafe {
        std::slice::from_raw_parts(
            buffer.as_ptr().cast::<u16>().add((start - base) / 2),
            usize::from(command.length) / 2,
        )
    };
    if units.contains(&0) {
        return None;
    }
    String::from_utf16(units).ok()
}

#[cfg(windows)]
pub(crate) type QueryProcess = unsafe extern "system" fn(
    windows_sys::Win32::Foundation::HANDLE,
    u32,
    *mut std::ffi::c_void,
    u32,
    *mut u32,
) -> i32;

#[cfg(windows)]
pub(crate) fn path_within(path: &str, dir: &str) -> bool {
    let norm = |value: &str| {
        value
            .trim_start_matches(r"\\?\")
            .replace('/', "\\")
            .trim_end_matches('\\')
            .to_lowercase()
    };
    let (path, dir) = (norm(path), norm(dir));
    path == dir
        || path
            .strip_prefix(&dir)
            .is_some_and(|rest| rest.starts_with('\\'))
}

#[cfg(all(windows, target_pointer_width = "64"))]
pub(crate) fn windows_process_cwd(pid: u32, query: QueryProcess) -> Option<String> {
    use std::os::windows::io::FromRawHandle;
    use windows_sys::Win32::System::Diagnostics::Debug::ReadProcessMemory;
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_VM_READ,
    };

    let handle =
        unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_VM_READ, 0, pid) };
    if handle.is_null() {
        return None;
    }
    let handle = unsafe { OwnedHandle::from_raw_handle(handle) };
    let raw = handle.as_raw_handle();
    let mut basic = [0usize; 6];
    let mut returned = 0;
    if unsafe { query(raw, 0, basic.as_mut_ptr().cast(), 48, &mut returned) } < 0 {
        return None;
    }
    let read = |address: usize, buffer: *mut u8, length: usize| unsafe {
        ReadProcessMemory(
            raw,
            address as *const _,
            buffer.cast(),
            length,
            std::ptr::null_mut(),
        ) != 0
    };
    let mut parameters = 0usize;
    if basic[1] == 0 || !read(basic[1] + 0x20, (&mut parameters as *mut usize).cast(), 8) {
        return None;
    }
    let mut header = [0usize; 2];
    if parameters == 0 || !read(parameters + 0x38, header.as_mut_ptr().cast(), 16) {
        return None;
    }
    let length = header[0] & 0xffff;
    if length == 0 || !length.is_multiple_of(2) || header[1] == 0 {
        return None;
    }
    let mut units = vec![0u16; length / 2];
    if !read(header[1], units.as_mut_ptr().cast(), length) {
        return None;
    }
    String::from_utf16(&units).ok()
}

#[cfg(all(windows, not(target_pointer_width = "64")))]
pub(crate) fn windows_process_cwd(_pid: u32, _query: QueryProcess) -> Option<String> {
    None
}

// issue #1266：句柄锁只来自 CWD 与打开的文件，命令行会被转发层改写，故按 CWD 与已加载模块判定。
#[cfg(windows)]
pub(crate) fn windows_holds_core(pid: u32, core: &str, query: QueryProcess) -> bool {
    use std::os::windows::io::FromRawHandle;
    use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, MODULEENTRY32W, Module32FirstW, Module32NextW, TH32CS_SNAPMODULE,
        TH32CS_SNAPMODULE32,
    };

    if windows_process_cwd(pid, query).is_some_and(|cwd| path_within(&cwd, core)) {
        return true;
    }
    let snapshot =
        unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPMODULE | TH32CS_SNAPMODULE32, pid) };
    if snapshot == INVALID_HANDLE_VALUE {
        return false;
    }
    let snapshot = unsafe { OwnedHandle::from_raw_handle(snapshot) };
    let mut module: MODULEENTRY32W = unsafe { std::mem::zeroed() };
    module.dwSize = std::mem::size_of::<MODULEENTRY32W>() as u32;
    let mut present = unsafe { Module32FirstW(snapshot.as_raw_handle(), &mut module) };
    while present != 0 {
        let length = module
            .szExePath
            .iter()
            .position(|&unit| unit == 0)
            .unwrap_or(module.szExePath.len());
        if String::from_utf16(&module.szExePath[..length])
            .is_ok_and(|path| path_within(&path, core))
        {
            return true;
        }
        present = unsafe { Module32NextW(snapshot.as_raw_handle(), &mut module) };
    }
    false
}

#[cfg(windows)]
pub(crate) fn windows_process_snapshot(
    target_pid: Option<u32>,
    core_dir: Option<&str>,
) -> Result<Vec<u8>, String> {
    use std::collections::HashMap;
    use std::os::windows::io::FromRawHandle;
    use windows_sys::Win32::Foundation::{ERROR_NO_MORE_FILES, FILETIME, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
        TH32CS_SNAPPROCESS,
    };
    use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
    use windows_sys::Win32::System::SystemInformation::GetSystemTimePreciseAsFileTime;
    use windows_sys::Win32::System::Threading::{
        GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    };

    let module_name: Vec<_> = "ntdll.dll".encode_utf16().chain(Some(0)).collect();
    let module = unsafe { GetModuleHandleW(module_name.as_ptr()) };
    if module.is_null() {
        return Err("HARNESS_SWEEP_FAILED: process query unavailable".to_string());
    }
    let query: QueryProcess = unsafe {
        std::mem::transmute(
            GetProcAddress(module, c"NtQueryInformationProcess".as_ptr().cast())
                .ok_or("HARNESS_SWEEP_FAILED: process query unavailable")?,
        )
    };
    let mut sampled: FILETIME = unsafe { std::mem::zeroed() };
    // Toolhelp 不记录创建时间：快照开始后才创建的 PID 可能已复用旧父链。
    unsafe { GetSystemTimePreciseAsFileTime(&mut sampled) };
    let sampled = u64::from(sampled.dwHighDateTime) << 32 | u64::from(sampled.dwLowDateTime);
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if snapshot == INVALID_HANDLE_VALUE {
        return Err(format!(
            "HARNESS_SWEEP_FAILED: process enumeration failed: {}",
            std::io::Error::last_os_error()
        ));
    }
    let snapshot = unsafe { OwnedHandle::from_raw_handle(snapshot) };
    let mut entry: PROCESSENTRY32W = unsafe { std::mem::zeroed() };
    entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
    let mut processes = HashMap::new();
    let mut present = unsafe { Process32FirstW(snapshot.as_raw_handle(), &mut entry) };
    loop {
        if present == 0 {
            let error = std::io::Error::last_os_error();
            if error.raw_os_error() != Some(ERROR_NO_MORE_FILES as i32) {
                return Err(format!(
                    "HARNESS_SWEEP_FAILED: process enumeration failed: {error}"
                ));
            }
            break;
        }
        let length = entry
            .szExeFile
            .iter()
            .position(|&unit| unit == 0)
            .unwrap_or(entry.szExeFile.len());
        processes.insert(
            entry.th32ProcessID,
            (
                entry.th32ParentProcessID,
                WindowsProcessAncestor {
                    pid: entry.th32ProcessID,
                    created: 0,
                    name: String::from_utf16(&entry.szExeFile[..length]).unwrap_or_default(),
                    command_line: None,
                },
            ),
        );
        present = unsafe { Process32NextW(snapshot.as_raw_handle(), &mut entry) };
    }
    for (_, process) in processes.values_mut() {
        let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, process.pid) };
        if handle.is_null() {
            continue;
        }
        let handle = unsafe { OwnedHandle::from_raw_handle(handle) };
        let mut creation: FILETIME = unsafe { std::mem::zeroed() };
        let mut exit = creation;
        let mut kernel = creation;
        let mut user = creation;
        if unsafe {
            GetProcessTimes(
                handle.as_raw_handle(),
                &mut creation,
                &mut exit,
                &mut kernel,
                &mut user,
            )
        } == 0
        {
            continue;
        }
        let created = u64::from(creation.dwHighDateTime) << 32 | u64::from(creation.dwLowDateTime);
        if created == 0 || created > sampled {
            continue;
        }
        process.created = created;
        let mut needed = 0;
        let status = unsafe {
            query(
                handle.as_raw_handle(),
                60,
                std::ptr::null_mut(),
                0,
                &mut needed,
            )
        };
        if ![0xc0000004u32 as i32, 0xc0000023u32 as i32].contains(&status)
            || (needed as usize) < std::mem::size_of::<WindowsCommandLine>()
            || (needed as usize) > std::mem::size_of::<WindowsCommandLine>() + usize::from(u16::MAX)
        {
            continue;
        }
        let mut buffer = vec![0usize; (needed as usize).div_ceil(std::mem::size_of::<usize>())];
        let mut returned = 0;
        if unsafe {
            query(
                handle.as_raw_handle(),
                60,
                buffer.as_mut_ptr().cast(),
                needed,
                &mut returned,
            )
        } < 0
            || returned > needed
        {
            continue;
        }
        process.command_line = decode_windows_command_line(&buffer, returned as usize);
    }
    let mut output = Vec::new();
    for (&pid, (parent, process)) in &processes {
        if target_pid.is_some_and(|target| target != pid) {
            continue;
        }
        let Some(command_line) = &process.command_line else {
            continue;
        };
        let mut next = *parent;
        let mut ancestors = Vec::new();
        for _ in 0..8 {
            let Some((parent, ancestor)) = processes.get(&next) else {
                break;
            };
            ancestors.push(ancestor.clone());
            next = *parent;
        }
        let holds_core = target_pid.is_none()
            && pid != std::process::id()
            && core_dir.is_some_and(|core| windows_holds_core(pid, core, query));
        let in_harness_tree = command_line.contains("--no-open")
            || ancestors.iter().any(|ancestor| {
                ancestor
                    .command_line
                    .as_deref()
                    .is_some_and(|command| command.contains("--no-open"))
            });
        if target_pid.is_none() && !in_harness_tree && !holds_core {
            continue;
        }
        let entry = WindowsProcessEntry {
            pid,
            created: process.created,
            command_line: command_line.clone(),
            ancestors,
            ancestors_truncated: processes.contains_key(&next),
            holds_core,
        };
        serde_json::to_writer(&mut output, &entry).map_err(|error| {
            format!("HARNESS_SWEEP_FAILED: process snapshot serialization failed: {error}")
        })?;
        output.push(b'\n');
    }
    Ok(output)
}
