//! Harness 根进程的持有登记：进程启动守卫、PID 与 Windows 句柄成对存储、
//! 持有者令牌交换（`acquire_core_transition`），以及持有者意外退出时的
//! 通知与状态回落。

use super::*;

/// 当前持有的 Harness 根进程意外退出时通知前端的专用事件。
pub(crate) const HARNESS_PROCESS_EXITED_EVENT: &str = "harness-process-exited";

/// Harness 根进程退出事件载荷。退出码在 Unix 被信号终止或系统查询失败时为空。
#[derive(Clone, Debug, serde::Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct HarnessProcessExitedPayload {
    pub(crate) pid: u32,
    pub(crate) exit_code: Option<i64>,
}

/// 结束进程后等待端口回落的上限（正常情况毫秒级返回，只有真占用才等到上限）。
pub(crate) const PORT_RELEASE_WAIT: std::time::Duration = std::time::Duration::from_millis(1500);

/// 启动守卫：并发调用 `launch` 时只允许一个真正拉起 dsh 进程
pub(crate) fn launch_guard() -> Arc<AtomicBool> {
    Arc::clone(&super::super::instances::instance().launching)
}

/// 当前进程内由桌面端创建的 Harness 根进程（PID + Windows 句柄）。
///
/// PID 与句柄装在同一把锁的可选值里：`take()` 一次性成对取出，保证
/// 「PID 清空」与「句柄关闭」之间不存在跨原子竞态（WARN-6）。历史上 PID/句柄
/// 分两个 `Atomic*` 存储，`stop` 读 PID 与监视线程清句柄之间有微窗口可能导致
/// 漏杀或重复 close。
#[derive(Clone)]
pub(crate) struct OwnedProcess {
    pub(crate) pid: u32,
    #[cfg(windows)]
    pub(crate) handle: Arc<OwnedHandle>,
}

/// 本次启动是否已按 dsh 入口路径清扫过历史残留。
///
/// 启动期的两处清扫（setup 的 sweep_orphan_harness 与 launch 前的那次）读的是同一份
/// 进程快照：两次之间没有任何进程由本应用拉起，结论不会变化，而 Windows 上一次全量
/// 枚举约 0.3–0.6s，重复执行纯属浪费启动时间。
pub(crate) static STARTUP_SWEEP_DONE: AtomicBool = AtomicBool::new(false);

/// 取用一次清扫机会：本次启动已清扫过时返回 false，调用方跳过重复清扫。
///
/// 先取后清，并发调用里只有一个真正执行。
pub(crate) fn take_startup_sweep() -> bool {
    !STARTUP_SWEEP_DONE.swap(true, Ordering::SeqCst)
}

pub(crate) fn retry_startup_sweep() {
    STARTUP_SWEEP_DONE.store(false, Ordering::SeqCst);
}

pub(crate) fn register_owned_process<T>(
    previous_pid: Option<u32>,
    spawn: impl FnOnce() -> Result<(OwnedProcess, T), String>,
) -> Result<Option<T>, String> {
    register_owned_process_at(
        &super::super::instances::instance(),
        super::super::instances::registration_gate(),
        previous_pid,
        spawn,
    )
}

pub(crate) fn register_owned_process_at<T>(
    instance: &super::super::instances::Instance,
    shutdown: &std::sync::Mutex<bool>,
    previous_pid: Option<u32>,
    spawn: impl FnOnce() -> Result<(OwnedProcess, T), String>,
) -> Result<Option<T>, String> {
    let shutdown = shutdown.lock().unwrap_or_else(|error| error.into_inner());
    let mut guard = instance.process.lock().unwrap_or_else(|e| e.into_inner());
    if *shutdown
        || !instance.launching.load(Ordering::SeqCst)
        || guard.as_ref().map(|process| process.pid) != previous_pid
    {
        return Ok(None);
    }
    instance.reset_launch_url();
    let (owned, value) = match spawn() {
        Ok(spawned) => spawned,
        Err(error) => {
            instance.reset_launch_url();
            return Err(error);
        }
    };
    *guard = Some(owned);
    Ok(Some(value))
}

pub(crate) fn take_owned_process() -> Option<OwnedProcess> {
    let instance = super::super::instances::instance();
    let mut guard = instance.process.lock().unwrap_or_else(|e| e.into_inner());
    instance.launching.store(false, Ordering::SeqCst);
    instance.reset_launch_url();
    guard.take()
}

/// 纯函数部分：便于单测，不触碰全局状态。
pub(crate) fn take_owned_process_if_matching(
    owned: &mut Option<OwnedProcess>,
    pid: u32,
) -> Option<OwnedProcess> {
    if owned.as_ref().map(|p| p.pid) == Some(pid) {
        owned.take()
    } else {
        None
    }
}

pub(crate) struct LaunchGuard(pub(crate) Arc<AtomicBool>);

impl Drop for LaunchGuard {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

/// 核心目录操作互斥锁：统一串行化「切换目录」与「启动并登记进程」两个临界区。
///
/// 不能只用一个布尔守卫：两个并发切换可能互相覆盖/清除状态，且 launch 在检查
/// 守卫与登记进程之间仍存在窗口。使用同一把 Tokio mutex 后，切换从停服到目录
/// 互换完成、launch 从最终状态检查到进程登记均保持互斥，避免 Harness 进程在
/// `dependencies/dsh` 目录交换期间加载 DLL 并产生 Windows os error 32。
pub(crate) fn core_transition_lock() -> &'static Arc<tokio::sync::Mutex<()>> {
    static LOCK: OnceLock<Arc<tokio::sync::Mutex<()>>> = OnceLock::new();
    LOCK.get_or_init(|| Arc::new(tokio::sync::Mutex::new(())))
}

