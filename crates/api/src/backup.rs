use std::{
    path::{Path, PathBuf},
    str::FromStr,
    time::Duration,
};

use chrono::Utc;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use uuid::Uuid;

/// Writes a consistent snapshot of the database into `dir` and prunes older ones.
///
/// `VACUUM INTO` is the supported way to copy a live SQLite database: it takes a
/// read lock, writes a defragmented single-file copy, and is safe while the API
/// keeps serving (WAL mode included).
pub async fn create(database_url: &str, dir: &Path, keep: usize) -> anyhow::Result<PathBuf> {
    let database_path = database_url
        .trim_start_matches("sqlite://")
        .trim_start_matches("sqlite:")
        .split('?')
        .next()
        .unwrap_or_default();
    if !database_path.is_empty()
        && !database_path.contains(":memory:")
        && !Path::new(database_path).exists()
    {
        anyhow::bail!("database not found at {database_path}; nothing to back up");
    }

    std::fs::create_dir_all(dir)?;

    let stamp = Utc::now().format("%Y%m%dT%H%M%SZ");
    let suffix = &Uuid::new_v4().simple().to_string()[..8];
    let target = dir.join(format!("uangku-{stamp}-{suffix}.sqlite"));

    if target.exists() {
        anyhow::bail!("backup target already exists: {}", target.display());
    }

    let options =
        SqliteConnectOptions::from_str(database_url)?.busy_timeout(Duration::from_secs(10));
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(options)
        .await?;

    let result = sqlx::query("VACUUM INTO ?")
        .bind(target.to_string_lossy().to_string())
        .execute(&pool)
        .await;
    pool.close().await;
    result?;

    prune(dir, keep)?;
    Ok(target)
}

/// Keeps the newest `keep` snapshots. Names start with a UTC timestamp, so a
/// lexicographic sort is chronological.
fn prune(dir: &Path, keep: usize) -> anyhow::Result<()> {
    if keep == 0 {
        return Ok(());
    }
    let mut snapshots: Vec<PathBuf> = std::fs::read_dir(dir)?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with("uangku-") && name.ends_with(".sqlite"))
        })
        .collect();

    snapshots.sort();
    let excess = snapshots.len().saturating_sub(keep);
    for path in snapshots.into_iter().take(excess) {
        std::fs::remove_file(&path)?;
        tracing::info!(path = %path.display(), "pruned old backup");
    }
    Ok(())
}

/// Copies receipt photos into `<dir>/scans`, only the ones not there yet. Photos never
/// change once written, and none are removed, so a deleted original stays recoverable.
pub fn copy_photos(from: &Path, dir: &Path) -> anyhow::Result<usize> {
    if !from.exists() {
        return Ok(0);
    }
    copy_new(from, &dir.join("scans"))
}

fn copy_new(from: &Path, to: &Path) -> anyhow::Result<usize> {
    std::fs::create_dir_all(to)?;
    let mut copied = 0;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let name = entry.file_name();
        // Half-written uploads and copies start with a dot.
        if name.to_string_lossy().starts_with('.') {
            continue;
        }
        let target = to.join(&name);
        if entry.file_type()?.is_dir() {
            copied += copy_new(&entry.path(), &target)?;
        } else if entry.file_type()?.is_file() && !target.exists() {
            let partial = to.join(format!(".{}.part", Uuid::new_v4().simple()));
            std::fs::copy(entry.path(), &partial)?;
            std::fs::rename(&partial, &target)?;
            copied += 1;
        }
    }
    Ok(copied)
}

#[derive(Debug)]
pub struct Verified {
    pub accounts: i64,
    pub transactions: i64,
    pub newest: Option<String>,
    /// Photos the snapshot refers to that are not in the `scans` folder beside it.
    pub missing_photos: usize,
}

/// Proves a snapshot can be restored: opens it read-only, checks it end to end, and
/// counts what is inside.
pub async fn verify(snapshot: &Path) -> anyhow::Result<Verified> {
    let options = SqliteConnectOptions::new()
        .filename(snapshot)
        .read_only(true);
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(options)
        .await?;
    let health: String = sqlx::query_scalar("PRAGMA integrity_check")
        .fetch_one(&pool)
        .await?;
    if health != "ok" {
        anyhow::bail!("the snapshot is damaged: {health}");
    }
    let broken: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM pragma_foreign_key_check")
        .fetch_one(&pool)
        .await?;
    if broken > 0 {
        anyhow::bail!("the snapshot has {broken} records that refer to missing ones");
    }
    let keys: Vec<String> = sqlx::query_scalar("SELECT image_key FROM receipt_scans")
        .fetch_all(&pool)
        .await?;
    let photos = snapshot.parent().unwrap_or(Path::new(".")).join("scans");
    let verified = Verified {
        accounts: sqlx::query_scalar("SELECT COUNT(*) FROM users")
            .fetch_one(&pool)
            .await?,
        transactions: sqlx::query_scalar("SELECT COUNT(*) FROM transactions")
            .fetch_one(&pool)
            .await?,
        newest: sqlx::query_scalar("SELECT MAX(date) FROM transactions")
            .fetch_one(&pool)
            .await?,
        missing_photos: keys.iter().filter(|k| !photos.join(k).exists()).count(),
    };
    pool.close().await;
    Ok(verified)
}
