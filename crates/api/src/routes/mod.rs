mod analytics;
mod auth;
mod budgets;
mod categories;
mod health;
mod items;
mod price_trends;
mod products;
mod receipts;
mod shopping_lists;
mod spaces;
mod transactions;

use axum::{Router, routing::get};

use crate::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/health", get(health::health))
        .route("/ready", get(health::ready))
        .nest(
            "/api",
            Router::new()
                .merge(auth::router())
                .merge(categories::router())
                .merge(transactions::router())
                .merge(receipts::router())
                .merge(shopping_lists::router())
                .merge(spaces::router())
                .merge(budgets::router())
                .merge(analytics::router())
                .merge(items::router())
                .merge(price_trends::router())
                .merge(products::router()),
        )
}