/// 获取核心目录操作互斥锁，最长等待 15 秒。
///
/// 调用方必须从获取锁开始，持续持有到目录切换完成或 Harness 进程登记完成；
/// RAII guard 会在所有成功/失败路径自动释放。超时必须失败返回，避免切换或启动
/// 卡死后永久阻塞后续所有核心操作。
pub async fn acquire_core_transition() -> Result<tokio::sync::OwnedMutexGuard<()>, String> {
    const CORE_TRANSITION_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(15);
    tokio::time::timeout(
        CORE_TRANSITION_TIMEOUT,
        Arc::clone(core_transition_lock()).lock_owned(),
    )
    .await
    .map_err(|error| {
        format!(
            "CORE_TRANSITION_TIMEOUT: timed out after {} seconds waiting for core transition lock: {error}",
            CORE_TRANSITION_TIMEOUT.as_secs()
        )
    })
}

/// 是否持有 Harness 进程。与其它访问器一致：锁被毒化（panic 残留）时取回
/// 毒化守卫继续读取，而不是把「已登记进程」误报为「无」。
pub fn has_owned_process() -> bool {
    crate::service::workflow::instances::instance()
        .process
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .is_some()
}

pub fn owned_process_pid() -> Option<u32> {
    crate::service::workflow::instances::instance()
        .process
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .as_ref()
        .map(|process| process.pid)
}

/// 处理「持有的 dsh 进程退出」这一事实（由退出监视线程与健康检查 tick 共用）：
///
/// - 仅当退出的 PID 仍是当前登记的那个进程时才清空持有（按 pid 匹配），
///   PID/句柄作为整体成对取出——杜绝「读 PID」与「清句柄」
///   之间的跨原子竞态（WARN-6），也杜绝旧监视线程误清新启动进程的登记；
/// - 匹配成功后无条件回落到 Stopped——进程可能在 Starting 或 Running 阶段
///   退出，任何情况下都不能继续广播一个已经失效的运行状态（WARN-5）。
///
/// 幂等：多次调用只会生效一次，后续调用返回 None。
#[cfg(test)]
pub(crate) fn on_owned_process_exit<R: tauri::Runtime>(
    app_handle: &AppHandle<R>,
    pid: u32,
    exit_code: impl FnOnce(&OwnedProcess) -> Option<i64>,
) -> Option<OwnedProcess> {
    on_owned_process_exit_at(pid, exit_code, |payload| {
        status::emit_status(app_handle);
        super::super::instances::emit(app_handle, HARNESS_PROCESS_EXITED_EVENT, payload);
    })
}

/// Unix 信号终止编码成负退出码（issue #1490），与 split_exit_code 成对；
/// 信号号永不为负，因此可安全与普通退出码区分。
#[cfg_attr(windows, allow(dead_code))] // 仅 Unix 启动监视使用
pub(crate) fn signal_exit_code(signal: i32) -> i64 {
    -i64::from(signal)
}

/// 还原 signal_exit_code 的编码：退出码仍按原有约定为空，信号只用于日志诊断。
pub(crate) fn split_exit_code(code: Option<i64>) -> (Option<i64>, Option<i32>) {
    match code {
        Some(code) if code < 0 => (None, i32::try_from(-code).ok()),
        code => (code, None),
    }
}

/// 信号号 → 可检索的日志描述（如 SIGSEGV (signal 11)），未知信号只报编号。
pub(crate) fn signal_description(signal: i32) -> String {
    let name = match signal {
        2 => "SIGINT",
        3 => "SIGQUIT",
        4 => "SIGILL",
        5 => "SIGTRAP",
        6 => "SIGABRT",
        7 => "SIGBUS",
        8 => "SIGFPE",
        9 => "SIGKILL",
        11 => "SIGSEGV",
        13 => "SIGPIPE",
        14 => "SIGALRM",
        15 => "SIGTERM",
        _ => return format!("signal {signal}"),
    };
    format!("{name} (signal {signal})")
}

pub(crate) fn on_owned_process_exit_at(
    pid: u32,
    exit_code: impl FnOnce(&OwnedProcess) -> Option<i64>,
    notify: impl FnOnce(HarnessProcessExitedPayload),
) -> Option<OwnedProcess> {
    let (owned, exit_code) = {
        let instance = super::super::instances::instance();
        let mut guard = instance
            .process
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let owned = take_owned_process_if_matching(&mut guard, pid)?;
        instance.reset_launch_url();
        // issue #1075：报告路径落盘前不让健康探测观察到 ownership 丢失。
        let exit_code = exit_code(&owned);
        *instance
            .status
            .lock()
            .unwrap_or_else(|error| error.into_inner()) = status::Status::Stopped;
        (owned, exit_code)
    };

    let (exit_code, signal) = split_exit_code(exit_code);
    if let Some(code) = exit_code {
        log::warn!(
            "Owned Harness process {} exited with code {code}; resetting status to Stopped",
            owned.pid
        );
        // SIGABRT：V8 堆耗尽（`JavaScript heap out of memory`）是桌面端最常见的成因
        // （issue #699），补一条可检索的日志，便于在没有前端时定位。
        if code == 134 {
            log::warn!(
                "HARNESS_HEAP_OOM: Harness aborted (code 134 / SIGABRT); an exhausted V8 heap \
                 limit is the common cause — raise the service memory limit in Settings"
            );
        }
    } else if let Some(signal) = signal {
        log::warn!(
            "Owned Harness process {} terminated by {}; resetting status to Stopped",
            owned.pid,
            signal_description(signal)
        );
    } else {
        log::warn!(
            "Owned Harness process {} exited (exit code unavailable); resetting status to Stopped",
            owned.pid
        );
    }

    notify(HarnessProcessExitedPayload {
        pid: owned.pid,
        exit_code,
    });
    Some(owned)
}
