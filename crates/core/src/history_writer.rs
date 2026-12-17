//! Background history writer and database recovery.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, SyncSender};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::config::history_path;
use crate::store::{is_corruption_error, Store, RAW_RETENTION_SECS};

const WRITE_FAILURE_LIMIT: u32 = 3;

const OPEN_RETRY_COOLDOWN: Duration = Duration::from_secs(60);

const SPAWN_RETRY_COOLDOWN: Duration = Duration::from_secs(300);

// 300 samples cover ten minutes at the default two-second interval while keeping a stalled
// writer from growing memory without bound.
const QUEUE_CAPACITY: usize = 300;

const DROP_LOG_INTERVAL: Duration = Duration::from_secs(60);

// A wall-clock jump beyond the raw retention window is not a normal sampling gap; letting it
// reach Store would make the jumped sample the prune reference and delete the old history.
const MAX_FORWARD_SAMPLE_GAP_SECS: i64 = RAW_RETENTION_SECS;

// A missing wake event leaves the guard rejecting every sample; restarting the indicator is
// equivalent to the user doing it by hand and re-anchors the per-process high-water mark.
const SKEW_RESTART_STREAK: u32 = 3;

const SKEW_RESTART_RETRY: u32 = 300;

pub type LogFn = Arc<dyn Fn(&str, &str) + Send + Sync + 'static>;

enum RecordOutcome {
    Queued,
    Full,
    Closed,
}

#[derive(Debug, Clone, Copy)]
struct HistorySample {
    ts: i64,
    cpu: f64,
    mem: f64,
    retention_days: u32,
    resync: bool,
}

pub struct HistoryWriter {
    tx: Option<SyncSender<HistorySample>>,
    done: Receiver<()>,
    handle: Option<thread::JoinHandle<()>>,
    restart_requested: Arc<AtomicBool>,
}

impl HistoryWriter {
    pub fn spawn(log: LogFn) -> std::io::Result<Self> {
        let path = history_path()
            .map_err(|e| std::io::Error::other(format!("history path unavailable: {e}")))?;
        Self::spawn_at(log, path)
    }

    pub fn spawn_at(log: LogFn, path: PathBuf) -> std::io::Result<Self> {
        Self::spawn_at_with_capacity(log, path, QUEUE_CAPACITY)
    }

    fn spawn_at_with_capacity(log: LogFn, path: PathBuf, capacity: usize) -> std::io::Result<Self> {
        let (tx, rx) = mpsc::sync_channel(capacity);
        let (done_tx, done) = mpsc::sync_channel(1);
        let restart_requested = Arc::new(AtomicBool::new(false));
        let worker_restart = Arc::clone(&restart_requested);
        let handle = thread::Builder::new()
            .name("sysvitals-history".to_string())
            .spawn(move || run(rx, log, path, done_tx, worker_restart))?;
        Ok(Self {
            tx: Some(tx),
            done,
            handle: Some(handle),
            restart_requested,
        })
    }

    fn try_record(
        &self,
        ts: i64,
        cpu: f64,
        mem: f64,
        retention_days: u32,
        resync: bool,
    ) -> RecordOutcome {
        let Some(tx) = self.tx.as_ref() else {
            return RecordOutcome::Closed;
        };
        try_send_sample(
            tx,
            HistorySample {
                ts,
                cpu,
                mem,
                retention_days,
                resync,
            },
        )
    }

    fn shutdown(&mut self, timeout: Duration) -> bool {
        let Some(tx) = self.tx.take() else {
            return true;
        };
        drop(tx);
        match self.done.recv_timeout(timeout) {
            Ok(()) | Err(mpsc::RecvTimeoutError::Disconnected) => {}
            Err(mpsc::RecvTimeoutError::Timeout) => return false,
        }
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
        true
    }

    pub fn take_restart_request(&self) -> bool {
        self.restart_requested.swap(false, Ordering::Relaxed)
    }
}

