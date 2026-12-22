//! A small Todo API. The routes and handlers don't know where todos are kept:
//! the server hands them Postgres, and the browser build and the tests hand
//! them memory.

mod error;
mod handlers;
pub mod store;
pub mod todo;

use axum::{Router, extract::DefaultBodyLimit, routing::get};

use store::Store;

/// The longest title is 800 bytes, so 16 KB leaves plenty of room.
const MAX_BODY_BYTES: usize = 16 * 1024;

/// Every route, on top of whichever store it's given.
pub fn api<S: Store>(store: S) -> Router {
    Router::new()
        .route("/health", get(handlers::health::<S>))
        .route(
            "/todos",
            get(handlers::list::<S>).post(handlers::create::<S>),
        )
        .route(
            "/todos/{id}",
            get(handlers::read::<S>)
                .patch(handlers::update::<S>)
                .delete(handlers::delete::<S>),
        )
        .fallback(handlers::no_such_route)
        .method_not_allowed_fallback(handlers::method_not_allowed)
        .layer(DefaultBodyLimit::max(MAX_BODY_BYTES))
        .with_state(store)
}
