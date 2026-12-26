use super::*;
/// 单表采集任务。
///
/// 每台设备都有独立的探测状态：
/// - 任务启动后立即尝试一次；
/// - 尚未成功读到数据或链路失败时，每 20 秒探测重试；
/// - 正常在线时按设备采集周期（连续拉取 5 秒）运行；
/// - 表删除/停用由 sync_pollers 取消令牌，本任务自然退出。
pub(super) async fn poller_task(
    ctx: TaskCtx,
    meter_id: i64,
    token: Arc<CancellationToken>,
    shutdown: CancellationToken,
) {
    let mut first_attempt = true;
    let mut consecutive_link_failures = 0_u32;
    loop {
        let configured_interval_s = ctx
            .state
            .meter_by_id(meter_id)
            .map(|m| m.record.collect_interval_s)
            .unwrap_or(0);
        if configured_interval_s == 0 {
            return;
        }
        let interval_s = effective_collect_interval_s(
            ctx.state.continuous_pull_enabled(meter_id),
            configured_interval_s,
        );
        let wait_s = if first_attempt {
            0
        } else if consecutive_link_failures > 0 {
            DEVICE_PROBE_INTERVAL_S
        } else {
            interval_s
        };
        if wait_s > 0 {
            tokio::select! {
                _ = shutdown.cancelled() => return, _ = token.cancelled() => return, _ =
                tokio::time::sleep(Duration::from_secs(wait_s.max(1))) => {}
            }
        }
        first_attempt = false;
        let Some(meter) = ctx.state.meter_by_id(meter_id) else {
            return;
        };
        if !ctx.store.channel_enabled(&meter.record.channel_id).unwrap_or(false) {
            let event_id = format!("CHANNEL_DISABLED:{}", meter.record.channel_id);
            raise_gateway_alarm(
                &ctx,
                &meter,
                &event_id,
                "CHANNEL_DISABLED",
                "MAJOR",
                format!("RS485 通道 {} 未启用或不存在", meter.record.channel_id),
            );
            consecutive_link_failures = consecutive_link_failures.saturating_add(1);
            continue;
        }
        recover_gateway_alarm(
            &ctx,
            &meter,
            &format!("CHANNEL_DISABLED:{}", meter.record.channel_id),
            "CHANNEL_DISABLED",
            format!("RS485 通道 {} 已恢复", meter.record.channel_id),
        );
        let rows = ctx.store.register_map(&meter.record.profile).unwrap_or_default();
        if rows.is_empty() {
            ctx.emitter
                .emit(
                    "WARN",
                    "poller",
                    format!(
                        "档案 {} 为空，跳过采集 {}", meter.record.profile, meter
                        .record.device_sn
                    ),
                );
            continue;
        }
        let specs = specs_of(&rows);
        let Some(transport) = ensure_channel_transport(&ctx, &meter).await else {
            handle_channel_unavailable(&ctx, &meter);
            consecutive_link_failures = consecutive_link_failures.saturating_add(1);
            continue;
        };
        recover_gateway_alarm(
            &ctx,
            &meter,
            &format!("CHANNEL_UNAVAILABLE:{}", meter.record.channel_id),
            "CHANNEL_UNAVAILABLE",
            format!("RS485 通道 {} 传输已恢复", meter.record.channel_id),
        );
        match poll_once(&transport, &meter.record, &specs).await {
            Ok(points) => {
                if consecutive_link_failures > 0 {
                    ctx.emitter
                        .emit(
                            "INFO",
                            "poller",
                            format!(
                                "{} 已恢复采集，恢复正常采集周期", meter.record.device_sn
                            ),
                        );
                }
                consecutive_link_failures = 0;
                handle_sample(&ctx, &meter, points).await
            }
            Err(e) => {
                consecutive_link_failures = consecutive_link_failures.saturating_add(1);
                if consecutive_link_failures == DEVICE_OFFLINE_FAILURE_THRESHOLD {
                    ctx.emitter
                        .emit(
                            "WARN",
                            "poller",
                            format!(
                                "{} 连续 {} 次未采集到数据，后续每 {} 秒探测一次", meter
                                .record.device_sn, DEVICE_OFFLINE_FAILURE_THRESHOLD,
                                DEVICE_PROBE_INTERVAL_S
                            ),
                        );
                }
                handle_poll_failure(&ctx, &meter, e)
            }
        }
    }
}
pub(super) fn handle_channel_unavailable(ctx: &TaskCtx, meter: &MeterRuntime) {
    raise_gateway_alarm(
        ctx,
        meter,
        &format!("CHANNEL_UNAVAILABLE:{}", meter.record.channel_id),
        "CHANNEL_UNAVAILABLE",
        "MAJOR",
        format!("RS485 通道 {} 未建立串口传输", meter.record.channel_id),
    );
}
