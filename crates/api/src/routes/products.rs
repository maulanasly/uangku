//! Product matches an account has confirmed (ADR-0009 phase 2, web only).
//!
//! `item_names` groups receipt names by rules; these answers cover the rest. They are
//! private to the account, apply to past purchases as soon as they are read, never
//! rewrite a saved transaction, and can be undone.

use std::collections::{HashMap, HashSet};

use axum::{
    Json, Router,
    extract::{Query, State},
    http::StatusCode,
    routing::{get, post},
};
use chrono::{SecondsFormat, Utc};
use serde::{Deserialize, Serialize};
use sqlx::SqlitePool;

use crate::{
    AppState,
    auth::Space,
    db,
    error::{AppError, AppResult},
    item_names::{ItemIdentity, identify, might_be_same, sizes_conflict},
    routes::items::purchased_names,
};

const MAX_SUGGESTIONS: usize = 20;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/products/suggestions", get(suggestions))
        .route("/products/merge", post(merge).delete(unmerge))
        .route("/products/separate", post(separate))
}

/// The account's confirmed matches, ready to apply to printed names.
#[derive(Debug, Default)]
pub struct Matches {
    /// Alias key -> (alias name, the product it belongs to).
    aliases: HashMap<String, (String, ItemIdentity)>,
}

impl Matches {
    pub async fn load(pool: &SqlitePool, space_id: &str) -> AppResult<Self> {
        let rows: Vec<(String, String)> = sqlx::query_as(
            "SELECT alias_name, product_name FROM product_aliases WHERE space_id = ?",
        )
        .bind(space_id)
        .fetch_all(pool)
        .await?;
        Ok(Self {
            aliases: rows
                .into_iter()
                .map(|(alias, product)| (identify(&alias).key, (alias, identify(&product))))
                .collect(),
        })
    }

    /// The product a printed name belongs to. The promotion flag stays the line's own.
    pub fn resolve(&self, raw: &str) -> ItemIdentity {
        let own = identify(raw);
        match self.aliases.get(&own.key) {
            Some((_, product)) => ItemIdentity {
                promo: own.promo,
                size: product.size.clone().or(own.size),
                ..product.clone()
            },
            None => own,
        }
    }

    /// Names folded into the product with this key.
    pub fn merged_into(&self, key: &str) -> Vec<String> {
        let mut names: Vec<String> = self
            .aliases
            .values()
            .filter(|(_, product)| product.key == key)
            .map(|(alias, _)| alias.clone())
            .collect();
        names.sort();
        names
    }

