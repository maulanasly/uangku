//! Receipt scan capture for training data.
//!
//! When enabled for an account, each receipt parse keeps the image, the local OCR
//! engine's lines and boxes, and the draft shown to the user. Saving the scanned
//! transaction links it to the scan; the saved transaction is the label. Nothing is
//! captured for accounts outside `UANGKU_SCAN_CAPTURE_EMAILS`.
//!
//! Images live outside the database under `UANGKU_SCAN_CAPTURE_DIR`, addressed by a
//! relative key (`<user>/<yyyy-mm>/<scan>.<ext>`), so the store can later move to
//! object storage without changing the rows.

use std::{
    collections::HashSet,
    env, fs,
    io::Write,
    path::{Path, PathBuf},
};

use chrono::{SecondsFormat, Utc};
use serde::Serialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sqlx::{FromRow, SqliteConnection, SqlitePool};
use uuid::Uuid;

use crate::{auth::AuthUser, ocr::OcrOutcome};

/// Filesystem image store. Keys are relative paths; the root is never exposed.
#[derive(Debug, Clone)]
pub struct ImageStore {
    root: PathBuf,
}

impl ImageStore {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    fn path(&self, key: &str) -> anyhow::Result<PathBuf> {
        // Keys are generated here, but refuse anything that could escape the root.
        let relative = Path::new(key);
        if relative.is_absolute()
            || relative
                .components()
                .any(|c| !matches!(c, std::path::Component::Normal(_)))
        {
            anyhow::bail!("invalid image key '{key}'");
        }
        Ok(self.root.join(relative))
    }

    /// Writes atomically: a temp file in the same directory, then a rename.
    pub fn put(&self, key: &str, bytes: &[u8]) -> anyhow::Result<()> {
        let path = self.path(key)?;
        let parent = path
            .parent()
            .ok_or_else(|| anyhow::anyhow!("image key has no parent"))?;
        fs::create_dir_all(parent)?;
        let temp = parent.join(format!(".{}.tmp", Uuid::new_v4().simple()));
        let mut file = fs::File::create(&temp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        fs::rename(&temp, &path)?;
        Ok(())
    }

    pub fn get(&self, key: &str) -> anyhow::Result<Vec<u8>> {
        Ok(fs::read(self.path(key)?)?)
    }
}

#[derive(Debug, Clone)]
pub struct ScanCapture {
    store: ImageStore,
    emails: HashSet<String>,
}

impl ScanCapture {
    pub fn new<I, S>(root: impl Into<PathBuf>, emails: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        Self {
            store: ImageStore::new(root),
            emails: emails
                .into_iter()
                .map(|e| e.as_ref().trim().to_lowercase())
                .filter(|e| !e.is_empty())
                .collect(),
        }
    }

    /// Enabled only when both the directory and at least one email are set.
    pub fn from_env() -> Option<Self> {
        let dir = env::var("UANGKU_SCAN_CAPTURE_DIR")
            .ok()
            .filter(|v| !v.trim().is_empty())?;
        let emails = env::var("UANGKU_SCAN_CAPTURE_EMAILS").unwrap_or_default();
        let capture = Self::new(dir, emails.split(','));
        (!capture.emails.is_empty()).then_some(capture)
    }

    pub fn enabled_for(&self, user: &AuthUser) -> bool {
        self.emails.contains(&user.email.to_lowercase())
    }

    pub fn store(&self) -> &ImageStore {
        &self.store
    }