fn try_send_sample(tx: &SyncSender<HistorySample>, sample: HistorySample) -> RecordOutcome {
    match tx.try_send(sample) {
        Ok(()) => RecordOutcome::Queued,
        Err(mpsc::TrySendError::Full(_)) => RecordOutcome::Full,
        Err(mpsc::TrySendError::Disconnected(_)) => RecordOutcome::Closed,
    }
}

pub struct HistoryWriterSlot {
    writer: Option<HistoryWriter>,
    failed_at: Option<Instant>,
    log: Option<LogFn>,
    dropped_since_log: u64,
    drop_logged_at: Option<Instant>,
}

impl Default for HistoryWriterSlot {
    fn default() -> Self {
        Self::new()
    }
}

impl HistoryWriterSlot {
    pub const fn new() -> Self {
        Self {
            writer: None,
            failed_at: None,
            log: None,
            dropped_since_log: 0,
            drop_logged_at: None,
        }
    }

    pub fn has_log(&self) -> bool {
        self.log.is_some()
    }

    pub fn set_log(&mut self, log: LogFn) {
        self.log = Some(log);
    }

    pub fn shutdown(&mut self, timeout: Duration) -> bool {
        let Some(mut writer) = self.writer.take() else {
            return true;
        };
        let drained = writer.shutdown(timeout);
        if !drained {
            if let Some(log) = self.log.as_ref() {
                log(
                    "WARN",
                    &format!(
                        "history writer did not drain within {}ms; exiting without waiting",
                        timeout.as_millis()
                    ),
                );
            }
        }
        drained
    }

    pub fn record(
        &mut self,
        ts: i64,
        cpu: f64,
        mem: f64,
        retention_days: u32,
        resync: bool,
    ) -> bool {
        let retry_due = self
            .failed_at
            .is_none_or(|at| at.elapsed() >= SPAWN_RETRY_COOLDOWN);
        if self.writer.is_none() && retry_due {
            let Some(log) = self.log.clone() else {
                return false;
            };
            match HistoryWriter::spawn(log.clone()) {
                Ok(started) => {
                    self.writer = Some(started);
                    self.failed_at = None;
                    self.dropped_since_log = 0;
                    self.drop_logged_at = None;
                    log("INFO", "history writer started");
                }
                Err(e) => {
                    self.failed_at = Some(Instant::now());
                    log(
                        "WARN",
                        &format!(
                            "history writer unavailable: {e}; retrying in {}s",
                            SPAWN_RETRY_COOLDOWN.as_secs()
                        ),
                    );
                    return false;
                }
            }
        }
        let Some(writer) = self.writer.as_ref() else {
            return false;
        };
        match writer.try_record(ts, cpu, mem, retention_days, resync) {
            RecordOutcome::Queued => true,
            RecordOutcome::Full => {
                self.dropped_since_log = self.dropped_since_log.saturating_add(1);
                let now = Instant::now();
                let should_log = self
                    .drop_logged_at
                    .is_none_or(|at| now.duration_since(at) >= DROP_LOG_INTERVAL);
                if should_log {
                    self.drop_logged_at = Some(now);
                    if let Some(log) = self.log.as_ref() {
                        log(
                            "WARN",
                            &format!(
                                "history writer queue is full; dropped {} sample(s) since the last report",
                                self.dropped_since_log
                            ),
                        );
                    }
                    self.dropped_since_log = 0;
                }
                true
            }
            RecordOutcome::Closed => {
                self.writer = None;
                self.failed_at = Some(Instant::now());
                self.drop_logged_at = None;
                if let Some(log) = self.log.as_ref() {
                    log(
                        "WARN",
                        &format!(
                            "history writer stopped; retrying in {}s",
                            SPAWN_RETRY_COOLDOWN.as_secs()
                        ),
                    );
                }
                false
            }
        }
    }

    pub fn take_restart_request(&self) -> bool {
        self.writer
            .as_ref()
            .is_some_and(|writer| writer.take_restart_request())
    }
}

