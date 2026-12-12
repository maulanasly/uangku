use std::path::PathBuf;

use uangku_api::{backup, db};
use uuid::Uuid;

struct TempDir(PathBuf);

impl TempDir {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!("uangku-backup-test-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn snapshot_files(dir: &std::path::Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
        .unwrap()
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("uangku-") && n.ends_with(".sqlite"))
        })
        .collect();
    files.sort();
    files
}

#[tokio::test]
async fn backup_produces_a_readable_snapshot() {
    let dir = TempDir::new();
    let database_url = format!("sqlite://{}/live.sqlite", dir.0.display());

    let pool = db::connect(&database_url, 1).await.unwrap();
    sqlx::query("INSERT INTO users (id, email, password_hash, created_at) VALUES (?, ?, ?, ?)")
        .bind("u1")
        .bind("backup@example.com")
        .bind("hash")
        .bind("2026-12-03T00:00:00Z")
        .execute(&pool)
        .await
        .unwrap();
    pool.close().await;

    let snapshot = backup::create(&database_url, &dir.0, 7).await.unwrap();
    assert!(snapshot.exists());

    let restored_url = format!("sqlite://{}", snapshot.display());
    let restored = db::connect(&restored_url, 1).await.unwrap();
    let email: String = sqlx::query_scalar("SELECT email FROM users WHERE id = 'u1'")
        .fetch_one(&restored)
        .await
        .unwrap();
    let users: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM users")
        .fetch_one(&restored)
        .await
        .unwrap();
    restored.close().await;

    assert_eq!(email, "backup@example.com");
    assert_eq!(users, 1);
}

#[tokio::test]
async fn backup_retention_keeps_the_newest_snapshots() {
    let dir = TempDir::new();
    let database_url = format!("sqlite://{}/live.sqlite", dir.0.display());
    let pool = db::connect(&database_url, 1).await.unwrap();
    pool.close().await;

    for _ in 0..4 {
        backup::create(&database_url, &dir.0, 2).await.unwrap();
        // Timestamps are second-granular; make the next file sort later.
        tokio::time::sleep(std::time::Duration::from_millis(1100)).await;
    }

    let files = snapshot_files(&dir.0);
    assert_eq!(files.len(), 2, "keeps only the newest snapshots: {files:?}");
}

#[tokio::test]
async fn backup_fails_when_the_database_does_not_exist() {
    let dir = TempDir::new();
    let database_url = format!("sqlite://{}/missing.sqlite?mode=ro", dir.0.display());
    assert!(backup::create(&database_url, &dir.0, 2).await.is_err());
}
