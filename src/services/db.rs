//! Dedicated single-thread FIFO OS-thread bridge for `readwise_core::Db`.
//!
//! `readwise_core::Db` owns an internal Tokio runtime (`rt.block_on`), so invoking it inside
//! `tokio::task::spawn_blocking` would panic with a nested-runtime error, and spawning
//! ad-hoc OS threads per call can reorder rapid writes or contend on SQLite locks.
//! Running all DB jobs in strict FIFO order on one dedicated OS worker thread keeps NSH's
//! engine thread 100% responsive, panic-free, and race-free.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock, mpsc};
#[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
use std::sync::LazyLock;

use readwise_core::Db;
#[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
use readwise_core::local_ai::LocalAiManager;

type DbJob = Box<dyn FnOnce(&Db) + Send + 'static>;

struct DbHandle {
    db: Arc<Db>,
    tx: Mutex<mpsc::Sender<DbJob>>,
}

static GLOBAL_DB: OnceLock<DbHandle> = OnceLock::new();

#[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
pub static LOCAL_AI_MANAGER: LazyLock<Mutex<LocalAiManager>> =
    LazyLock::new(|| Mutex::new(LocalAiManager::default()));

/// Initialize (or reuse) the process-global `readwise_core::Db` and its FIFO worker thread.
pub async fn open_db(data_dir: Option<PathBuf>) -> Result<Arc<Db>, String> {
    if let Some(handle) = GLOBAL_DB.get() {
        return Ok(handle.db.clone());
    }
    let (init_tx, init_rx) = tokio::sync::oneshot::channel();
    let (job_tx, job_rx) = mpsc::channel::<DbJob>();

    std::thread::Builder::new()
        .name("readwise-db-worker".into())
        .spawn(move || {
            let env_dir = std::env::var_os("READWISE_DATA_DIR")
                .filter(|v| !v.is_empty())
                .map(PathBuf::from);
            let opened = match data_dir.or(env_dir) {
                Some(dir) => Db::open_in(dir),
                None => Db::open(),
            }
            .map(Arc::new);

            match opened {
                Ok(db) => {
                    let _ = init_tx.send(Ok(db.clone()));
                    // Process all DB jobs sequentially in strict FIFO order.
                    while let Ok(job) = job_rx.recv() {
                        job(&db);
                    }
                }
                Err(err) => {
                    let _ = init_tx.send(Err(err));
                }
            }
        })
        .map_err(|e| format!("failed to spawn db worker thread: {e}"))?;

    let db = init_rx
        .await
        .map_err(|_| "db worker thread terminated unexpectedly".to_string())??;
    let _ = GLOBAL_DB.set(DbHandle {
        db: db.clone(),
        tx: Mutex::new(job_tx),
    });
    Ok(GLOBAL_DB.get().map(|h| h.db.clone()).unwrap_or(db))
}

/// Run a synchronous closure against the shared `Db` on the FIFO DB worker thread.
pub async fn run_db<T, F>(f: F) -> Result<T, String>
where
    T: Send + 'static,
    F: FnOnce(&Db) -> Result<T, String> + Send + 'static,
{
    let handle = GLOBAL_DB
        .get()
        .ok_or_else(|| "数据库尚未就绪".to_string())?;
    let (tx, rx) = tokio::sync::oneshot::channel();
    {
        let sender = handle
            .tx
            .lock()
            .map_err(|_| "数据库通道锁异常".to_string())?;
        sender
            .send(Box::new(move |db| {
                let _ = tx.send(f(db));
            }))
            .map_err(|_| "数据库工作线程已停止".to_string())?;
    }
    rx.await
        .map_err(|_| "数据库工作线程意外中止".to_string())?
}

/// Fire-and-forget synchronous `Db` call queued in FIFO order on the DB worker thread.
pub fn fire_db<F>(f: F)
where
    F: FnOnce(&Db) + Send + 'static,
{
    let Some(handle) = GLOBAL_DB.get() else {
        return;
    };
    if let Ok(sender) = handle.tx.lock() {
        let _ = sender.send(Box::new(f));
    }
}

/// Run an arbitrary non-DB CPU/IO task on a clean OS thread (never nested inside Tokio).
pub async fn run_off_thread<T, F>(f: F) -> Result<T, String>
where
    T: Send + 'static,
    F: FnOnce() -> T + Send + 'static,
{
    let (tx, rx) = tokio::sync::oneshot::channel();
    std::thread::spawn(move || {
        let _ = tx.send(f());
    });
    rx.await
        .map_err(|_| "后台工作线程意外中止".to_string())
}

pub fn get_db_sync() -> Option<Arc<Db>> {
    GLOBAL_DB.get().map(|h| h.db.clone())
}
