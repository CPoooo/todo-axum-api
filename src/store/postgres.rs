use std::time::Duration;

use sqlx::{
    Error, PgPool,
    postgres::{PgConnectOptions, PgPoolOptions},
};

use super::{Store, StoreError};
use crate::todo::{Changes, Page, Title, Todo};

/// Keeps todos in Postgres, so they outlive the server.
#[derive(Debug, Clone)]
pub struct PostgresStore(PgPool);

impl PostgresStore {
    /// Connects, then brings the tables up to date.
    pub async fn connect(options: PgConnectOptions) -> Result<Self, Error> {
        let pool = PgPoolOptions::new()
            .max_connections(10)
            .acquire_timeout(Duration::from_secs(3))
            // A stuck query gives up instead of holding its connection forever.
            .connect_with(options.options([("statement_timeout", "5s")]))
            .await?;
        sqlx::migrate!().run(&pool).await?;
        Ok(Self(pool))
    }

    pub async fn close(&self) {
        self.0.close().await;
    }
}

impl From<PgPool> for PostgresStore {
    fn from(pool: PgPool) -> Self {
        Self(pool)
    }
}

impl From<Error> for StoreError {
    fn from(error: Error) -> Self {
        let unavailable = match &error {
            Error::Io(_) | Error::Tls(_) | Error::PoolTimedOut | Error::PoolClosed => true,
            // Class 57 is Postgres stopping work: shutting down, starting up or
            // cancelling a query that ran past the time limit.
            Error::Database(e) => e.code().is_some_and(|code| code.starts_with("57")),
            _ => false,
        };
        if unavailable {
            Self::Unavailable(error.to_string())
        } else {
            Self::Failed(error.to_string())
        }
    }
}

impl Store for PostgresStore {
    async fn check(&self) -> Result<(), StoreError> {
        sqlx::query("SELECT 1").execute(&self.0).await?;
        Ok(())
    }

    async fn list(&self, page: Page) -> Result<Vec<Todo>, StoreError> {
        Ok(sqlx::query_as(
            "SELECT * FROM todos
             WHERE ($1::bool IS NULL OR completed = $1)
               AND ($2::bigint IS NULL OR id < $2)
             ORDER BY id DESC
             LIMIT $3",
        )
        .bind(page.completed)
        .bind(page.before)
        .bind(i64::from(page.limit))
        .fetch_all(&self.0)
        .await?)
    }

    async fn create(&self, title: Title) -> Result<Todo, StoreError> {
        Ok(
            sqlx::query_as("INSERT INTO todos (title) VALUES ($1) RETURNING *")
                .bind(title.as_str())
                .fetch_one(&self.0)
                .await?,
        )
    }

    async fn read(&self, id: i64) -> Result<Option<Todo>, StoreError> {
        Ok(sqlx::query_as("SELECT * FROM todos WHERE id = $1")
            .bind(id)
            .fetch_optional(&self.0)
            .await?)
    }

    async fn update(&self, id: i64, changes: Changes) -> Result<Option<Todo>, StoreError> {
        // One statement, so two people changing different fields can't undo each
        // other's work.
        Ok(sqlx::query_as(
            "UPDATE todos
             SET title = COALESCE($2, title),
                 completed = COALESCE($3, completed),
                 updated_at = now()
             WHERE id = $1
             RETURNING *",
        )
        .bind(id)
        .bind(changes.title.as_ref().map(Title::as_str))
        .bind(changes.completed)
        .fetch_optional(&self.0)
        .await?)
    }

    async fn delete(&self, id: i64) -> Result<bool, StoreError> {
        let result = sqlx::query("DELETE FROM todos WHERE id = $1")
            .bind(id)
            .execute(&self.0)
            .await?;
        Ok(result.rows_affected() == 1)
    }
}
