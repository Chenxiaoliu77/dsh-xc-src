//! 内部插件安装流水线：运行前置检查（`InternalPluginCheck`）、
//! 准备与就绪校验、`ensure_inner` 主流程与安装收尾（`finish_internal_install`）。

use super::*;

pub(crate) struct InternalPluginCheck {
    pub(crate) manifest: Option<serde_json::Value>,
    pub(crate) need: Vec<(String, String, PathBuf)>,
    pub(crate) orphans: Vec<String>,
    pub(crate) sources_ready: bool,
    pub(crate) migration_pending: bool,
}

/// on_entry 在每个条目真正开始核对前被调用（启动页据此指名当前条目，见 issue #1503）；
/// 只报名字，不参与任何判定。
pub(crate) fn prepare_internal_plugins(
    profile: &Path,
    dsh_home: &Path,
    internal: &[&PreinstallPluginInfo],
    prepare: bool,
    on_entry: impl Fn(&str),
    resolve_bundle: impl Fn(&str) -> Option<PathBuf>,
) -> Result<InternalPluginCheck, String> {
    let manifest_path = profile.join("package.json");
    let mut manifest = match std::fs::read_to_string(&manifest_path) {
        Ok(raw) => Some(
            serde_json::from_str::<serde_json::Value>(&raw)
                .map_err(|e| format!("INTERNAL_PLUGIN_MANIFEST_PARSE_FAILED: {e}"))?,
        ),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(format!("INTERNAL_PLUGIN_MANIFEST_READ_FAILED: {e}")),
    };
    if prepare {
        crate::service::perm::ensure_writable_path(profile, dsh_home, "PROFILE_NOT_WRITABLE")?;
    }
    let mut migration_pending =
        repair_loader_state(profile, dsh_home, internal, &mut manifest, prepare)?;
    let parsed = manifest
        .as_ref()
        .map(|value| serde_json::from_value::<ProfilePackageJson>(value.clone()))
        .transpose()
        .map_err(|error| format!("INTERNAL_PLUGIN_MANIFEST_SCHEMA_FAILED: {error}"))?;
    let empty_dependencies = HashMap::new();
    let dependencies = parsed
        .as_ref()
        .map(|manifest| &manifest.dependencies)
        .unwrap_or(&empty_dependencies);
    let keep: HashSet<&str> = internal
        .iter()
        .flat_map(|preset| [preset.id.as_str(), installed_name(preset)])
        .collect();
    let mut orphans = manifest
        .as_ref()
        .map(|manifest| collect_dangling_local_link_deps(manifest, &keep, profile))
        .unwrap_or_default();
    let mut need = Vec::new();
    let mut sources_ready = true;
    let mut skipped = HashSet::new();
    for preset in internal {
        let name = installed_name(preset);
        if super::super::disable::has_patch_disable(profile, &preset.id)
            || super::super::disable::has_patch_disable(profile, name)
        {
            continue;
        }
        let entry = profile.join("node_modules").join(name);
        on_entry(name);
        let entry_problem = internal_plugin_entry_problem(&entry);
        let link_ok = entry_problem.is_none();
        let bundled = resolve_bundle(&preset.id);
        let source_ready = bundled
            .as_deref()
            .map(internal_plugin_entry_problem)
            .unwrap_or_else(|| Some("INTERNAL_PLUGIN_SOURCE_ABSENT: no bundled directory".into()));
        let Some(bundled) = bundled.filter(|_| source_ready.is_none()) else {
            log::warn!(
                "INTERNAL_PLUGIN_SOURCE_MISSING: {name}: bundled manifest or host entry unavailable, skipping repair (installed_ready={link_ok}, installed_entry={}, installed_problem={entry_problem:?}, bundled_problem={source_ready:?})",
                entry.display()
            );
            sources_ready = false;
            if !link_ok {
                skipped.insert(name);
            }
            continue;
        };
        let name = name.to_string();
        let expected = bundled_dep_spec(&bundled);
        // ① 依赖声明：未声明，或声明的值不再指向当前捆绑目录（路径变更/被改
        // 写）→ 重装；② 依赖真实性：node_modules 链接/拷贝须真实存在（用户
        // 手动清过 node_modules 时声明可能残留但产物已不在）→ 重装。
        let declared = dependencies.get(&name);
        let dep_ok = declared.is_some_and(|actual| dep_matches_spec(actual, &expected));

        let bundle_ok = manifest
            .as_ref()
            .and_then(|value| value.pointer("/dsh/profile/bundles"))
            .and_then(|bundles| bundles.as_array())
            .is_some_and(|bundles| {
                bundles
                    .iter()
                    .any(|bundle| bundle.as_str() == Some(name.as_str()))
            });
        if !dep_ok || !link_ok || !bundle_ok {
            log::info!(
                "INTERNAL_PLUGIN_NEEDS_REINSTALL: {name}（dep_ok={dep_ok}, actual={declared:?}, expected={expected}, link_ok={link_ok}, entry={}, problem={entry_problem:?}, bundle_ok={bundle_ok}）",
                entry.display()
            );
            // 应用升级会移动 `.app` 内的捆绑目录，旧 profile 可能留下指向上个
            // 版本资源的悬空链接。pnpm 在处理这些入口时会在真正改写依赖前以
            // 254 退出；先只清理 node_modules 入口（绝不跟随链接删除目标），再
            // 走常规 add，令 pnpm 从当前捆绑目录重建链接。
            need.push((preset.id.clone(), name, entry));
        }
    }
    if let Some(value) = manifest.as_mut()
        && manifest::remove_internal_plugin_bundles(value, &skipped)
    {
        if prepare {
            write_profile_manifest(&manifest_path, value)?;
        } else {
            migration_pending = true;
        }
    }
    orphans.sort();
    orphans.dedup();
    Ok(InternalPluginCheck {
        manifest,
        need,
        orphans,
        sources_ready,
        migration_pending,
    })
}

