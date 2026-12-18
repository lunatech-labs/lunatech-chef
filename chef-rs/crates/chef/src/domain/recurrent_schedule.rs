//! The `recurrent_schedules` row (`domain/RecurrentSchedule.kt`, `mig/V6`): a rule that the job of
//! U-05 turns into lunches every `repetition_days`.

use chrono::NaiveDate;
use uuid::Uuid;

use super::menu::MenuWithDishes;
use super::office::Office;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecurrentSchedule {
    pub uuid: Uuid,
    pub menu_uuid: Uuid,
    pub office_uuid: Uuid,
    /// An `Int` in the legacy: 0 and negative values are accepted.
    pub repetition_days: i32,
    pub next_date: NaiveDate,
    pub is_deleted: bool,
}

/// `RecurrentScheduleWithMenuInfo`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecurrentScheduleWithMenuInfo {
    pub uuid: Uuid,
    pub menu: MenuWithDishes,
    pub next_date: NaiveDate,
    pub office: Office,
    pub repetition_days: i32,
}
