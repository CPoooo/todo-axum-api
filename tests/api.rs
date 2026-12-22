//! Every rule of the API, checked twice: once on Postgres, which the server
//! uses, and once on memory, which the browser build uses. If the two ever
//! answer differently, one of these fails.

use axum::{
    Router,
    body::Body,
    http::{HeaderMap, Method, Request, StatusCode},
};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use todo_axum_api::{api, store::MemoryStore};
use tower::ServiceExt;

macro_rules! on_both_stores {
    ($($test:ident),+ $(,)?) => {
        mod memory {
            use super::*;
            $(#[tokio::test]
            async fn $test() {
                super::$test(api(MemoryStore::default())).await;
            })+
        }

        // Each test gets an empty database of its own.
        #[cfg(feature = "server")]
        mod postgres {
            use super::*;
            use todo_axum_api::store::PostgresStore;
            $(#[sqlx::test]
            async fn $test(pool: sqlx::PgPool) {
                super::$test(api(PostgresStore::from(pool))).await;
            })+
        }
    };
}

on_both_stores![
    says_it_is_healthy,
    creates_a_todo_and_reads_it_back,
    trims_a_title,
    keeps_quotes_emoji_and_sql_as_plain_text,
    refuses_a_bad_title,
    refuses_a_bad_body,
    refuses_a_body_that_is_not_json,
    refuses_a_huge_body,
    changes_only_what_was_sent,
    refuses_a_change_that_changes_nothing,
    refuses_null_in_a_change,
    a_refused_change_leaves_the_todo_alone,
    deletes_a_todo_once,
    never_reuses_an_id,
    lists_the_newest_first,
    filters_by_completed,
    pages_through_everything_once,
    refuses_a_bad_query,
    refuses_an_id_that_is_not_a_number,
    says_when_a_todo_does_not_exist,
    answers_unknown_routes_in_json,
    answers_wrong_methods_in_json,
];

async fn says_it_is_healthy(app: Router) {
    let answer = get(&app, "/health").await;
    assert_eq!(answer.status, StatusCode::OK);
    assert_eq!(answer.body, json!({ "status": "ok" }));
}

async fn creates_a_todo_and_reads_it_back(app: Router) {
    let created = post(&app, json!({ "title": "Buy milk" })).await;
    assert_eq!(created.status, StatusCode::CREATED);
    let todo = &created.body["todo"];
    assert_eq!(todo["title"], "Buy milk");
    assert_eq!(todo["completed"], false);
    assert_eq!(todo["createdAt"], todo["updatedAt"]);
    // 2026-12-22T15:45:07.123Z
    let created_at = todo["createdAt"].as_str().unwrap();
    assert_eq!(created_at.len(), 24, "{created_at}");
    assert!(created_at.ends_with('Z'), "{created_at}");

    let read = get(&app, created.headers["location"].to_str().unwrap()).await;
    assert_eq!(read.status, StatusCode::OK);
    assert_eq!(read.body, created.body);
}

async fn trims_a_title(app: Router) {
    let answer = post(&app, json!({ "title": "  Buy milk  " })).await;
    assert_eq!(answer.body["todo"]["title"], "Buy milk");
}

async fn keeps_quotes_emoji_and_sql_as_plain_text(app: Router) {
    let title = r#"'); DROP TABLE todos; -- "é" 🦀 <b>"#;
    let id = add(&app, title).await;
    let answer = get(&app, &format!("/todos/{id}")).await;
    assert_eq!(answer.body["todo"]["title"], title);
}

async fn refuses_a_bad_title(app: Router) {
    for (title, message) in [
        ("", "title can't be empty"),
        ("   ", "title can't be empty"),
        (
            "x".repeat(201).as_str(),
            "title can't be longer than 200 characters",
        ),
        (
            "Buy\u{0}milk",
            "title must be one line, with no control characters",
        ),
    ] {
        let answer = post(&app, json!({ "title": title })).await;
        answer.is_error(StatusCode::UNPROCESSABLE_ENTITY, "invalid_title", message);
    }
    assert_eq!(titles(&get(&app, "/todos").await), [""; 0]);

    // The longest title that fits, in characters that take four bytes each.
    let answer = post(&app, json!({ "title": "🦀".repeat(200) })).await;
    assert_eq!(answer.status, StatusCode::CREATED);
}

