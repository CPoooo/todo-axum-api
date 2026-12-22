//! Puts the API inside a web page. JavaScript hands over a request, the same
//! router and handlers that the server runs answer it, and nothing goes over
//! the network.

use axum::{
    Router,
    body::Body,
    http::{Request, header},
};
use http_body_util::BodyExt;
use todo_axum_api::{api, store::MemoryStore};
use tower::ServiceExt;
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
pub struct Api {
    store: MemoryStore,
    router: Router,
}

#[wasm_bindgen]
impl Api {
    /// Starts from an earlier `snapshot`, or empty without one.
    #[wasm_bindgen(constructor)]
    pub fn new(snapshot: Option<String>) -> Result<Api, JsError> {
        let store = match snapshot {
            Some(snapshot) => MemoryStore::restore(&snapshot)?,
            None => MemoryStore::default(),
        };
        let router = api(store.clone());
        Ok(Self { store, router })
    }

    /// Everything the API remembers, as text the page can keep.
    pub fn snapshot(&self) -> String {
        self.store.snapshot()
    }

    pub async fn send(
        &self,
        method: String,
        path: String,
        body: Option<String>,
    ) -> Result<Answer, JsError> {
        let mut request = Request::builder().method(method.as_str()).uri(path);
        if body.is_some() {
            request = request.header(header::CONTENT_TYPE, "application/json");
        }
        let request = request.body(Body::from(body.unwrap_or_default()))?;

        let response = self.router.clone().oneshot(request).await?;
        let (parts, body) = response.into_parts();
        let bytes = body.collect().await?.to_bytes();
        Ok(Answer {
            status: parts.status.as_u16(),
            reason: parts.status.canonical_reason().unwrap_or_default().into(),
            body: String::from_utf8(bytes.into())?,
        })
    }
}

#[wasm_bindgen(getter_with_clone)]
pub struct Answer {
    pub status: u16,
    pub reason: String,
    pub body: String,
}
