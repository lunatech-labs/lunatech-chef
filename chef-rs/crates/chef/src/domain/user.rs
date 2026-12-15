//! The `users` row (`mig/V7`, `V10`, `V11`, `V12`; `domain/User.kt`).

use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct User {
    pub uuid: Uuid,
    pub name: String,
    pub email_address: String,
    /// Nullable in the schema and in the legacy type (`User.officeUuid: UUID?`).
    pub office_uuid: Option<Uuid>,
    pub opt_out_lunches: bool,
    pub is_inactive: bool,
    pub is_deleted: bool,
}