async fn refuses_a_bad_body(app: Router) {
    for (body, reason) in [
        ("{}", "missing field `title`"),
        (r#"{"title": 5}"#, "invalid type: integer `5`"),
        (r#"{"title": null}"#, "invalid type: null"),
        (
            r#"{"title": "Buy milk", "done": true}"#,
            "unknown field `done`",
        ),
    ] {
        let answer = send(&app, Method::POST, "/todos", Some(body)).await;
        assert_eq!(answer.status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
        assert_eq!(answer.code(), "invalid_body", "{body}");
        assert!(answer.message().contains(reason), "{}", answer.message());
    }
}

async fn refuses_a_body_that_is_not_json(app: Router) {
    for body in ["", "{", "title=Buy milk", r#"{"title": "Buy milk"} extra"#] {
        let answer = send(&app, Method::POST, "/todos", Some(body)).await;
        assert_eq!(answer.status, StatusCode::BAD_REQUEST, "{body}");
        assert_eq!(answer.code(), "malformed_json", "{body}");
        assert!(answer.message().contains("line 1"), "{}", answer.message());
    }

    let no_content_type = Request::post("/todos")
        .body(Body::from(r#"{"title": "Buy milk"}"#))
        .unwrap();
    call(&app, no_content_type).await.is_error(
        StatusCode::UNSUPPORTED_MEDIA_TYPE,
        "not_json",
        "send JSON, with the header Content-Type: application/json",
    );
}

async fn refuses_a_huge_body(app: Router) {
    let answer = post(&app, json!({ "title": "x".repeat(20_000) })).await;
    answer.is_error(
        StatusCode::PAYLOAD_TOO_LARGE,
        "body_too_large",
        "a body can't be over 16384 bytes",
    );
}

async fn changes_only_what_was_sent(app: Router) {
    let id = add(&app, "Buy milk").await;
    let before = get(&app, &format!("/todos/{id}")).await.body;

    let done = patch(&app, id, json!({ "completed": true })).await;
    assert_eq!(done.status, StatusCode::OK);
    assert_eq!(done.body["todo"]["completed"], true);
    assert_eq!(done.body["todo"]["title"], "Buy milk");
    assert_eq!(done.body["todo"]["createdAt"], before["todo"]["createdAt"]);
    assert!(
        done.body["todo"]["updatedAt"].as_str() >= before["todo"]["updatedAt"].as_str(),
        "updatedAt never goes backwards"
    );

    let renamed = patch(&app, id, json!({ "title": " Buy oat milk " })).await;
    assert_eq!(renamed.body["todo"]["title"], "Buy oat milk");
    assert_eq!(renamed.body["todo"]["completed"], true);

    let both = patch(&app, id, json!({ "title": "Buy tea", "completed": false })).await;
    let read = get(&app, &format!("/todos/{id}")).await;
    assert_eq!(read.body, both.body);
    assert_eq!(read.body["todo"]["title"], "Buy tea");
    assert_eq!(read.body["todo"]["completed"], false);
}

async fn refuses_a_change_that_changes_nothing(app: Router) {
    let id = add(&app, "Buy milk").await;
    patch(&app, id, json!({})).await.is_error(
        StatusCode::UNPROCESSABLE_ENTITY,
        "nothing_to_change",
        "send title, completed or both",
    );
}

async fn refuses_null_in_a_change(app: Router) {
    let id = add(&app, "Buy milk").await;
    let answer = patch(&app, id, json!({ "title": null, "completed": true })).await;
    assert_eq!(answer.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(answer.code(), "invalid_body");
}

async fn a_refused_change_leaves_the_todo_alone(app: Router) {
    let id = add(&app, "Buy milk").await;
    let answer = patch(&app, id, json!({ "title": "", "completed": true })).await;
    assert_eq!(answer.code(), "invalid_title");
    let read = get(&app, &format!("/todos/{id}")).await;
    assert_eq!(read.body["todo"]["title"], "Buy milk");
    assert_eq!(read.body["todo"]["completed"], false);
}

async fn deletes_a_todo_once(app: Router) {
    let id = add(&app, "Buy milk").await;
    let path = format!("/todos/{id}");
    let gone = send(&app, Method::DELETE, &path, None).await;
    assert_eq!(gone.status, StatusCode::NO_CONTENT);
    assert_eq!(gone.body, Value::Null);

    let again = send(&app, Method::DELETE, &path, None).await;
    assert_eq!(again.code(), "todo_not_found");
    assert_eq!(get(&app, &path).await.code(), "todo_not_found");
}

async fn never_reuses_an_id(app: Router) {
    let first = add(&app, "Buy milk").await;
    send(&app, Method::DELETE, &format!("/todos/{first}"), None).await;
    assert!(add(&app, "Buy tea").await > first);
}

async fn lists_the_newest_first(app: Router) {
    assert_eq!(
        get(&app, "/todos").await.body,
        json!({ "todos": [], "nextBefore": null })
    );
    for title in ["one", "two", "three"] {
        add(&app, title).await;
    }
    let answer = get(&app, "/todos").await;
    assert_eq!(answer.status, StatusCode::OK);
    assert_eq!(titles(&answer), ["three", "two", "one"]);
}

async fn filters_by_completed(app: Router) {
    add(&app, "still to do").await;
    let done = add(&app, "finished").await;
    patch(&app, done, json!({ "completed": true })).await;

    let finished = get(&app, "/todos?completed=true").await;
    assert_eq!(titles(&finished), ["finished"]);
    let open = get(&app, "/todos?completed=false").await;
    assert_eq!(titles(&open), ["still to do"]);
}

async fn pages_through_everything_once(app: Router) {
    for n in 1..=5 {
        add(&app, &n.to_string()).await;
    }
    let mut seen = Vec::new();
    let mut path = "/todos?limit=2".to_owned();
    loop {
        let page = get(&app, &path).await;
        seen.push(titles(&page));
        match page.body["nextBefore"].as_i64() {
            Some(before) => path = format!("/todos?limit=2&before={before}"),
            None => break,
        }
    }
    assert_eq!(seen, [vec!["5", "4"], vec!["3", "2"], vec!["1"]]);

    // A page that ends exactly at the last todo doesn't promise another.
    let all = get(&app, "/todos?limit=5").await;
    assert_eq!(titles(&all).len(), 5);
    assert_eq!(all.body["nextBefore"], Value::Null);
}

async fn refuses_a_bad_query(app: Router) {
    for query in [
        "limit=0",
        "limit=101",
        "limit=-1",
        "limit=ten",
        "completed=yes",
        "before=soon",
        "complete=true",
    ] {
        let answer = get(&app, &format!("/todos?{query}")).await;
        assert_eq!(answer.status, StatusCode::BAD_REQUEST, "{query}");
        assert_eq!(answer.code(), "invalid_query", "{query}");
        assert!(!answer.message().is_empty(), "{query}");
    }
}

async fn refuses_an_id_that_is_not_a_number(app: Router) {
    for id in ["abc", "1.5", "99999999999999999999", "%20", "%FF"] {
        for method in [Method::GET, Method::DELETE] {
            let answer = send(&app, method, &format!("/todos/{id}"), None).await;
            assert_eq!(answer.status, StatusCode::BAD_REQUEST, "{id}");
            assert_eq!(answer.code(), "invalid_id", "{id}");
        }
    }
}

async fn says_when_a_todo_does_not_exist(app: Router) {
    for id in ["999", "0", "-1"] {
        let expected = format!("there is no todo {id}");
        let path = format!("/todos/{id}");
        let change = Some(r#"{"completed": true}"#);
        for answer in [
            send(&app, Method::GET, &path, None).await,
            send(&app, Method::PATCH, &path, change).await,
            send(&app, Method::DELETE, &path, None).await,
        ] {
            answer.is_error(StatusCode::NOT_FOUND, "todo_not_found", &expected);
        }
    }
}

async fn answers_unknown_routes_in_json(app: Router) {
    get(&app, "/nope").await.is_error(
        StatusCode::NOT_FOUND,
        "no_such_route",
        "there is nothing at /nope. Try /todos",
    );
}

async fn answers_wrong_methods_in_json(app: Router) {
    let answer = send(&app, Method::DELETE, "/todos", None).await;
    answer.is_error(
        StatusCode::METHOD_NOT_ALLOWED,
        "method_not_allowed",
        "DELETE /todos isn't something this API does",
    );
    assert_eq!(answer.headers["allow"], "GET,HEAD,POST");
}

#[tokio::test]
async fn a_snapshot_brings_everything_back() {
    let store = MemoryStore::default();
    let app = api(store.clone());
    let deleted_last = {
        add(&app, "Buy milk").await;
        let id = add(&app, "Buy tea").await;
        send(&app, Method::DELETE, &format!("/todos/{id}"), None).await;
        id
    };

    let restored = api(MemoryStore::restore(&store.snapshot()).unwrap());
    assert_eq!(titles(&get(&restored, "/todos").await), ["Buy milk"]);
    assert!(add(&restored, "Buy jam").await > deleted_last);

    assert!(MemoryStore::restore("not a snapshot").is_err());
}

// --- A tiny client, so the tests above read like the requests they make ---

struct Answer {
    status: StatusCode,
    headers: HeaderMap,
    body: Value,
}

impl Answer {
    fn code(&self) -> &str {
        self.body["error"]["code"].as_str().unwrap_or("no error")
    }

    fn message(&self) -> &str {
        self.body["error"]["message"].as_str().unwrap_or_default()
    }

    #[track_caller]
    fn is_error(&self, status: StatusCode, code: &str, message: &str) {
        assert_eq!(
            (self.status, self.code(), self.message()),
            (status, code, message)
        );
    }
}

async fn call(app: &Router, request: Request<Body>) -> Answer {
    let response = app.clone().oneshot(request).await.unwrap();
    let (parts, body) = response.into_parts();
    let bytes = body.collect().await.unwrap().to_bytes();
    Answer {
        status: parts.status,
        headers: parts.headers,
        // Every answer is JSON or empty. Anything else fails here.
        body: if bytes.is_empty() {
            Value::Null
        } else {
            serde_json::from_slice(&bytes).unwrap()
        },
    }
}

async fn send(app: &Router, method: Method, path: &str, body: Option<&str>) -> Answer {
    let request = Request::builder()
        .method(method)
        .uri(path)
        .header("content-type", "application/json")
        .body(Body::from(body.unwrap_or_default().to_owned()))
        .unwrap();
    call(app, request).await
}

async fn get(app: &Router, path: &str) -> Answer {
    send(app, Method::GET, path, None).await
}

async fn post(app: &Router, body: Value) -> Answer {
    send(app, Method::POST, "/todos", Some(&body.to_string())).await
}

async fn patch(app: &Router, id: i64, body: Value) -> Answer {
    let path = format!("/todos/{id}");
    send(app, Method::PATCH, &path, Some(&body.to_string())).await
}

async fn add(app: &Router, title: &str) -> i64 {
    let answer = post(app, json!({ "title": title })).await;
    assert_eq!(answer.status, StatusCode::CREATED);
    answer.body["todo"]["id"].as_i64().unwrap()
}

fn titles(list: &Answer) -> Vec<String> {
    list.body["todos"]
        .as_array()
        .unwrap()
        .iter()
        .map(|todo| todo["title"].as_str().unwrap().to_owned())
        .collect()
}
