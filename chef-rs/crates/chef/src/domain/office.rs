//! `domain/Office.kt`: an office as the service holds it. Plain data: the wire shape (field names
//! and order of the JSON answer) is `http::offices`' job, as for `domain::requests`.

use uuid::Uuid;

/// A row of `offices`. All four columns are NOT NULL (V1), so there is no `Option`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Office {
    pub uuid: Uuid,
    pub city: String,
    pub country: String,
    pub is_deleted: bool,
}
