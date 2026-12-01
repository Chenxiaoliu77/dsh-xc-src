//! Ensure 飞行控制：并发去重的 ensure 入口、订阅等待（`subscribe_or_start`）、
//! 飞行结果接收与取消（`cancel`），任务重入与阶段事件在此收口。

use super::*;

pub(crate) async fn ensure(app_handle: &AppHandle) -> Result<(), String> {
    let profile = crate::service::profile::active_profile(app_handle);
    crate::service::workflow::instances::scope(profile, ensure_scoped(app_handle)).await
}

pub(crate) async fn ensure_scoped(app_handle: &AppHandle) -> Result<(), String> {
    let lock = ensure_lock(&crate::service::profile::active_profile(app_handle));
    let presets = load_presets(app_handle);
    let core_version = crate::service::core::active_version(app_handle);
    let internal: Vec<_> = presets
        .into_iter()
        .filter(|p| p.internal && !p.unsupported_on(core_version.as_deref()))
        .collect();
    if crate::service::workflow::has_owned_process() {
        if config::manifest::read(app_handle).is_none() {
            return Err("INTERNAL_PLUGIN_RESTART_REQUIRED: 内置插件清单不可读；请恢复应用资源后通过正常启动重试。".into());
        }
        let refs: Vec<_> = internal.iter().collect();
        let profile = profile_dir(app_handle);
        let check = prepare_internal_plugins(
            &profile,
            &config::get_dsh_data_path(app_handle),
            &refs,
            false,
            |entry: &str| {
                emit_phase(
                    app_handle,
                    "progress",
                    InternalPluginPhaseDetail::Checking,
                    0,
                    refs.len(),
                    Some(entry),
                );
            },
            |id| bundled_plugin_dir(app_handle, id),
        )?;
        return require_running_plugins_ready(&profile, &check);
    }
    // 同一次启动的两路调用：后到的一路输入未变、且前一路刚成功，直接复用结论，
    // 连下面的失效链接清理、可写性预检与 loader 状态修复一起跳过（issue #766）。
    let fingerprint = ensure_fingerprint(app_handle, &internal);
    let reused = if internal.is_empty() {
        false
    } else {
        lock.lock().await.reuse(fingerprint)
    };
    if reused {
        log::debug!(
            "Internal plugin check already succeeded for the current profile state, skipping"
        );
        return Ok(());
    }
    let outcome =
        receive_current_or_next_flight(|| subscribe_or_start(app_handle, &internal)).await;
    if outcome.is_ok() {
        // 记「完成后的」指纹：本轮自己写回的状态（去重/修复/安装）就是已被核对过的
        // 状态，后到的那一路按同一状态算指纹即可命中，不会白跑第二轮。
        lock.lock()
            .await
            .record(ensure_fingerprint(app_handle, &internal));
    }
    outcome
}

pub(crate) async fn subscribe_or_start(
    app_handle: &AppHandle,
    internal: &[PreinstallPluginInfo],
) -> EnsureSubscription {
    let profile = crate::service::profile::active_profile(app_handle);
    let lock = ensure_lock(&profile);
    let mut coordinator = lock.lock().await;
    match coordinator.subscribe() {
        Some(subscription) => subscription,
        None => {
            let (id, owner, result_tx, result_rx, cancel_tx, cancel_rx) = coordinator.start();
            let app_handle = app_handle.clone();
            let internal = internal.to_vec();
            let lock = lock.clone();
            tauri::async_runtime::spawn(crate::service::workflow::instances::scope(
                profile,
                async move {
                    let mut outcome =
                        run_ensure_operation(&app_handle, &internal, owner, cancel_tx, cancel_rx)
                            .await;
                    // 强杀返回不等于持有句柄的 wait 已完成；必须等精确 owner 的 PID
                    // 守卫随 wait 退出，才能发布结果并允许 Retry 创建下一次 flight。

                    if !wait_for_owner_release(owner, ENSURE_OWNER_DRAIN_TIMEOUT).await {
                        let reason = format!(
                            "INTERNAL_PLUGIN_PROCESS_REAP_TIMEOUT: plugin process owner {owner:?} remained active for {} seconds",
                            ENSURE_OWNER_DRAIN_TIMEOUT.as_secs()
                        );
                        log::error!("{reason}");
                        outcome = Err(reason.clone());
                        let _ = result_tx.send(Some(outcome));
                        lock.lock().await.mark_cleanup_failed(id, reason);
                        // 保留 cleanup-failed flight 与唯一 owner；进程锁仍由 wait 线程持有。
                        // 若系统最终完成 reap，再释放 flight 允许后续 Retry。
                        while super::super::process::active_plugin_pid(owner).is_some() {
                            tokio::time::sleep(ENSURE_OWNER_DRAIN_INTERVAL).await;
                        }
                        lock.lock().await.finish(id);
                        return;
                    }
                    lock.lock().await.finish(id);
                    let _ = result_tx.send(Some(outcome));
                },
            ));
            EnsureSubscription::Running(result_rx)
        }
    }
}