// Corrupt database: move the main file aside first, then its -wal/-shm sidecars, rolling the main
// file back if a sidecar cannot follow so the database never loses uncommitted WAL frames.
fn quarantine_corrupt_db(path: &Path) -> std::io::Result<Option<PathBuf>> {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let base = path.as_os_str();
    let mut backup_os = base.to_os_string();
    backup_os.push(format!(".corrupt-{stamp}-{}", std::process::id()));
    let backup = PathBuf::from(backup_os);

    if !path.exists() {
        return Ok(None);
    }
    fs::rename(path, &backup)?;

    let mut moved: Vec<(PathBuf, PathBuf)> = Vec::new();
    for suffix in ["-wal", "-shm"] {
        let mut src_os = base.to_os_string();
        src_os.push(suffix);
        let src = PathBuf::from(src_os);
        if !src.exists() {
            continue;
        }
        let mut dest_os = backup.as_os_str().to_os_string();
        dest_os.push(suffix);
        let dest = PathBuf::from(dest_os);
        if let Err(error) = fs::rename(&src, &dest) {
            for (from, to) in moved.iter().rev() {
                let _ = fs::rename(from, to);
            }
            let _ = fs::rename(&backup, path);
            return Err(error);
        }
        moved.push((dest, src));
    }
    Ok(Some(backup))
}

fn quarantine_and_log(path: &Path, log: &LogFn, error_logged: &mut bool) -> bool {
    match quarantine_corrupt_db(path) {
        Ok(Some(backup)) => {
            log(
                "WARN",
                &format!(
                    "history store was corrupt; moved to {} and recreating",
                    backup.display()
                ),
            );
            true
        }
        Ok(None) => {
            log(
                "WARN",
                "history store was corrupt; no database file to move",
            );
            true
        }
        Err(e) => {
            if !*error_logged {
                *error_logged = true;
                log(
                    "WARN",
                    &format!("history store is corrupt but could not be moved aside: {e}"),
                );
            }
            false
        }
    }
}

fn log_store_opened(path: &Path, store: &Store, verb: &str, log: &LogFn) {
    let rollup = if store.rollup_ready() {
        "ready"
    } else {
        "unavailable, raw-only fallback"
    };
    log(
        "INFO",
        &format!("history store {verb}: {} (rollup {rollup})", path.display()),
    );
}