pub(crate) fn require_running_plugins_ready(
    profile: &Path,
    check: &InternalPluginCheck,
) -> Result<(), String> {
    let fallback = profile
        .join(".dsh-module-fallback")
        .try_exists()
        .map_err(|error| format!("INTERNAL_PLUGIN_FALLBACK_READ_FAILED: {error}"))?;
    if check.manifest.is_none()
        || !check.need.is_empty()
        || !check.orphans.is_empty()
        || check.migration_pending
        || fallback
    {
        return Err(format!(
            "INTERNAL_PLUGIN_RESTART_REQUIRED: 内置插件需要修复；请停止当前服务后通过正常启动重试（need={:?}, orphans={:?}, migration={}, sources_ready={}, fallback={}）。",
            check
                .need
                .iter()
                .map(|(id, _, _)| id.as_str())
                .collect::<Vec<_>>(),
            check.orphans,
            check.migration_pending,
            check.sources_ready,
            fallback,
        ));
    }
    Ok(())
}

pub(crate) async fn prepare_internal_plugins_for_install(
    resolve_paths: impl FnOnce() -> (PathBuf, PathBuf),
    internal: &[&PreinstallPluginInfo],
    cancel: &tokio::sync::watch::Receiver<bool>,
    on_entry: &(dyn Fn(&str) + Sync),
    resolve_bundle: impl Fn(&str) -> Option<PathBuf>,
) -> Result<
    (
        tokio::sync::OwnedMutexGuard<()>,
        PathBuf,
        InternalPluginCheck,
    ),
    String,
> {
    let mut cancel_wait = cancel.clone();
    let operation = tokio::select! {
        operation = super::super::process::acquire_operation_lock() => operation?,
        _ = cancel_wait.wait_for(|cancelled| *cancelled) => {
            return Err("INTERNAL_PLUGIN_INSTALL_CANCELLED: plugin install was cancelled".into());
        }
    };
    if *cancel.borrow() {
        return Err("INTERNAL_PLUGIN_INSTALL_CANCELLED: plugin install was cancelled".into());
    }
    let (profile, dsh_home) = resolve_paths();
    let check = prepare_internal_plugins(
        &profile,
        &dsh_home,
        internal,
        true,
        on_entry,
        resolve_bundle,
    )?;
    Ok((operation, profile, check))
}

