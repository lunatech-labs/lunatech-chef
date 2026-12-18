//! The request types the legacy routes receive (`call.receive<T>()`), as plain data. Decoding them
//! from a body is `http::requests`' job; `store` takes them as the legacy services take
//! `routes.Updated*` (lead, 2026-12-15). Fields, names and nullability are the legacy data
//! classes'. Where an `Updated*` class has exactly the fields of its `New*` class, it is a type
//! alias (`UpdatedDish`, `UpdatedMenu`, `UpdatedSchedule`, `UpdatedRecurrentSchedule`); each has its
//! own decoder in `http::requests`.

use uuid::Uuid;

use super::dates::JavaLocalDate;

/// `domain/Office.kt` `NewOffice` (`POST /offices`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewOffice {
    pub city: String,
    pub country: String,
}

/// `routes/Offices.kt:23` `UpdatedOffice` (`PUT /offices/{uuid}`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdatedOffice {
    pub city: String,
    pub country: String,
}

/// `domain/Dish.kt` `NewDish` (`POST /dishes`): every field but `name` has a default.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewDish {
    pub name: String,
    pub description: String,
    pub is_vegetarian: bool,
    pub is_halal: bool,
    pub has_nuts: bool,
    pub has_seafood: bool,
    pub has_pork: bool,
    pub has_beef: bool,
    pub is_gluten_free: bool,
    pub is_lactose_free: bool,
}

/// `routes/Dishes.kt:23` `UpdatedDish` (`PUT /dishes/{uuid}`): the fields of `NewDish`.
pub type UpdatedDish = NewDish;

/// `domain/MenuWithDishesUuid.kt` `NewMenuWithDishesUuid` (`POST /menus`). The list may hold
/// `null` elements, as Jackson builds it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewMenuWithDishesUuid {
    pub name: String,
    pub dishes_uuids: Vec<Option<Uuid>>,
}

/// `routes/Menus.kt:24` `UpdatedMenu` (`PUT /menus/{uuid}`).
pub type UpdatedMenu = NewMenuWithDishesUuid;

/// `domain/Schedule.kt` `NewSchedule` (`POST /schedules`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewSchedule {
    pub menu_uuid: Uuid,
    pub date: JavaLocalDate,
    pub office_uuid: Uuid,
}

/// `routes/Schedules.kt:29` `UpdatedSchedule` (`PUT /schedules/{uuid}`).
pub type UpdatedSchedule = NewSchedule;

/// `domain/RecurrentSchedule.kt` `NewRecurrentSchedule` (`POST /recurrentschedules`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewRecurrentSchedule {
    pub menu_uuid: Uuid,
    pub office_uuid: Uuid,
    pub repetition_days: i32,
    pub next_date: JavaLocalDate,
}

/// `routes/RecurrentSchedules.kt:25` `UpdatedRecurrentSchedule`.
pub type UpdatedRecurrentSchedule = NewRecurrentSchedule;

/// `domain/User.kt` `NewUser` (`POST /users`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewUser {
    pub name: String,
    pub email_address: String,
    pub office_uuid: Option<Uuid>,
    pub opt_out_lunches: bool,
}

/// `routes/Users.kt:27` `UpdatedUser` (`PUT /users/{uuid}`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdatedUser {
    pub office_uuid: Option<Uuid>,
    pub opt_out_lunches: bool,
}

/// `domain/Attendance.kt` `NewAttendance` (`POST /attendances`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewAttendance {
    pub schedule_uuid: Uuid,
    pub user_uuid: Uuid,
    pub is_attending: bool,
}

/// `routes/Attendances.kt:23` `UpdatedAttendance` (`PUT /attendances/{uuid}`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdatedAttendance {
    pub is_attending: bool,
}

/// `routes/ExternalAttendances.kt:16` `UpdatedExternalAttendance`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdatedExternalAttendance {
    pub attendances_count: i32,
}
