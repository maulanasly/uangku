//! Several people changing the same group at the same moment, on a real database file
//! with the pool the server uses: the in-memory one has a single connection and hides
//! every collision.

mod common;

use std::{collections::HashMap, path::PathBuf};

use axum::{
    Router,
    http::{Method, StatusCode},
};
use common::{ORIGIN, PASSWORD, send, test_state};
use serde_json::{Value, json};
use tokio::task::JoinSet;
use uangku_api::db;

struct Group {
    app: Router,
    /// Session tokens of two members.
    members: [String; 2],
    space: String,
    dir: PathBuf,
}

impl Drop for Group {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

impl Group {
    async fn start() -> Self {
        let dir = std::env::temp_dir().join(format!("uangku-sync-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let url = format!("sqlite://{}/db.sqlite", dir.display());
        let pool = db::connect(&url, 5).await.unwrap();
        let app = uangku_api::app(test_state(pool.clone()), ORIGIN);
        let mut members = Vec::new();
        for name in ["ana", "budi"] {
            let body = json!({ "email": format!("{name}@example.com"), "password": PASSWORD });
            let sent = send(&app, Method::POST, "/api/auth/register", Some(body), None).await;
            let cookie = sent.cookie.unwrap();
            members.push(cookie.strip_prefix("uangku_session=").unwrap().to_string());
        }
        let uri = "/api/spaces";
        let body = json!({ "name": "Family", "currency": "Rp" });
        let made = send(&app, Method::POST, uri, Some(body), Some(&members[0])).await;
        let space = made.body["id"].as_str().unwrap().to_string();
        sqlx::query(
            "INSERT INTO space_members (space_id, user_id, role, joined_at) \
             SELECT ?, id, 'member', 'now' FROM users WHERE email = 'budi@example.com'",
        )
        .bind(&space)
        .execute(&pool)
        .await
        .unwrap();
        Self {
            app,
            members: members.try_into().unwrap(),
            space,
            dir,
        }
    }

    fn call(
        &self,
        member: usize,
        method: Method,
        uri: &str,
        body: Option<Value>,
    ) -> impl Future<Output = (StatusCode, Value)> + Send + use<> {
        use http_body_util::BodyExt;
        use tower::ServiceExt;
        let request = axum::http::Request::builder()
            .method(method)
            .uri(uri)
            .header("authorization", format!("Bearer {}", self.members[member]))
            .header("x-space-id", &self.space)
            .header("content-type", "application/json")
            .body(axum::body::Body::from(
                body.map(|b| b.to_string()).unwrap_or_default(),
            ))
            .unwrap();
        let app = self.app.clone();
        async move {
            let response = app.oneshot(request).await.unwrap();
            let status = response.status();
            let bytes = response.into_body().collect().await.unwrap().to_bytes();
            (
                status,
                serde_json::from_slice(&bytes).unwrap_or(Value::Null),
            )
        }
    }

    async fn list(&self, items: &[&str]) -> Value {
        let items: Vec<_> = items.iter().map(|n| json!({ "name": n })).collect();
        let body = json!({ "name": "Shop", "items": items });
        let (status, list) = self
            .call(0, Method::POST, "/api/shopping-lists", Some(body))
            .await;
        assert_eq!(status, StatusCode::CREATED);
        list
    }

    async fn show(&self, list: &Value) -> Value {
        self.call(0, Method::GET, &uri(list), None).await.1
    }
}

fn uri(list: &Value) -> String {
    format!("/api/shopping-lists/{}", list["id"].as_str().unwrap())
}

fn item(list: &Value, n: usize) -> String {
    let id = list["items"][n]["id"].as_str().unwrap();
    format!("{}/items/{id}", uri(list))
}

fn expense(amount: f64) -> Value {
    json!({ "date": "2026-12-01T10:00:00Z", "amount": amount, "category": "cat_food" })
}

/// Runs both at once and gives both answers.
async fn together<A, B>(a: A, b: B) -> ((StatusCode, Value), (StatusCode, Value))
where
    A: Future<Output = (StatusCode, Value)> + Send + 'static,
    B: Future<Output = (StatusCode, Value)> + Send + 'static,
{
    let (a, b) = (tokio::spawn(a), tokio::spawn(b));
    (a.await.unwrap(), b.await.unwrap())
}

fn tally(statuses: Vec<(StatusCode, Value)>) -> HashMap<u16, usize> {
    let mut counts = HashMap::new();
    for (status, _) in statuses {
        *counts.entry(status.as_u16()).or_default() += 1;
    }
    counts
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_burst_of_changes_all_lands() {
    let group = Group::start().await;
    let list = group.list(&[]).await;
    let mut work = JoinSet::new();
    for n in 0..60 {
        let body = json!({ "items": [{ "name": format!("Item {n}") }] });
        let uri = format!("{}/items", uri(&list));
        work.spawn(group.call(n % 2, Method::POST, &uri, Some(body)));
        let body = expense(1000.0 + n as f64);
        work.spawn(group.call(n % 2, Method::POST, "/api/transactions", Some(body)));
    }
    let answers = work.join_all().await;
    assert_eq!(tally(answers), HashMap::from([(201, 120)]));
    let list = group.show(&list).await;
    assert_eq!(list["itemCount"], 60);
    let positions: std::collections::HashSet<_> = list["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["position"].as_i64().unwrap())
        .collect();
    assert_eq!(positions.len(), 60, "each item has its own place");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn ticking_and_renaming_one_item_at_once_keeps_both() {
    let group = Group::start().await;
    let mut lost = 0;
    for round in 0..40 {
        let list = group.list(&["Milk"]).await;
        let name = format!("Milk {round}");
        let (a, b) = together(
            group.call(
                0,
                Method::PATCH,
                &item(&list, 0),
                Some(json!({ "checked": true })),
            ),
            group.call(
                1,
                Method::PATCH,
                &item(&list, 0),
                Some(json!({ "name": name })),
            ),
        )
        .await;
        assert_eq!((a.0, b.0), (StatusCode::OK, StatusCode::OK), "{a:?} {b:?}");
        let now = &group.show(&list).await["items"][0];
        lost += (now["checked"] != true || now["name"] != name) as u32;
    }
    assert_eq!(lost, 0, "of 40 rounds");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn ticking_different_items_at_once_keeps_every_tick() {
    let group = Group::start().await;
    let names: Vec<String> = (0..40).map(|n| format!("Item {n}")).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let list = group.list(&names).await;
    let mut work = JoinSet::new();
    for n in 0..40 {
        let body = Some(json!({ "checked": true }));
        work.spawn(group.call(n % 2, Method::PATCH, &item(&list, n), body));
    }
    assert_eq!(tally(work.join_all().await), HashMap::from([(200, 40)]));
    assert_eq!(group.show(&list).await["checkedCount"], 40);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn both_ticking_the_same_item_leaves_it_ticked() {
    let group = Group::start().await;
    for _ in 0..20 {
        let list = group.list(&["Milk"]).await;
        let tick = |who| {
            let body = Some(json!({ "checked": true }));
            group.call(who, Method::PATCH, &item(&list, 0), body)
        };
        let (a, b) = together(tick(0), tick(1)).await;
        assert_eq!((a.0, b.0), (StatusCode::OK, StatusCode::OK));
        assert_eq!(group.show(&list).await["checkedCount"], 1);
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn buying_the_same_items_at_once_saves_one_expense() {
    let group = Group::start().await;
    for round in 0..20 {
        let list = group.list(&["Milk", "Eggs"]).await;
        let buy = |who: usize| {
            let ids = [&list["items"][0]["id"], &list["items"][1]["id"]];
            let body = json!({ "itemIds": ids, "transaction": expense(50.0) });
            group.call(
                who,
                Method::POST,
                &format!("{}/checkout", uri(&list)),
                Some(body),
            )
        };
        let (a, b) = together(buy(0), buy(1)).await;
        let mut statuses = [a.0.as_u16(), b.0.as_u16()];
        statuses.sort();
        assert_eq!(statuses, [201, 409], "{a:?} {b:?}");
        let (_, all) = group
            .call(0, Method::GET, "/api/transactions/summary", None)
            .await;
        assert_eq!(all["count"], round + 1);
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn buying_or_ticking_something_being_deleted_is_explained() {
    let group = Group::start().await;
    for _ in 0..20 {
        let list = group.list(&["Milk", "Eggs"]).await;
        let (deleted, ticked) = together(
            group.call(0, Method::DELETE, &item(&list, 0), None),
            group.call(
                1,
                Method::PATCH,
                &item(&list, 0),
                Some(json!({ "checked": true })),
            ),
        )
        .await;
        assert_eq!(deleted.0, StatusCode::OK);
        assert!(
            [StatusCode::OK, StatusCode::NOT_FOUND].contains(&ticked.0),
            "{ticked:?}"
        );
        assert_eq!(group.show(&list).await["itemCount"], 1, "not brought back");
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn renaming_and_finishing_a_list_at_once_keeps_both() {
    let group = Group::start().await;
    let mut lost = 0;
    for round in 0..40 {
        let list = group.list(&[]).await;
        let name = format!("Trip {round}");
        together(
            group.call(
                0,
                Method::PATCH,
                &uri(&list),
                Some(json!({ "completed": true })),
            ),
            group.call(1, Method::PATCH, &uri(&list), Some(json!({ "name": name }))),
        )
        .await;
        let now = group.show(&list).await;
        lost += (now["completed"] != true || now["name"] != name) as u32;
    }
    assert_eq!(lost, 0, "of 40 rounds");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn changing_different_parts_of_a_transaction_at_once_keeps_both() {
    let group = Group::start().await;
    let mut lost = 0;
    for round in 0..40 {
        let made = group.call(0, Method::POST, "/api/transactions", Some(expense(10.0)));
        let uri = format!("/api/transactions/{}", made.await.1["id"].as_str().unwrap());
        let note = format!("note {round}");
        let (a, b) = together(
            group.call(0, Method::PATCH, &uri, Some(json!({ "amount": 99.0 }))),
            group.call(1, Method::PATCH, &uri, Some(json!({ "note": note }))),
        )
        .await;
        assert_eq!((a.0, b.0), (StatusCode::OK, StatusCode::OK), "{a:?} {b:?}");
        let now = group.call(0, Method::GET, &uri, None).await.1;
        lost += (now["amount"] != 99.0 || now["note"] != note) as u32;
    }
    assert_eq!(lost, 0, "of 40 rounds");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn saving_an_edit_started_before_someone_elses_is_refused() {
    let group = Group::start().await;
    for _ in 0..20 {
        let made = group.call(0, Method::POST, "/api/transactions", Some(expense(10.0)));
        let made = made.await.1;
        let uri = format!("/api/transactions/{}", made["id"].as_str().unwrap());
        let edit = |who: usize, amount: f64| {
            let body = json!({ "amount": amount, "version": made["version"] });
            group.call(who, Method::PATCH, &uri, Some(body))
        };
        let (a, b) = together(edit(0, 20.0), edit(1, 30.0)).await;
        let (won, refused, kept) = if a.0 == StatusCode::OK {
            (a, b, 20.0)
        } else {
            (b, a, 30.0)
        };
        assert_eq!(won.0, StatusCode::OK);
        assert_eq!(refused.0, StatusCode::CONFLICT);
        assert_eq!(refused.1["error"]["code"], "stale");
        let now = group.call(0, Method::GET, &uri, None).await.1;
        assert_eq!(now["amount"], kept);
        // Having seen the new one, saving works.
        let body = json!({ "amount": 40.0, "version": now["version"] });
        let again = group.call(1, Method::PATCH, &uri, Some(body)).await;
        assert_eq!(again.0, StatusCode::OK);
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_group_keeps_one_owner_when_they_hand_over_as_the_other_leaves() {
    for _ in 0..10 {
        let group = Group::start().await;
        let space = format!("/api/spaces/{}", group.space);
        let members = group.call(0, Method::GET, &space, None).await.1["members"].clone();
        let budi = members
            .as_array()
            .unwrap()
            .iter()
            .find(|m| m["role"] == "member")
            .unwrap()["userId"]
            .clone();
        let leave = format!("{space}/members/{}", budi.as_str().unwrap());
        let body = json!({ "userId": budi });
        let (a, b) = together(
            group.call(0, Method::POST, &format!("{space}/owner"), Some(body)),
            group.call(1, Method::DELETE, &leave, None),
        )
        .await;
        assert!(a.0.as_u16() < 500 && b.0.as_u16() < 500, "{a:?} {b:?}");
        for who in 0..2 {
            let (status, seen) = group.call(who, Method::GET, &space, None).await;
            if status == StatusCode::OK {
                let owners = seen["members"].as_array().unwrap();
                let owners = owners.iter().filter(|m| m["role"] == "owner").count();
                assert_eq!(owners, 1);
            }
        }
    }
}
