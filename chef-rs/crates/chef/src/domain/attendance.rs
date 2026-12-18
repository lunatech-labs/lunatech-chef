//! The `attendances` and `external_attendances` rows and the views over them
//! (`domain/Attendance.kt`, `domain/ExternalAttendance.kt`, `domain/Schedule.kt`).

use chrono::NaiveDate;
use uuid::Uuid;

use super::menu::MenuWithDishes;
use super::user::User;

/// `Attendance` as the legacy reads it: `Attendances.createEntity` turns a NULL `is_attending`
/// (not answered, R-1-02) into `false`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attendance {
    pub uuid: Uuid,
    pub schedule_uuid: Uuid,
    pub user_uuid: Uuid,
    pub is_attending: bool,
    pub is_deleted: bool,
}

/// `AttendanceWithInfo`: an attendance with its lunch's menu (and dishes), date and office city.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttendanceWithInfo {
    pub uuid: Uuid,
    pub user_uuid: Uuid,
    pub schedule_uuid: Uuid,
    pub menu: MenuWithDishes,
    pub date: NaiveDate,
    pub office: String,
    pub is_attending: bool,
}

/// `ExternalAttendanceWithInfo`: a guest count with its lunch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExternalAttendanceWithInfo {
    pub uuid: Uuid,
    pub schedule_uuid: Uuid,
    pub menu: MenuWithDishes,
    pub date: NaiveDate,
    pub office: String,
    pub attendances_count: i32,
}

/// `ScheduleWithAttendanceInfo`: a lunch with the people who said yes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScheduleWithAttendanceInfo {
    pub uuid: Uuid,
    pub menu_name: String,
    pub attendants: Vec<User>,
    pub date: NaiveDate,
    pub office: String,
}
