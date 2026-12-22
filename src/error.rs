use axum::{
    Json,
    extract::rejection::{JsonRejection, QueryRejection},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde_json::json;

use crate::{
    store::StoreError,
    todo::{Title, TitleError},
};

/// Everything that can go wrong, in one place. Each one becomes
/// `{"error": {"code", "message"}}`: the code is for programs, the message is
/// for people.
#[derive(Debug)]
pub enum ApiError {
    InvalidTitle(TitleError),
    NothingToChange,
    InvalidId(String),
    InvalidLimit { max: u16 },
    TodoNotFound(i64),
    NoSuchRoute(String),
    MethodNotAllowed(String),
    Json(JsonRejection),
    Query(QueryRejection),
    Store(StoreError),
}

impl ApiError {
    fn parts(&self) -> (StatusCode, &'static str, String) {
        use StatusCode as S;
        match self {
            Self::InvalidTitle(why) => (
                S::UNPROCESSABLE_ENTITY,
                "invalid_title",
                match why {
                    TitleError::Empty => "title can't be empty".into(),
                    TitleError::TooLong => {
                        format!("title can't be longer than {} characters", Title::MAX_CHARS)
                    }
                    TitleError::ControlCharacter => {
                        "title must be one line, with no control characters".into()
                    }
                },
            ),
            Self::NothingToChange => (
                S::UNPROCESSABLE_ENTITY,
                "nothing_to_change",
                "send title, completed or both".into(),
            ),
            Self::InvalidId(id) => (
                S::BAD_REQUEST,
                "invalid_id",
                format!("a todo id is a whole number, not \"{id}\""),
            ),
            Self::InvalidLimit { max } => (
                S::BAD_REQUEST,
                "invalid_query",
                format!("limit must be between 1 and {max}"),
            ),
            Self::TodoNotFound(id) => (
                S::NOT_FOUND,
                "todo_not_found",
                format!("there is no todo {id}"),
            ),
            Self::NoSuchRoute(route) => (
                S::NOT_FOUND,
                "no_such_route",
                format!("there is nothing at {route}. Try /todos"),
            ),
            Self::MethodNotAllowed(route) => (
                S::METHOD_NOT_ALLOWED,
                "method_not_allowed",
                format!("{route} isn't something this API does"),
            ),
            Self::Json(rejection) => match rejection {
                JsonRejection::MissingJsonContentType(_) => (
                    S::UNSUPPORTED_MEDIA_TYPE,
                    "not_json",
                    "send JSON, with the header Content-Type: application/json".into(),
                ),
                JsonRejection::JsonSyntaxError(e) => {
                    (S::BAD_REQUEST, "malformed_json", root_cause(e))
                }
                JsonRejection::JsonDataError(e) => {
                    (S::UNPROCESSABLE_ENTITY, "invalid_body", root_cause(e))
                }
                other if other.status() == S::PAYLOAD_TOO_LARGE => (
                    S::PAYLOAD_TOO_LARGE,
                    "body_too_large",
                    format!("a body can't be over {} bytes", crate::MAX_BODY_BYTES),
                ),
                _ => (
                    S::BAD_REQUEST,
                    "unreadable_body",
                    "the body couldn't be read".into(),
                ),
            },
            Self::Query(e) => (S::BAD_REQUEST, "invalid_query", root_cause(e)),
            Self::Store(StoreError::Unavailable(_)) => (
                S::SERVICE_UNAVAILABLE,
                "storage_unavailable",
                "the todos can't be reached right now. Try again shortly".into(),
            ),
            Self::Store(StoreError::Failed(_)) => (
                S::INTERNAL_SERVER_ERROR,
                "internal_error",
                "something went wrong on this side".into(),
            ),
        }
    }
}

/// The useful half of a rejection: serde's own "missing field `title`", without
/// the general sentence that axum puts in front.
fn root_cause(error: &dyn std::error::Error) -> String {
    let mut cause = error;
    while let Some(deeper) = cause.source() {
        cause = deeper;
    }
    cause.to_string()
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        // The caller gets a plain sentence. The real reason goes to the log.
        if let Self::Store(reason) = &self {
            tracing::error!(?reason, "the store failed");
        }
        let (status, code, message) = self.parts();
        let body = json!({ "error": { "code": code, "message": message } });
        (status, Json(body)).into_response()
    }
}

impl From<StoreError> for ApiError {
    fn from(error: StoreError) -> Self {
        Self::Store(error)
    }
}

impl From<TitleError> for ApiError {
    fn from(error: TitleError) -> Self {
        Self::InvalidTitle(error)
    }
}

impl From<JsonRejection> for ApiError {
    fn from(rejection: JsonRejection) -> Self {
        Self::Json(rejection)
    }
}

impl From<QueryRejection> for ApiError {
    fn from(rejection: QueryRejection) -> Self {
        Self::Query(rejection)
    }
}