pub(crate) async fn receive_current_or_next_flight<F, Fut>(mut acquire: F) -> Result<(), String>
where
    F: FnMut() -> Fut,
    Fut: Future<Output = EnsureSubscription>,
{
    loop {
        let subscription = acquire().await;
        match subscription {
            EnsureSubscription::Running(mut result) => {
                return receive_flight_result(&mut result).await?;
            }
            EnsureSubscription::Cancelling(mut result) => {
                // Retry 不继承已取消 flight 的结果；等它完成清理并从 coordinator
                // 移除后回到循环，创建且只创建一个全新的 flight。
                let _ = receive_flight_result(&mut result).await?;
            }
            EnsureSubscription::CleanupFailed(reason) => return Err(reason),
        }
    }
}

pub(crate) async fn wait_for_owner_release(
    owner: super::super::process::ProcessOwner,
    timeout: std::time::Duration,
) -> bool {
    wait_for_release_with(
        || super::super::process::active_plugin_pid(owner).is_some(),
        timeout,
        ENSURE_OWNER_DRAIN_INTERVAL,
    )
    .await
}

pub(crate) async fn wait_for_release_with<F>(
    mut is_active: F,
    timeout: std::time::Duration,
    interval: std::time::Duration,
) -> bool
where
    F: FnMut() -> bool,
{
    let started = tokio::time::Instant::now();
    loop {
        if !is_active() {
            return true;
        }
        let elapsed = started.elapsed();
        if elapsed >= timeout {
            return false;
        }
        tokio::time::sleep(interval.min(timeout - elapsed)).await;
    }
}

pub(crate) async fn receive_flight_result(
    result: &mut tokio::sync::watch::Receiver<Option<Result<(), String>>>,
) -> Result<Result<(), String>, String> {
    loop {
        if let Some(outcome) = result.borrow().clone() {
            return Ok(outcome);
        }
        result.changed().await.map_err(|_| {
            "INTERNAL_PLUGIN_ENSURE_DROPPED: install task ended without result".to_string()
        })?;
    }
}

/// 取消共享的内置插件安装并等待拥有者完成清理，确保 Retry 不会叠加新进程。
pub(crate) async fn cancel() -> Result<(), String> {
    let mut result = {
        let profile = crate::service::workflow::instances::current_profile()
            .unwrap_or_else(|| crate::service::profile::DEFAULT_PROFILE.into());
        let lock = ensure_lock(&profile);
        let mut coordinator = lock.lock().await;
        let Some(active) = &coordinator.active else {
            return Ok(());
        };
        log::info!(
            "cancelling internal plugin ensure flight owned by {:?}",
            active.owner
        );
        coordinator
            .begin_cancel()
            .expect("active flight must remain present while coordinator lock is held")
    };
    match receive_flight_result(&mut result).await? {
        Err(reason) if reason.starts_with("INTERNAL_PLUGIN_PROCESS_REAP_TIMEOUT:") => Err(reason),
        _ => Ok(()),
    }
}

