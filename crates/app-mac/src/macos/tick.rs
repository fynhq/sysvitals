//! Menu-bar sampling timer and run-loop tick.

use super::*;

pub(crate) fn reschedule_if_interval_changed() {
    let interval_ms = CONFIG.with(|c| c.borrow().sample.interval_ms);
    if APPLIED_INTERVAL_MS.get() == interval_ms {
        return;
    }
    let interval_secs = interval_ms as f64 / 1000.0;
    let block = block2::RcBlock::new(|_timer: std::ptr::NonNull<NSTimer>| {
        tick();
    });
    // SAFETY: the block captures nothing non-Send and fires on the main run
    // loop, same contract as the other timers here.
    let timer =
        unsafe { NSTimer::timerWithTimeInterval_repeats_block(interval_secs, true, &block) };
    timer.setTolerance(interval_secs * 0.1);
    let run_loop = NSRunLoop::mainRunLoop();
    unsafe { run_loop.addTimer_forMode(&timer, NSRunLoopCommonModes) };
    let prev = SAMPLE_TIMER.with(|slot| slot.replace(Some(timer)));
    if let Some(old) = prev {
        old.invalidate();
    }
    APPLIED_INTERVAL_MS.set(interval_ms);
}

pub(crate) fn tick() {
    reload_config_if_changed();
    reschedule_if_interval_changed();
    reap_children();
    watch_children();

    let cfg = CONFIG.with(|c| c.borrow().clone());
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);

    let snapshot = SAMPLER.with(|s| {
        let mut guard = s.borrow_mut();
        let sampler = guard.get_or_insert_with(Sampler::new);
        sampler.sample(now)
    });

    let restart = HISTORY_WRITER.with(|slot| {
        let mut slot = slot.borrow_mut();
        sysvitals_support::record_history_sample(&mut slot, &cfg, now, &snapshot);
        slot.take_restart_request()
    });
    if restart {
        restart_self();
    }

    let row = format_frame(&snapshot, &cfg);
    render_indicator(&row, &cfg);
}