    /// Sizes of a product and everything already folded into it.
    fn sizes(&self, product: &ItemIdentity) -> Vec<crate::item_names::Size> {
        std::iter::once(product.size.clone())
            .chain(
                self.merged_into(&product.key)
                    .iter()
                    .map(|n| identify(n).size),
            )
            .flatten()
            .collect()
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Suggestion {
    /// The name that would be folded in: the one bought less often.
    pub name: String,
    /// The product it looks like.
    pub into: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MergeInput {
    pub name: String,
    pub into: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SeparateInput {
    pub name: String,
    pub other: String,
}

#[derive(Debug, Deserialize)]
pub struct UnmergeQuery {
    pub name: String,
}

#[derive(Debug, Serialize)]
pub struct Merged {
    pub name: String,
}

fn now() -> String {
    Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true)
}

/// Pairs read the same either way round.
fn ordered(a: String, b: String) -> (String, String) {
    if a <= b { (a, b) } else { (b, a) }
}

async fn suggestions(
    State(state): State<AppState>,
    space: Space,
) -> AppResult<Json<Vec<Suggestion>>> {
    let matches = Matches::load(&state.pool, &space.id).await?;
    let separations: Vec<(String, String)> =
        sqlx::query_as("SELECT name_a, name_b FROM product_separations WHERE space_id = ?")
            .bind(&space.id)
            .fetch_all(&state.pool)
            .await?;
    // Resolved through later merges, so an answer also covers the merged product.
    let apart: HashSet<(String, String)> = separations
        .iter()
        .map(|(a, b)| ordered(matches.resolve(a).key, matches.resolve(b).key))
        .collect();

    let mut products: HashMap<String, (ItemIdentity, usize)> = HashMap::new();
    for name in purchased_names(&state.pool, &space.id).await? {
        let product = matches.resolve(&name);
        products
            .entry(product.key.clone())
            .or_insert((product, 0))
            .1 += 1;
    }
    // Most bought first, so the rarer name of a pair is the one folded in; on a tie the
    // longer name is kept, since the shorter is usually the abbreviation.
    let mut products: Vec<(ItemIdentity, usize)> = products.into_values().collect();
    products.sort_by(|a, b| {
        b.1.cmp(&a.1)
            .then_with(|| b.0.display.len().cmp(&a.0.display.len()))
            .then_with(|| a.0.key.cmp(&b.0.key))
    });

    let mut out = Vec::new();
    for (i, (into, _)) in products.iter().enumerate() {
        for (name, _) in &products[i + 1..] {
            if might_be_same(name, into)
                && !apart.contains(&ordered(name.key.clone(), into.key.clone()))
            {
                out.push(Suggestion {
                    name: name.display.clone(),
                    into: into.display.clone(),
                });
                if out.len() == MAX_SUGGESTIONS {
                    return Ok(Json(out));
                }
            }
        }
    }
    Ok(Json(out))
}

/// Both products, resolved; `404` unless the account has bought each of them.
async fn pair(
    state: &AppState,
    space_id: &str,
    matches: &Matches,
    a: &str,
    b: &str,
) -> AppResult<(ItemIdentity, ItemIdentity)> {
    let bought: HashSet<String> = purchased_names(&state.pool, space_id)
        .await?
        .iter()
        .map(|n| matches.resolve(n).key)
        .collect();
    let (a, b) = (matches.resolve(a), matches.resolve(b));
    if !bought.contains(&a.key) || !bought.contains(&b.key) {
        return Err(AppError::NotFound("item"));
    }
    if a.key == b.key {
        return Err(AppError::validation("these are already the same product"));
    }
    Ok((a, b))
}

async fn merge(
    State(state): State<AppState>,
    space: Space,
    Json(body): Json<MergeInput>,
) -> AppResult<Json<Merged>> {
    let matches = Matches::load(&state.pool, &space.id).await?;
    let (from, into) = pair(&state, &space.id, &matches, &body.name, &body.into).await?;
    let into_sizes = matches.sizes(&into);
    if matches
        .sizes(&from)
        .iter()
        .any(|a| into_sizes.iter().any(|b| sizes_conflict(Some(a), Some(b))))
    {
        return Err(AppError::validation(
            "these are different sizes, so their prices cannot be one trend",
        ));
    }

    let mut tx = db::write(&state.pool).await?;
    // Names already folded into `from` follow it, so an alias never points at an alias.
    sqlx::query(
        "UPDATE product_aliases SET product_name = ? WHERE space_id = ? AND product_name = ?",
    )
    .bind(&into.display)
    .bind(&space.id)
    .bind(&from.display)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO product_aliases (space_id, alias_name, product_name, created_at) \
         VALUES (?, ?, ?, ?) \
         ON CONFLICT (space_id, alias_name) DO UPDATE SET product_name = excluded.product_name",
    )
    .bind(&space.id)
    .bind(&from.display)
    .bind(&into.display)
    .bind(now())
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(Merged { name: into.display }))
}

async fn unmerge(
    State(state): State<AppState>,
    space: Space,
    Query(params): Query<UnmergeQuery>,
) -> AppResult<StatusCode> {
    let result = sqlx::query("DELETE FROM product_aliases WHERE space_id = ? AND alias_name = ?")
        .bind(&space.id)
        .bind(&params.name)
        .execute(&state.pool)
        .await?;
    if result.rows_affected() == 0 {
        return Err(AppError::NotFound("merged name"));
    }
    Ok(StatusCode::NO_CONTENT)
}

async fn separate(
    State(state): State<AppState>,
    space: Space,
    Json(body): Json<SeparateInput>,
) -> AppResult<StatusCode> {
    let matches = Matches::load(&state.pool, &space.id).await?;
    let (a, b) = pair(&state, &space.id, &matches, &body.name, &body.other).await?;
    let (a, b) = ordered(a.display, b.display);
    sqlx::query(
        "INSERT INTO product_separations (space_id, name_a, name_b, created_at) \
         VALUES (?, ?, ?, ?) ON CONFLICT DO NOTHING",
    )
    .bind(&space.id)
    .bind(&a)
    .bind(&b)
    .bind(now())
    .execute(&state.pool)
    .await?;
    Ok(StatusCode::NO_CONTENT)
}
