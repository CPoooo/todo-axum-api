use axum::{
    Json,
    extract::{FromRequestParts, Path, Query, State, rejection::JsonRejection},
    http::{HeaderName, Method, StatusCode, Uri, header, request::Parts},
};
use serde::{Deserialize, Deserializer, Serialize};

use crate::{
    error::ApiError,
    store::Store,
    todo::{Changes, Page, Title, Todo},
};

const DEFAULT_LIMIT: u16 = 50;
const MAX_LIMIT: u16 = 100;

#[derive(Serialize)]
pub struct Health {
    status: &'static str,
}

#[derive(Serialize)]
pub struct OneTodo {
    todo: Todo,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TodoPage {
    todos: Vec<Todo>,
    /// Send this as `before` to get the next page. `null` on the last one.
    next_before: Option<i64>,
}

type Reply<T> = Result<T, ApiError>;

/// What the client sent as JSON, or axum's reason why it couldn't be read.
type Sent<T> = Result<Json<T>, JsonRejection>;

pub async fn health<S: Store>(State(store): State<S>) -> Reply<Json<Health>> {
    store.check().await?;
    Ok(Json(Health { status: "ok" }))
}

/// Unknown names are refused, so `?complete=true` gets an answer instead of a
/// list that quietly ignored it.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ListQuery {
    completed: Option<bool>,
    before: Option<i64>,
    limit: Option<u16>,
}

pub async fn list<S: Store>(
    State(store): State<S>,
    query: Result<Query<ListQuery>, axum::extract::rejection::QueryRejection>,
) -> Reply<Json<TodoPage>> {
    let Query(query) = query?;
    let limit = query.limit.unwrap_or(DEFAULT_LIMIT);
    if !(1..=MAX_LIMIT).contains(&limit) {
        return Err(ApiError::InvalidLimit { max: MAX_LIMIT });
    }

    // One extra row says whether there's another page, without counting them all.
    let mut todos = store
        .list(Page {
            completed: query.completed,
            before: query.before,
            limit: limit + 1,
        })
        .await?;
    let more = todos.len() > usize::from(limit);
    todos.truncate(usize::from(limit));
    let next_before = if more {
        todos.last().map(|t| t.id)
    } else {
        None
    };

    Ok(Json(TodoPage { todos, next_before }))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateBody {
    title: String,
}

pub async fn create<S: Store>(
    State(store): State<S>,
    body: Sent<CreateBody>,
) -> Reply<(StatusCode, [(HeaderName, String); 1], Json<OneTodo>)> {
    let Json(body) = body?;
    let todo = store.create(Title::parse(&body.title)?).await?;
    let location = [(header::LOCATION, format!("/todos/{}", todo.id))];
    Ok((StatusCode::CREATED, location, Json(OneTodo { todo })))
}

pub async fn read<S: Store>(State(store): State<S>, TodoId(id): TodoId) -> Reply<Json<OneTodo>> {
    let todo = store.read(id).await?.ok_or(ApiError::TodoNotFound(id))?;
    Ok(Json(OneTodo { todo }))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateBody {
    #[serde(default, deserialize_with = "not_null")]
    title: Option<String>,
    #[serde(default, deserialize_with = "not_null")]
    completed: Option<bool>,
}

/// Leaving a field out means "don't change it". Sending `null` is a mistake,
/// and this makes serde say so.
fn not_null<'de, D: Deserializer<'de>, T: Deserialize<'de>>(d: D) -> Result<Option<T>, D::Error> {
    T::deserialize(d).map(Some)
}

pub async fn update<S: Store>(
    State(store): State<S>,
    TodoId(id): TodoId,
    body: Sent<UpdateBody>,
) -> Reply<Json<OneTodo>> {
    let Json(body) = body?;
    let changes = Changes {
        title: body.title.as_deref().map(Title::parse).transpose()?,
        completed: body.completed,
    };
    if changes.title.is_none() && changes.completed.is_none() {
        return Err(ApiError::NothingToChange);
    }
    let todo = store
        .update(id, changes)
        .await?
        .ok_or(ApiError::TodoNotFound(id))?;
    Ok(Json(OneTodo { todo }))
}

pub async fn delete<S: Store>(State(store): State<S>, TodoId(id): TodoId) -> Reply<StatusCode> {
    if store.delete(id).await? {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(ApiError::TodoNotFound(id))
    }
}

pub async fn no_such_route(uri: Uri) -> ApiError {
    ApiError::NoSuchRoute(uri.path().to_owned())
}

pub async fn method_not_allowed(method: Method, uri: Uri) -> ApiError {
    ApiError::MethodNotAllowed(format!("{method} {}", uri.path()))
}

/// The `{id}` in the path, with this API's own error when it isn't a number.
pub struct TodoId(i64);

impl<S: Send + Sync> FromRequestParts<S> for TodoId {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, ApiError> {
        let raw = match Path::<String>::from_request_parts(parts, state).await {
            Ok(Path(raw)) => raw,
            Err(_) => return Err(ApiError::InvalidId("unreadable text".into())),
        };
        raw.parse()
            .map(TodoId)
            .map_err(|_| ApiError::InvalidId(raw))
    }
}