pub(crate) async fn run_ensure_operation(
    app_handle: &AppHandle,
    internal: &[PreinstallPluginInfo],
    owner: ProcessOwner,
    cancel_tx: tokio::sync::watch::Sender<bool>,
    cancel: tokio::sync::watch::Receiver<bool>,
) -> Result<(), String> {
    let total = internal.len();
    emit_phase(
        app_handle,
        "loading",
        InternalPluginPhaseDetail::Waiting,
        0,
        total,
        None,
    );
    let refs: Vec<_> = internal.iter().collect();
    let operation = ensure_inner(app_handle, &refs, cancel.clone(), owner);
    wait_for_ensure_operation(
        operation,
        total,
        owner,
        cancel_tx,
        cancel,
        |phase, detail, completed| emit_phase(app_handle, phase, detail, completed, total, None),
    )
    .await
}

pub(crate) async fn wait_for_ensure_operation(
    operation: impl Future<Output = Result<(), String>>,
    total: usize,
    owner: ProcessOwner,
    cancel_tx: tokio::sync::watch::Sender<bool>,
    mut cancel: tokio::sync::watch::Receiver<bool>,
    mut emit: impl FnMut(&'static str, InternalPluginPhaseDetail, usize),
) -> Result<(), String> {
    tokio::pin!(operation);
    let deadline = tokio::time::sleep(ENSURE_ABSOLUTE_TIMEOUT);
    tokio::pin!(deadline);
    let period = std::time::Duration::from_secs(5);
    let mut heartbeat = tokio::time::interval_at(tokio::time::Instant::now() + period, period);
    heartbeat.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        tokio::select! {
            outcome = &mut operation => {
                if outcome.as_ref().is_err_and(|reason| reason.starts_with("INTERNAL_PLUGIN_INSTALL_CANCELLED:")) {
                    emit("done", InternalPluginPhaseDetail::Cancelled, 0);
                } else {
                    emit("done", InternalPluginPhaseDetail::Done, total);
                }
                return outcome;
            }
            _ = &mut deadline => {
                let reason = "INTERNAL_PLUGIN_INSTALL_TIMEOUT: plugin install exceeded 600 seconds";
                log::error!("{reason}");
                let _ = cancel_tx.send(true);
                terminate_owned_install(owner).await;
                if tokio::time::timeout(ENSURE_CLEANUP_TIMEOUT, &mut operation).await.is_err() {
                    log::error!("INTERNAL_PLUGIN_CLEANUP_TIMEOUT: plugin process did not exit after forced termination");
                }
                emit("done", InternalPluginPhaseDetail::Timeout, 0);
                return Err(reason.to_string());
            }
            changed = cancel.changed() => {
                if changed.is_err() || *cancel.borrow() {
                    let reason = "INTERNAL_PLUGIN_INSTALL_CANCELLED: plugin install was cancelled";
                    log::warn!("{reason}");
                    terminate_owned_install(owner).await;
                    if tokio::time::timeout(ENSURE_CLEANUP_TIMEOUT, &mut operation).await.is_err() {
                        log::error!("INTERNAL_PLUGIN_CLEANUP_TIMEOUT: plugin process did not exit after forced termination");
                    }
                    emit("done", InternalPluginPhaseDetail::Cancelled, 0);
                    return Err(reason.to_string());
                }
            }
            _ = heartbeat.tick() => {
                emit("progress", InternalPluginPhaseDetail::Heartbeat, 0);
            }
        }
    }
}

pub(crate) fn emit_phase(
    app_handle: &AppHandle,
    phase: &'static str,
    detail: InternalPluginPhaseDetail,
    completed: usize,
    total: usize,
    entry: Option<&str>,
) {
    crate::service::workflow::instances::emit(
        app_handle,
        "internal-plugins-phase",
        InternalPluginsPhase {
            phase,
            detail,
            completed,
            total,
            entry: entry.map(str::to_string),
        },
    );
}
