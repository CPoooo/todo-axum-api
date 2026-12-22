use std::future::Future;

use crate::todo::{Changes, Page, Title, Todo};

mod memory;
#[cfg(feature = "server")]
mod postgres;

pub use memory::MemoryStore;
#[cfg(feature = "server")]
pub use postgres::PostgresStore;

/// Somewhere to keep todos. A missing todo is an ordinary answer (`None` or
/// `false`). `StoreError` is only for the store itself going wrong.
pub trait Store: Clone + Send + Sync + 'static {
    fn check(&self) -> impl Future<Output = Result<(), StoreError>> + Send;
    fn list(&self, page: Page) -> impl Future<Output = Result<Vec<Todo>, StoreError>> + Send;
    fn create(&self, title: Title) -> impl Future<Output = Result<Todo, StoreError>> + Send;
    fn read(&self, id: i64) -> impl Future<Output = Result<Option<Todo>, StoreError>> + Send;
    fn update(
        &self,
        id: i64,
        changes: Changes,
    ) -> impl Future<Output = Result<Option<Todo>, StoreError>> + Send;
    fn delete(&self, id: i64) -> impl Future<Output = Result<bool, StoreError>> + Send;
}

/// The text inside is for the log. It never reaches the client.
#[derive(Debug)]
pub enum StoreError {
    /// It can't be reached, or took too long. Trying again may work.
    Unavailable(String),
    /// It answered with something it shouldn't have.
    Failed(String),
}