    /// Stores the image and the parse; returns the scan id.
    pub async fn record(
        &self,
        pool: &SqlitePool,
        user: &AuthUser,
        bytes: Vec<u8>,
        mime: &str,
        outcome: &OcrOutcome,
    ) -> anyhow::Result<String> {
        let id = Uuid::new_v4().to_string();
        let now = Utc::now();
        let extension = match mime {
            "image/png" => "png",
            "image/webp" => "webp",
            _ => "jpg",
        };
        let key = format!("{}/{}/{id}.{extension}", user.id, now.format("%Y-%m"));
        let sha256 = hex::encode(Sha256::digest(&bytes));

        let store = self.store.clone();
        let put_key = key.clone();
        tokio::task::spawn_blocking(move || store.put(&put_key, &bytes)).await??;

        let ocr_json = outcome
            .local_ocr
            .as_ref()
            .map(serde_json::to_string)
            .transpose()?;
        sqlx::query(
            "INSERT INTO receipt_scans \
             (user_id, id, created_at, image_key, image_mime, image_sha256, provider, \
              ocr_json, parsed_json) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(&user.id)
        .bind(&id)
        .bind(now.to_rfc3339_opts(SecondsFormat::Millis, true))
        .bind(&key)
        .bind(mime)
        .bind(&sha256)
        .bind(outcome.provider)
        .bind(ocr_json)
        .bind(serde_json::to_string(&outcome.receipt)?)
        .execute(pool)
        .await?;
        Ok(id)
    }
}

/// Links a scan to the transaction saved from it. Returns false when the scan does
/// not exist for this user or is already linked; saving the transaction still wins.
pub async fn link(
    conn: &mut SqliteConnection,
    user_id: &str,
    scan_id: &str,
    transaction_id: &str,
    verified: bool,
) -> sqlx::Result<bool> {
    let result = sqlx::query(
        "UPDATE receipt_scans SET transaction_id = ?, verified = ?, linked_at = ? \
         WHERE user_id = ? AND id = ? AND transaction_id IS NULL",
    )
    .bind(transaction_id)
    .bind(verified)
    .bind(Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true))
    .bind(user_id)
    .bind(scan_id)
    .execute(conn)
    .await?;
    Ok(result.rows_affected() == 1)
}

#[derive(FromRow)]
struct ScanRow {
    user_id: String,
    id: String,
    created_at: String,
    image_key: String,
    image_mime: String,
    image_sha256: String,
    provider: String,
    ocr_json: Option<String>,
    parsed_json: String,
    transaction_id: Option<String>,
    verified: bool,
}

#[derive(FromRow, Serialize)]
#[serde(rename_all = "camelCase")]
struct LabelRow {
    date: String,
    amount: f64,
    merchant: String,
    category: String,
    note: String,
    #[serde(rename = "type")]
    kind: String,
}

#[derive(FromRow, Serialize)]
#[serde(rename_all = "camelCase")]
struct LabelItem {
    name: String,
    quantity: f64,
    unit_price: Option<f64>,
    weight: Option<f64>,
    total: f64,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct ExportSummary {
    pub scans: usize,
    pub labelled: usize,
    pub verified: usize,
    pub missing_images: usize,
}

/// Writes `labels.jsonl` and `images/` into `out`, one record per scan.
///
/// The label is the transaction as it is now, so edits made after saving are
/// included. `verified` says the user confirmed the saved values match the receipt;
/// training should use only verified labels, while unverified scans are still useful
/// for pre-labelling.
pub async fn export(
    pool: &SqlitePool,
    store: &ImageStore,
    out: &Path,
) -> anyhow::Result<ExportSummary> {
    let images = out.join("images");
    fs::create_dir_all(&images)?;
    let mut jsonl = fs::File::create(out.join("labels.jsonl"))?;
    let mut summary = ExportSummary::default();

    let scans = sqlx::query_as::<_, ScanRow>(
        "SELECT user_id, id, created_at, image_key, image_mime, image_sha256, provider, \
         ocr_json, parsed_json, transaction_id, verified \
         FROM receipt_scans ORDER BY created_at, id",
    )
    .fetch_all(pool)
    .await?;

    for scan in scans {
        summary.scans += 1;
        let file_name = Path::new(&scan.image_key)
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| format!("{}.jpg", scan.id));
        let image = match store.get(&scan.image_key) {
            Ok(bytes) => {
                fs::write(images.join(&file_name), bytes)?;
                Some(format!("images/{file_name}"))
            }
            Err(error) => {
                tracing::warn!(scan = %scan.id, %error, "scan image missing; exported without it");
                summary.missing_images += 1;
                None
            }
        };

        let label = match &scan.transaction_id {
            Some(transaction_id) => label_for(pool, &scan.user_id, transaction_id).await?,
            None => None,
        };
        if label.is_some() {
            summary.labelled += 1;
            if scan.verified {
                summary.verified += 1;
            }
        }

        let record = json!({
            "id": scan.id,
            "createdAt": scan.created_at,
            "image": image,
            "imageMime": scan.image_mime,
            "imageSha256": scan.image_sha256,
            "provider": scan.provider,
            "ocr": scan.ocr_json.as_deref().map(serde_json::from_str::<Value>).transpose()?,
            "draft": serde_json::from_str::<Value>(&scan.parsed_json)?,
            "verified": scan.verified && label.is_some(),
            "label": label,
        });
        serde_json::to_writer(&mut jsonl, &record)?;
        jsonl.write_all(b"\n")?;
    }
    jsonl.sync_all()?;
    Ok(summary)
}

async fn label_for(
    pool: &SqlitePool,
    user_id: &str,
    transaction_id: &str,
) -> anyhow::Result<Option<Value>> {
    let Some(row) = sqlx::query_as::<_, LabelRow>(
        "SELECT date, amount, merchant, category, note, type AS kind \
         FROM transactions WHERE user_id = ? AND id = ?",
    )
    .bind(user_id)
    .bind(transaction_id)
    .fetch_optional(pool)
    .await?
    else {
        // The transaction was deleted after saving; the scan stays unlabelled.
        return Ok(None);
    };
    let items = sqlx::query_as::<_, LabelItem>(
        "SELECT name, quantity, unit_price, weight, total FROM transaction_items \
         WHERE user_id = ? AND transaction_id = ? ORDER BY position",
    )
    .bind(user_id)
    .bind(transaction_id)
    .fetch_all(pool)
    .await?;
    let mut value = serde_json::to_value(row)?;
    value["items"] = serde_json::to_value(items)?;
    Ok(Some(value))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn image_keys_cannot_escape_the_root() {
        let store = ImageStore::new("/srv/scans");
        assert!(store.path("u/2026-12/a.jpg").is_ok());
        assert!(store.path("../etc/passwd").is_err());
        assert!(store.path("/etc/passwd").is_err());
        assert!(store.path("u/../../a.jpg").is_err());
    }

    #[test]
    fn capture_needs_an_allowed_email() {
        let capture = ScanCapture::new("/tmp/x", [" Me@Example.com ", ""]);
        let me = AuthUser {
            id: "1".into(),
            email: "me@example.com".into(),
        };
        let other = AuthUser {
            id: "2".into(),
            email: "other@example.com".into(),
        };
        assert!(capture.enabled_for(&me));
        assert!(!capture.enabled_for(&other));
    }
}
