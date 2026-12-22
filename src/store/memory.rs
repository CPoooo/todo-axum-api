use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use chrono::Utc;
use serde::{Deserialize, Serialize};

use super::{Store, StoreError};
use crate::todo::{Changes, Page, Title, Todo};

/// Keeps todos in memory. The browser build saves a snapshot of it between
/// visits, and the tests use it to check that both stores behave the same.
#[derive(Debug, Clone, Default)]
pub struct MemoryStore(Arc<Mutex<Shelf>>);

#[derive(Debug, Default, Serialize, Deserialize)]
struct Shelf {
    /// Ids are never used twice, not even after a delete. Postgres does the same.
    last_id: i64,
    todos: BTreeMap<i64, Todo>,
}

impl MemoryStore {
    pub fn snapshot(&self) -> String {
        serde_json::to_string(&*self.shelf()).expect("todos always turn into JSON")
    }

    /// Fails when the text isn't a snapshot this version understands.
    pub fn restore(snapshot: &str) -> Result<Self, serde_json::Error> {
        let mut shelf: Shelf = serde_json::from_str(snapshot)?;
        let newest = shelf.todos.keys().next_back().copied().unwrap_or(0);
        shelf.last_id = shelf.last_id.max(newest);
        Ok(Self(Arc::new(Mutex::new(shelf))))
    }

    fn shelf(&self) -> MutexGuard<'_, Shelf> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Store for MemoryStore {
    async fn check(&self) -> Result<(), StoreError> {
        Ok(())
    }

    async fn list(&self, page: Page) -> Result<Vec<Todo>, StoreError> {
        let shelf = self.shelf();
        Ok(shelf
            .todos
            .values()
            .rev()
            .filter(|t| page.before.is_none_or(|before| t.id < before))
            .filter(|t| {
                page.completed
                    .is_none_or(|completed| t.completed == completed)
            })
            .take(page.limit.into())
            .cloned()
            .collect())
    }

    async fn create(&self, title: Title) -> Result<Todo, StoreError> {
        let mut shelf = self.shelf();
        shelf.last_id += 1;
        let now = Utc::now();
        let todo = Todo {
            id: shelf.last_id,
            title: title.as_str().to_owned(),
            completed: false,
            created_at: now,
            updated_at: now,
        };
        shelf.todos.insert(todo.id, todo.clone());
        Ok(todo)
    }

    async fn read(&self, id: i64) -> Result<Option<Todo>, StoreError> {
        Ok(self.shelf().todos.get(&id).cloned())
    }

    async fn update(&self, id: i64, changes: Changes) -> Result<Option<Todo>, StoreError> {
        let mut shelf = self.shelf();
        let Some(todo) = shelf.todos.get_mut(&id) else {
            return Ok(None);
        };
        if let Some(title) = changes.title {
            todo.title = title.as_str().to_owned();
        }
        if let Some(completed) = changes.completed {
            todo.completed = completed;
        }
        todo.updated_at = Utc::now();
        Ok(Some(todo.clone()))
    }

    async fn delete(&self, id: i64) -> Result<bool, StoreError> {
        Ok(self.shelf().todos.remove(&id).is_some())
    }
}