fn open_store(path: &Path, log: &LogFn, error_logged: &mut bool) -> Option<Store> {
    match Store::open(path) {
        Ok(opened) => {
            log_store_opened(path, &opened, "opened", log);
            *error_logged = false;
            Some(opened)
        }
        Err(e) if is_corruption_error(&e) => {
            if !quarantine_and_log(path, log, error_logged) {
                return None;
            }
            match Store::open(path) {
                Ok(opened) => {
                    log_store_opened(path, &opened, "recreated", log);
                    *error_logged = false;
                    Some(opened)
                }
                Err(reopen_error) => {
                    if !*error_logged {
                        *error_logged = true;
                        log(
                            "WARN",
                            &format!(
                                "history store failed to open after quarantine: {reopen_error}"
                            ),
                        );
                    }
                    None
                }
            }
        }
        Err(e) => {
            if !*error_logged {
                *error_logged = true;
                log(
                    "WARN",
                    &format!("history store failed to open ({}): {e}", path.display()),
                );
            }
            None
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn note_write_failure(
    operation: &str,
    error: &anyhow::Error,
    write_failures: &mut u32,
    write_error_logged: &mut bool,
    drop_store: &mut bool,
    quarantine_next: &mut bool,
    log: &LogFn,
) {
    *write_failures = write_failures.saturating_add(1);
    if !*write_error_logged {
        *write_error_logged = true;
        log("WARN", &format!("history {operation} failed: {error}"));
    }
    if is_corruption_error(error) {
        *quarantine_next = true;
        *drop_store = true;
    } else if *write_failures >= WRITE_FAILURE_LIMIT {
        *drop_store = true;
        log(
            "WARN",
            &format!("history store dropped after repeated {operation} failures; reopening"),
        );
    }
}

fn run(
    rx: Receiver<HistorySample>,
    log: LogFn,
    path: PathBuf,
    done: SyncSender<()>,
    restart_requested: Arc<AtomicBool>,
) {
    let mut store: Option<Store> = None;
    let mut tick: u32 = 0;
    let mut write_failures: u32 = 0;
    let mut write_error_logged = false;
    let mut open_error_logged = false;
    let mut retry_at: Option<Instant> = None;
    let mut quarantine_next = false;
    let mut last_accepted_ts: Option<i64> = None;
    let mut clock_skew_logged = false;
    let mut skew_streak: u32 = 0;

    for msg in rx {
        let forward_jump = last_accepted_ts
            .is_some_and(|last| msg.ts > last.saturating_add(MAX_FORWARD_SAMPLE_GAP_SECS));
        if forward_jump && !msg.resync {
            if !clock_skew_logged {
                clock_skew_logged = true;
                log(
                    "WARN",
                    &format!(
                        "history sample skipped: wall clock {} is more than {}s ahead; history pauses until the clock returns",
                        msg.ts, MAX_FORWARD_SAMPLE_GAP_SECS
                    ),
                );
            }
            skew_streak = skew_streak.saturating_add(1);
            if skew_streak >= SKEW_RESTART_STREAK
                && (skew_streak - SKEW_RESTART_STREAK).is_multiple_of(SKEW_RESTART_RETRY)
            {
                restart_requested.store(true, Ordering::Relaxed);
                log(
                    "WARN",
                    &format!(
                        "history paused for {skew_streak} sample(s); requesting an indicator restart to re-anchor the clock guard"
                    ),
                );
            }
            continue;
        }
        if forward_jump {
            // A wake event explains the jump: measure from the new wall clock instead of pausing.
            if let Some(last) = last_accepted_ts.take() {
                log(
                    "INFO",
                    &format!(
                        "history re-anchored after a system wake; wall clock is {}s past the last sample",
                        msg.ts.saturating_sub(last)
                    ),
                );
            }
        }
        clock_skew_logged = false;
        skew_streak = 0;
        // Keep the high-water mark: a backward clock step must not turn its later correction into
        // a forward jump that pauses history for the rest of the process.
        last_accepted_ts = Some(last_accepted_ts.map_or(msg.ts, |last| last.max(msg.ts)));
        tick = tick.wrapping_add(1);

        let now = Instant::now();
        if store.is_none() && retry_at.is_none_or(|at| now >= at) {
            let mut can_open = true;
            if quarantine_next {
                can_open = quarantine_and_log(&path, &log, &mut open_error_logged);
                quarantine_next = false;
            }
            if can_open {
                store = open_store(&path, &log, &mut open_error_logged);
                if store.is_some() {
                    write_failures = 0;
                    write_error_logged = false;
                    retry_at = None;
                }
            }
            if store.is_none() {
                retry_at = Some(Instant::now() + OPEN_RETRY_COOLDOWN);
            }
        }

        let Some(store_ref) = store.as_ref() else {
            continue;
        };
        let mut drop_store = false;

        match store_ref.insert(msg.ts, msg.cpu, msg.mem) {
            Ok(()) => {
                write_failures = 0;
                write_error_logged = false;
            }
            Err(e) => note_write_failure(
                "insert",
                &e,
                &mut write_failures,
                &mut write_error_logged,
                &mut drop_store,
                &mut quarantine_next,
                &log,
            ),
        }

        if tick.is_multiple_of(300) {
            match store_ref.prune(msg.ts, msg.retention_days) {
                Ok(report) => {
                    write_failures = 0;
                    write_error_logged = false;
                    if let Some((now, newest)) = report.clock_skew {
                        log(
                            "WARN",
                            &format!(
                                "history prune skipped: clock {now} is more than {RAW_RETENTION_SECS}s past the newest stored sample {newest}"
                            ),
                        );
                    }
                }
                Err(e) => note_write_failure(
                    "prune",
                    &e,
                    &mut write_failures,
                    &mut write_error_logged,
                    &mut drop_store,
                    &mut quarantine_next,
                    &log,
                ),
            }
        }

        if drop_store {
            store = None;
            write_failures = 0;
            retry_at = Some(Instant::now() + OPEN_RETRY_COOLDOWN);
            if quarantine_next {
                // Corruption recovers at once; the generic cooldown would drop every sample until it expires.
                quarantine_next = false;
                if quarantine_and_log(&path, &log, &mut open_error_logged) {
                    store = open_store(&path, &log, &mut open_error_logged);
                    if store.is_some() {
                        write_error_logged = false;
                        retry_at = None;
                    }
                }
            }
        }
    }
    let _ = done.send(());
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    impl HistoryWriter {
        fn record(&self, ts: i64, cpu: f64, mem: f64, retention_days: u32, resync: bool) -> bool {
            !matches!(
                self.try_record(ts, cpu, mem, retention_days, resync),
                RecordOutcome::Closed
            )
        }
    }

    fn temp_history_path(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        std::env::temp_dir().join(format!(
            "sysvitals-history-{tag}-{}-{nanos}",
            std::process::id()
        ))
    }

    fn capture_log() -> (LogFn, Arc<std::sync::Mutex<Vec<String>>>) {
        let logs: Arc<std::sync::Mutex<Vec<String>>> = Arc::new(std::sync::Mutex::new(Vec::new()));
        let sink = logs.clone();
        let log: LogFn = Arc::new(move |level: &str, message: &str| {
            sink.lock().unwrap().push(format!("{level} {message}"));
        });
        (log, logs)
    }

    #[test]
    fn queue_pressure_is_distinct_from_a_stopped_writer() {
        let (tx, rx) = mpsc::sync_channel(1);
        let sample = HistorySample {
            ts: 1,
            cpu: 1.0,
            mem: 2.0,
            retention_days: 30,
            resync: false,
        };
        assert!(matches!(
            try_send_sample(&tx, sample),
            RecordOutcome::Queued
        ));
        assert!(matches!(try_send_sample(&tx, sample), RecordOutcome::Full));
        drop(rx);
        assert!(matches!(
            try_send_sample(&tx, sample),
            RecordOutcome::Closed
        ));
    }

    #[test]
    fn a_full_queue_keeps_the_writer_alive_and_reports_once() {
        let (tx, _rx) = mpsc::sync_channel(1);
        tx.try_send(HistorySample {
            ts: 1,
            cpu: 1.0,
            mem: 2.0,
            retention_days: 30,
            resync: false,
        })
        .unwrap();
        let (log, logs) = capture_log();
        let (_done_tx, done) = mpsc::sync_channel(1);
        let mut slot = HistoryWriterSlot {
            writer: Some(HistoryWriter {
                tx: Some(tx),
                done,
                handle: None,
                restart_requested: Arc::new(AtomicBool::new(false)),
            }),
            failed_at: None,
            log: Some(log),
            dropped_since_log: 0,
            drop_logged_at: None,
        };

        assert!(slot.record(2, 3.0, 4.0, 30, false));
        assert!(
            slot.writer.is_some(),
            "a full queue must not drop the connection"
        );
        assert!(slot.record(3, 5.0, 6.0, 30, false));
        let messages = logs.lock().unwrap();
        assert_eq!(messages.len(), 1, "drop reports are rate-limited");
        assert!(messages[0].contains("queue is full"));
    }

    #[test]
    fn a_blocked_sidecar_rolls_the_main_file_back() {
        let dir = temp_history_path("helper-rollback");
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("history.db");
        let wal = PathBuf::from(format!("{}-wal", path.display()));
        fs::write(&path, b"not a database").unwrap();
        fs::write(&wal, b"wal").unwrap();
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let mut blocked = Vec::new();
        for offset in 0..3 {
            let dest = dir.join(format!(
                "history.db.corrupt-{}-{}-wal",
                stamp + offset,
                std::process::id()
            ));
            fs::create_dir_all(&dest).unwrap();
            fs::write(dest.join("occupied"), b"x").unwrap();
            blocked.push(dest);
        }

        assert!(
            quarantine_corrupt_db(&path).is_err(),
            "an unmovable sidecar must fail the quarantine"
        );
        assert!(path.exists(), "the main file must be rolled back");
        assert!(wal.exists(), "the WAL must stay attached to its database");

        for dest in blocked {
            fs::remove_file(dest.join("occupied")).unwrap();
            fs::remove_dir(dest).unwrap();
        }
        fs::remove_file(&wal).unwrap();
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_slot_stores_its_log_once_and_refuses_to_record_without_one() {
        let mut slot = HistoryWriterSlot::new();
        assert!(!slot.has_log());
        assert!(
            !slot.record(1_700_000_000, 1.0, 2.0, 30, false),
            "without a stored log there is no writer thread to start"
        );
        let (log, _) = capture_log();
        slot.set_log(log);
        assert!(slot.has_log());
    }

    #[test]
    fn a_forward_clock_jump_is_skipped_before_it_reaches_the_store() {
        let dir = temp_history_path("skew");
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("history.db");
        let (log_for_test, logs) = capture_log();
        let mut writer =
            HistoryWriter::spawn_at_with_capacity(log_for_test, path.clone(), 1_000).unwrap();
        let base = 1_700_000_040i64;
        let jumped = base + 400 * 86_400;
        assert!(writer.record(base, 10.0, 20.0, 30, false));
        assert!(
            writer.record(jumped, 11.0, 21.0, 30, false),
            "the sample is accepted into the channel and rejected by the worker"
        );
        assert!(
            writer.record(base + 2, 12.0, 22.0, 30, false),
            "a normal sample after the rejected jump must resume history"
        );

        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let skipped = logs
                .lock()
                .unwrap()
                .iter()
                .filter(|line| line.contains("history sample skipped"))
                .count();
            if skipped == 1 {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "the forward jump was not logged; logs={logs:?}"
            );
            std::thread::sleep(Duration::from_millis(20));
        }

        assert!(writer.shutdown(Duration::from_secs(5)));
        let logged = logs.lock().unwrap();
        assert!(
            !logged
                .iter()
                .any(|line| line.contains("dropped after repeated")),
            "a skew skip must not feed the write-failure strikes: {logged:?}"
        );
        assert!(
            !logged.iter().any(|line| line.contains("prune failed")),
            "a skew skip is not a prune error: {logged:?}"
        );
        drop(logged);

        let reader = Store::open_read_only(&path).unwrap();
        let buckets = reader.buckets_offset(base - 60, base + 60, 60, 0).unwrap();
        assert_eq!(
            buckets.len(),
            1,
            "the jumped clock must not delete or store history"
        );
        assert!(
            (buckets[0].cpu - 11.0).abs() < 1e-9,
            "only the pre- and post-jump normal samples belong to the minute"
        );

        drop(reader);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_wake_resync_accepts_the_forward_jump_and_re_anchors() {
        let dir = temp_history_path("wake-resync");
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("history.db");
        let (log_for_test, logs) = capture_log();
        let mut writer =
            HistoryWriter::spawn_at_with_capacity(log_for_test, path.clone(), 1_000).unwrap();
        let base = 1_700_000_040i64;
        let jumped = base + 2 * 86_400;
        assert!(writer.record(base, 10.0, 20.0, 30, false));
        assert!(writer.record(jumped, 11.0, 21.0, 30, true));
        assert!(writer.record(jumped + 2, 12.0, 22.0, 30, false));
        assert!(writer.shutdown(Duration::from_secs(5)));

        let logged = logs.lock().unwrap();
        assert!(
            logged
                .iter()
                .any(|line| line.contains("history re-anchored after a system wake")),
            "the wake event must be logged; logs={logged:?}"
        );
        assert!(
            !logged
                .iter()
                .any(|line| line.contains("history sample skipped")),
            "a wake resync must not trip the forward-jump guard: {logged:?}"
        );
        drop(logged);

        let reader = Store::open_read_only(&path).unwrap();
        let buckets = reader
            .buckets_offset(jumped - 60, jumped + 60, 60, 0)
            .unwrap();
        assert_eq!(buckets.len(), 1, "the post-wake samples must be stored");
        assert!((buckets[0].cpu - 11.5).abs() < 1e-9);

        drop(reader);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn repeated_rejections_request_a_restart_until_a_normal_sample_arrives() {
        let dir = temp_history_path("restart-request");
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("history.db");
        let (log_for_test, logs) = capture_log();
        let mut writer =
            HistoryWriter::spawn_at_with_capacity(log_for_test, path.clone(), 1_000).unwrap();
        let base = 1_700_000_040i64;
        assert!(writer.record(base, 10.0, 20.0, 30, false));
        for offset in 0..3u32 {
            assert!(writer.record(
                base + (400 + i64::from(offset)) * 86_400,
                11.0,
                21.0,
                30,
                false
            ));
        }

        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let requested = logs
                .lock()
                .unwrap()
                .iter()
                .any(|line| line.contains("requesting an indicator restart"));
            if requested {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "the restart request was not logged in time"
            );
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(writer.take_restart_request());
        assert!(
            !writer.take_restart_request(),
            "the restart request is consumed once"
        );

        assert!(writer.record(base + 2, 12.0, 22.0, 30, false));
        assert!(writer.shutdown(Duration::from_secs(5)));
        assert!(
            !writer.take_restart_request(),
            "an accepted sample must reset the rejection streak"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_backward_clock_step_does_not_pause_its_later_correction() {
        let dir = temp_history_path("backward-skew");
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("history.db");
        let (log_for_test, logs) = capture_log();
        let mut writer =
            HistoryWriter::spawn_at_with_capacity(log_for_test, path.clone(), 1_000).unwrap();
        let base = 1_700_000_040i64;
        assert!(writer.record(base, 10.0, 20.0, 30, false));
        assert!(writer.record(base - 400 * 86_400, 5.0, 10.0, 30, false));
        assert!(writer.record(base + 2, 12.0, 22.0, 30, false));
        assert!(writer.shutdown(Duration::from_secs(5)));
        assert!(
            !logs
                .lock()
                .unwrap()
                .iter()
                .any(|line| line.contains("history sample skipped")),
            "a backward step and its correction are not a forward jump"
        );
        let reader = Store::open_read_only(&path).unwrap();
        let buckets = reader.buckets_offset(base - 60, base + 60, 60, 0).unwrap();
        assert_eq!(buckets.len(), 1);
        assert!((buckets[0].cpu - 11.0).abs() < 1e-9);
        drop(reader);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn shutdown_drains_queued_samples_before_the_worker_exits() {
        let dir = temp_history_path("shutdown-drain");
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("history.db");
        let (log_for_test, logs) = capture_log();
        let mut writer =
            HistoryWriter::spawn_at_with_capacity(log_for_test, path.clone(), 1_000).unwrap();
        let base = 1_700_000_040i64;
        for offset in 0..100i64 {
            assert!(writer.record(base + offset, 10.0, 20.0, 30, false));
        }
        assert!(
            writer.shutdown(Duration::from_secs(5)),
            "shutdown must wait for the queued samples"
        );
        let reader = Store::open_read_only(&path).unwrap();
        let buckets = reader.buckets_offset(base, base + 99, 1, 0).unwrap();
        assert_eq!(buckets.len(), 100, "every queued sample must be persisted");
        assert!(
            !logs
                .lock()
                .unwrap()
                .iter()
                .any(|line| line.contains("did not drain")),
            "a normal shutdown must not report a timeout"
        );
        drop(reader);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn quarantine_helper_moves_the_database_then_reports_nothing_to_move() {
        let dir = temp_history_path("helper-move");
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("history.db");
        fs::write(&path, b"not a database").unwrap();
        let (log, logs) = capture_log();
        let mut error_logged = false;

        assert!(quarantine_and_log(&path, &log, &mut error_logged));
        assert!(!path.exists());
        assert!(quarantine_and_log(&path, &log, &mut error_logged));

        let logged = logs.lock().unwrap();
        assert_eq!(logged.len(), 2);
        assert!(logged[0].contains("moved to"));
        assert!(logged[1].contains("no database file to move"));
        assert!(!error_logged);
        drop(logged);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_blocked_quarantine_logs_once_and_keeps_the_original() {
        let dir = temp_history_path("helper-blocked");
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("history.db");
        fs::write(&path, b"not a database").unwrap();
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        for offset in 0..3 {
            let blocked = dir.join(format!(
                "history.db.corrupt-{}-{}",
                stamp + offset,
                std::process::id()
            ));
            fs::create_dir_all(&blocked).unwrap();
            fs::write(blocked.join("occupied"), b"x").unwrap();
        }
        let (log, logs) = capture_log();
        let mut error_logged = false;

        assert!(!quarantine_and_log(&path, &log, &mut error_logged));
        assert!(!quarantine_and_log(&path, &log, &mut error_logged));
        assert!(path.exists(), "an unmovable database must stay in place");

        let logged = logs.lock().unwrap();
        assert_eq!(logged.len(), 1, "a blocked move is logged once");
        assert!(logged[0].contains("could not be moved aside"));
        assert!(error_logged);
        drop(logged);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn corrupt_database_is_moved_with_its_sidecars() {
        let path = temp_history_path("quarantine");
        let wal = PathBuf::from(format!("{}-wal", path.display()));
        let shm = PathBuf::from(format!("{}-shm", path.display()));
        fs::write(&path, b"not a database").unwrap();
        fs::write(&wal, b"wal").unwrap();
        fs::write(&shm, b"shm").unwrap();

        let backup = quarantine_corrupt_db(&path).unwrap().expect("backup path");
        assert!(!path.exists());
        assert!(!wal.exists());
        assert!(!shm.exists());
        assert!(backup.exists());
        assert!(PathBuf::from(format!("{}-wal", backup.display())).exists());
        assert!(PathBuf::from(format!("{}-shm", backup.display())).exists());

        fs::remove_file(&backup).unwrap();
        fs::remove_file(format!("{}-wal", backup.display())).unwrap();
        fs::remove_file(format!("{}-shm", backup.display())).unwrap();
    }

    #[test]
    fn missing_database_reports_no_backup() {
        let path = temp_history_path("missing");
        assert!(quarantine_corrupt_db(&path).unwrap().is_none());
    }

    #[test]
    fn garbage_database_is_classified_as_corruption() {
        let path = temp_history_path("garbage");
        fs::write(&path, b"this is not a sqlite database").unwrap();
        let error = match Store::open(&path) {
            Ok(_) => panic!("garbage file unexpectedly opened as a database"),
            Err(error) => error,
        };
        assert!(
            is_corruption_error(&error),
            "expected a corruption error, got {error}"
        );
        fs::remove_file(&path).unwrap();
    }

    #[test]
    fn worker_quarantines_a_corrupt_database_and_recreates_it() {
        let dir = temp_history_path("worker-quarantine");
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("history.db");
        fs::write(&path, b"not a database").unwrap();
        let (log_for_test, logs) = capture_log();

        let mut writer = HistoryWriter::spawn_at(log_for_test, path.clone()).unwrap();
        assert!(writer.record(1_700_000_000, 10.0, 20.0, 30, false));

        let deadline = Instant::now() + Duration::from_secs(5);
        let backup_seen = loop {
            let backup = fs::read_dir(&dir).ok().and_then(|entries| {
                entries.flatten().map(|entry| entry.path()).find(|entry| {
                    entry
                        .file_name()
                        .is_some_and(|name| name.to_string_lossy().contains(".corrupt-"))
                })
            });
            if backup.is_some() && path.exists() {
                break backup;
            }
            assert!(
                Instant::now() < deadline,
                "worker did not quarantine and recreate the database; logs={logs:?}"
            );
            std::thread::sleep(Duration::from_millis(20));
        };
        assert!(backup_seen.is_some());
        // The writer creates the file before SQLite writes the schema, so a
        // reader that arrives in between legitimately sees an empty database.
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            if Store::open_read_only(&path).is_ok() {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "recreated database never became readable; logs={logs:?}"
            );
            std::thread::sleep(Duration::from_millis(20));
        }

        assert!(writer.shutdown(Duration::from_secs(5)));
        let _ = fs::remove_dir_all(&dir);
    }
}
