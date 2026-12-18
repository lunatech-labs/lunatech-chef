//! The `schedules` row, a lunch: a menu, an office and a date (`domain/Schedule.kt`, `mig/V5`).

use chrono::NaiveDate;
use uuid::Uuid;

use super::menu::MenuWithDishes;
use super::office::Office;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Schedule {
    pub uuid: Uuid,
    pub menu_uuid: Uuid,
    pub date: NaiveDate,
    pub office_uuid: Uuid,
    pub is_deleted: bool,
}

/// `ScheduleWithMenuInfo`: a lunch with its menu (and dishes) and its office in full.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScheduleWithMenuInfo {
    pub uuid: Uuid,
    pub menu: MenuWithDishes,
    pub date: NaiveDate,
    pub office: Office,
}