pub(crate) async fn ensure_inner(
    app_handle: &AppHandle,
    internal: &[&PreinstallPluginInfo],
    cancel: tokio::sync::watch::Receiver<bool>,
    owner: ProcessOwner,
) -> Result<(), String> {
    if *cancel.borrow() {
        return Err("INTERNAL_PLUGIN_INSTALL_CANCELLED: plugin install was cancelled".into());
    }
    let (operation, profile, check) = prepare_internal_plugins_for_install(
        || {
            (
                profile_dir(app_handle),
                config::get_dsh_data_path(app_handle),
            )
        },
        internal,
        &cancel,
        &|entry: &str| {
            emit_phase(
                app_handle,
                "progress",
                InternalPluginPhaseDetail::Checking,
                0,
                internal.len(),
                Some(entry),
            );
        },
        |id| bundled_plugin_dir(app_handle, id),
    )
    .await?;
    let manifest_path = profile.join("package.json");
    let InternalPluginCheck {
        mut manifest,
        need,
        orphans,
        ..
    } = check;
    if !orphans.is_empty() {
        log::info!("Uninstalling orphaned internal preset plugins: {orphans:?}");
        for name in &orphans {
            if !super::super::recovery::is_actionable_plugin_ref(name) {
                log::warn!("INTERNAL_PLUGIN_ORPHAN_SKIPPED: {name}（核心/官方包不执行孤儿卸载）");
                continue;
            }
            match super::super::uninstall_recovery(app_handle, name) {
                Ok(()) => {
                    if let Some(value) = manifest.as_mut() {
                        remove_internal_plugins_from_manifest(
                            value,
                            &HashSet::from([name.as_str()]),
                        );
                    }
                }
                Err(e) => log::warn!("INTERNAL_PLUGIN_ORPHAN_UNINSTALL_FAILED: {name}: {e}"),
            }
        }
    }
    // 无论本轮是否需要重装，都清理旧版 dsh 生成的 profile-local fallback。
    // 否则本轮 no-op 后，用户稍后从市场安装插件仍会把同一批 junction 交给 pnpm。
    //
    // best-effort（issue #466）：这只是旧目录的 housekeeping，失败绝不能中止本轮
    // 的插件核对/重装——该目录属主是 root（不可删除）时，用户看到的会是
    // 「Plugin installation 阶段失败：INTERNAL_PLUGIN_FALLBACK_REMOVE_FAILED」，
    // 把「档案目录权限不可写」这个真正要修的问题掩盖掉。与孤儿卸载「任何失败
    // 只记告警」的约定一致；安装失败分支同样忽略该错误。
    remove_legacy_profile_module_fallback_best_effort(&profile);
    if need.is_empty() {
        return Ok(());
    }

    let ids: Vec<String> = need.iter().map(|(id, _, _)| id.clone()).collect();
    log::info!("Reinstalling internal preset plugins: {ids:?}");

    // pnpm add 会先解析清单里的所有既有依赖。0.9.0 将随包目录从
    // `preset-plugins` 迁至 `internal-plugins` 后，旧 file:/link: 路径已不存在，pnpm
    // 会在真正改写依赖前以 ENOENT/254 退出。仅移除本轮即将重装的 internal 包声明
    // 与 bundle 引用，保留所有其它插件；add 成功后 dsh 会把它们按当前路径写回。
    if let Some(value) = manifest.as_mut() {
        let names: HashSet<&str> = need.iter().map(|(_, name, _)| name.as_str()).collect();
        if remove_internal_plugins_from_manifest(value, &names) {
            write_profile_manifest(&manifest_path, value)?;
        }
    }

    // 必须等全部检查完成后再删除旧入口：多个 internal id 可能映射到同一 npm 包，
    // 边遍历边删除会让后续原本健康的别名被误判缺失。统一去重后只删一次。
    //
    // 幂等跳过：仅删除「真的损坏/缺失」的入口。依赖声明缺失（dep_ok=false）但链接本身
    // 健康（link_ok=true）时仍会进入 need，此时绝不要 delete + recreate——Windows 下
    // 重建 junction/reparse point 后立即回读会随机 `-4094 [UNKNOWN] unknown error`
    // （issue #264），一处失败即令整个安装放弃、`link:` 依赖不落盘，下次启动又判定
    // dep_ok=false 再装，形成不可恢复的启动死循环。保留健康链接，交给本轮 `dsh plugin
    // add` 重写依赖声明即可（pnpm 处理 link: 依赖时会自行覆盖旧入口）。
    let mut entries = HashSet::new();
    for (_, name, entry) in &need {
        if !entries.insert(entry.clone()) {
            continue;
        }
        // pnpm 把整批 id 一次性交给子进程，逐条上报是为了让启动页在整个安装
        // 期间都有条目可指名；heartbeat 会沿用最后一条原因（issue #1503）。
        emit_phase(
            app_handle,
            "progress",
            InternalPluginPhaseDetail::Installing,
            0,
            ids.len(),
            Some(name),
        );
        if internal_plugin_entry_is_ready(entry) {
            log::info!(
                "INTERNAL_PLUGIN_ENTRY_HEALTHY: keeping intact link {} (no delete + recreate)",
                entry.display()
            );
            continue;
        }
        remove_stale_plugin_entry(entry).map_err(|e| {
            format!(
                "INTERNAL_PLUGIN_STALE_ENTRY_REMOVE_FAILED: {}: {e}",
                entry.display()
            )
        })?;
    }
    // 复用常规安装编排（环境准备/补齐 pnpm/`dsh plugin add file:<dir>`）；
    // 启动阶段无持有进程，install 内部不会停服务。失败同样交给调用方告警。
    let install_result = install_internal(app_handle, &ids, cancel, owner, &operation).await;
    let (_process, install_result) = finish_internal_install(install_result).await?;
    if let Err(e) = install_result {
        // 即使 pnpm 失败也清掉旧 fallback，下一次重试必须从干净入口开始。
        remove_legacy_profile_module_fallback_best_effort(&profile);
        // 两类**与内置插件本身无关**的 pnpm 失败都不该让启动自愈永久卡住：前者是
        // pnpm 的 `link:` 入口回读失败（libuv UV_UNKNOWN / 退出码 -4094，实时防护、
        // 云盘、重解析点过滤驱动等环境因素，重试与重装都越不过），后者是 pnpm 11 的
        // lockfile 供应链校验（`ERR_PNPM_MINIMUM_RELEASE_AGE_VIOLATION`）把档案里
        // **已声明**的条目按发布时间判成违规，于是每一次插件操作都在这里硬失败
        // （issue #1348：内置插件每轮被打回，dsh-taiwind 永不落盘、界面错位）。
        // 内置插件的产物就随包分发，本不需要 registry 复核，因此统一改由桌面端自建
        // 链接并补齐清单（见 [`materialize`]）。
        let offline_reason = if is_supply_chain_policy_failure(&e) {
            Some("[harness] pnpm 的供应链校验拒绝了档案锁文件，内置插件改由应用直接建立链接…")
        } else if is_link_materialization_failure(&e, &need) {
            Some("[harness] pnpm 未把插件链接落盘，改由应用直接建立链接…")
        } else {
            None
        };
        if let Some(line) = offline_reason {
            crate::service::workflow::instances::emit(
                app_handle,
                PREINSTALL_LOG_EVENT,
                PreinstallLogPayload {
                    line: line.to_string(),
                },
            );
            match materialize_internal_links(app_handle, &profile, &need) {
                Ok(()) => {
                    log::warn!(
                        "INTERNAL_PLUGIN_OFFLINE_LINK_RECOVERED: internal plugin links materialized after pnpm failure: {e}"
                    );
                    return Ok(());
                }
                Err(fallback) => {
                    log::error!("INTERNAL_PLUGIN_OFFLINE_LINK_FAILED: {fallback}");
                    return Err(format!(
                        "INTERNAL_PLUGIN_INSTALL_FAILED: {e}（离线自建链接兜底失败：{fallback}）\n{}",
                        link_readback_hint(&profile)
                    ));
                }
            }
        }
        // 同一签名但诊断里读不到失败路径：无法确认失败的是内置插件入口，因此不做
        // 兜底（免得把用户自己依赖的真实失败吞成成功），只给可操作的排除项提示。
        if is_untraceable_link_readback_failure(&e) {
            log::warn!("INTERNAL_PLUGIN_OFFLINE_LINK_UNATTRIBUTED: {e}");
            return Err(format!(
                "INTERNAL_PLUGIN_INSTALL_FAILED: {e}\n{}",
                link_readback_hint(&profile)
            ));
        }
        return Err(format!("INTERNAL_PLUGIN_INSTALL_FAILED: {e}"));
    }

    // pnpm 成功 ≠ 链接与清单落盘：核心的 install 会按自己解析到的插件集重写
    // `dependencies` 与 `dsh.profile.bundles`，解析不到的内置插件会被**剪掉**
    // （本机 web profile 实测 13→2、11→0）；pnpm 也可能以 0 退出却没建出入口
    // （目标目录对它不可见时只发警告，见 pnpm local-resolver）。两者都会让内置
    // 插件不挂载：宿主插件的 apply 不运行，索引恒 401、健康检查永远 `boot page
    // returned 401`、最终 Process boot 超时。收尾同时回读入口与清单，缺任一项
    // 就用同一套物化路径写回（幂等）——否则 `bundle_ok` 每轮判需重装、每轮又被打回原形。
    let missing_manifest = presets_missing_from_manifest(&profile, &need);
    let unlinked = unlinked_internal_entries(&need);
    if missing_manifest.is_some() || !unlinked.is_empty() {
        materialize_internal_links(app_handle, &profile, &need)
            .map_err(|error| format!("INTERNAL_PLUGIN_MANIFEST_RECOVER_FAILED: {error}"))?;
        log::warn!(
            "INTERNAL_PLUGIN_MANIFEST_RECOVERED: repaired internal plugins after install (missing_manifest={missing_manifest:?}, unlinked={unlinked:?})"
        );
    }

    Ok(())
}

pub(crate) async fn finish_internal_install(
    result: Result<(), String>,
) -> Result<(tokio::sync::OwnedMutexGuard<()>, Result<(), String>), String> {
    let process = super::super::process::acquire_process_lock().await?;
    if result.as_ref().is_err_and(|reason| {
        reason.starts_with("PLUGIN_OPERATION_CANCELLED:")
            || reason.starts_with("INTERNAL_PLUGIN_INSTALL_CANCELLED:")
    }) {
        return Err("INTERNAL_PLUGIN_INSTALL_CANCELLED: plugin install was cancelled".into());
    }
    Ok((process, result))
}
