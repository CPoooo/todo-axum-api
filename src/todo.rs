use chrono::{DateTime, SecondsFormat, Utc};
use serde::{Deserialize, Serialize, Serializer};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "server", derive(sqlx::FromRow))]
#[serde(rename_all = "camelCase")]
pub struct Todo {
    pub id: i64,
    pub title: String,
    pub completed: bool,
    #[serde(serialize_with = "to_the_millisecond")]
    pub created_at: DateTime<Utc>,
    #[serde(serialize_with = "to_the_millisecond")]
    pub updated_at: DateTime<Utc>,
}

/// Postgres keeps microseconds and a browser clock keeps milliseconds, so the
/// API always answers in the coarser of the two.
fn to_the_millisecond<S: Serializer>(at: &DateTime<Utc>, out: S) -> Result<S::Ok, S::Error> {
    out.serialize_str(&at.to_rfc3339_opts(SecondsFormat::Millis, true))
}

/// A title that has already passed the rules. Stores only accept this type, so
/// an unchecked title can't be saved by accident.
#[derive(Debug, Clone, PartialEq)]
pub struct Title(String);

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TitleError {
    Empty,
    TooLong,
    ControlCharacter,
}

impl Title {
    pub const MAX_CHARS: usize = 200;

    pub fn parse(raw: &str) -> Result<Self, TitleError> {
        let title = raw.trim();
        if title.is_empty() {
            return Err(TitleError::Empty);
        }
        if title.chars().count() > Self::MAX_CHARS {
            return Err(TitleError::TooLong);
        }
        // A title is one line. This also stops NUL, which Postgres can't store.
        if title.chars().any(char::is_control) {
            return Err(TitleError::ControlCharacter);
        }
        Ok(Self(title.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// What a PATCH asks for. `None` means "leave it alone".
#[derive(Debug, Clone, PartialEq)]
pub struct Changes {
    pub title: Option<Title>,
    pub completed: Option<bool>,
}

/// Which todos a list asks for, newest first.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Page {
    pub completed: Option<bool>,
    /// Only todos older than this id.
    pub before: Option<i64>,
    pub limit: u16,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_title_loses_the_space_around_it() {
        assert_eq!(Title::parse("  Buy milk \n").unwrap().as_str(), "Buy milk");
    }

    #[test]
    fn a_title_needs_something_in_it() {
        assert_eq!(Title::parse(""), Err(TitleError::Empty));
        assert_eq!(Title::parse(" \t\n"), Err(TitleError::Empty));
    }

    #[test]
    fn the_length_limit_counts_characters_and_not_bytes() {
        assert!(Title::parse(&"é".repeat(200)).is_ok());
        assert_eq!(Title::parse(&"é".repeat(201)), Err(TitleError::TooLong));
    }

    #[test]
    fn a_title_is_one_line() {
        assert_eq!(Title::parse("Buy\nmilk"), Err(TitleError::ControlCharacter));
        assert_eq!(Title::parse("Buy\0milk"), Err(TitleError::ControlCharacter));
    }
}
