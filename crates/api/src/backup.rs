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
