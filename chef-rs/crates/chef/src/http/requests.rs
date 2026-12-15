//! Decoding of the request types (`domain::requests`) from a received body, field by field as
//! Jackson and the Kotlin module do (`KotlinValueInstantiator`):
//! - each occurrence of a known key is read in turn, so a wrong type in an earlier duplicate is
//!   already an error;
//! - Jackson builds the object as soon as every creator parameter has been seen once
//!   (`PropertyValueBuffer`): the null check runs **then**, on the values seen so far;
//! - a later duplicate overwrites; a late `null` into a non-null field is outside the signed
//!   boundary (`parity.md`: the legacy keeps the `null`, here it is a 400);
//! - an unknown property is an error (`FAIL_ON_UNKNOWN_PROPERTIES`).

use super::body::BodyError;
use super::json::Json;
use uuid::Uuid;

use super::readers::{
    read_boolean, read_int, read_local_date, read_string, read_uuid, read_uuid_list,
};
use crate::domain::dates::JavaLocalDate;
use crate::domain::requests::{
    NewAttendance, NewDish, NewMenuWithDishesUuid, NewOffice, NewRecurrentSchedule, NewSchedule,
    NewUser, UpdatedAttendance, UpdatedExternalAttendance, UpdatedOffice, UpdatedUser,
};

/// The fields of a root object; any other root (array, scalar) is an error.
fn fields(root: &Json) -> Result<&[(String, Json)], BodyError> {
    match root {
        Json::Object(fields) => Ok(fields),
        _ => Err(BodyError::Convert(
            "Cannot deserialize from a non-object value".into(),
        )),
    }
}

fn unknown(name: &str) -> BodyError {
    BodyError::Convert(format!("Unrecognized field \"{name}\""))
}

/// A non-null `String` with no default: missing or `null` is an error (`KotlinInvalidNullException`).
fn required(value: Option<Option<String>>, name: &str) -> Result<String, BodyError> {
    value
        .flatten()
        .ok_or_else(|| BodyError::Convert(format!("Parameter {name} is missing or null")))
}

/// `{ city: String, country: String }`, the shape of both office types.
fn office(root: &Json) -> Result<(String, String), BodyError> {
    let (mut city, mut country) = (None, None);
    let mut built = false;
    for (name, value) in fields(root)? {
        match name.as_str() {
            "city" => city = Some(read_string(value)?),
            "country" => country = Some(read_string(value)?),
            other => return Err(unknown(other)),
        }
        if !built && city.is_some() && country.is_some() {
            // every parameter seen once: Jackson builds the object and checks nulls now
            required(city.clone(), "city")?;
            required(country.clone(), "country")?;
            built = true;
        }
    }
    Ok((required(city, "city")?, required(country, "country")?))
}

/// `call.receive<NewOffice>()` after the gate.
pub fn new_office(root: &Json) -> Result<NewOffice, BodyError> {
    office(root).map(|(city, country)| NewOffice { city, country })
}

/// `call.receive<UpdatedOffice>()` after the gate.
pub fn updated_office(root: &Json) -> Result<UpdatedOffice, BodyError> {
    office(root).map(|(city, country)| UpdatedOffice { city, country })
}

// ---- U-00d2b: the other 13 types, on one parameter loop

/// The kind of a Kotlin constructor parameter, which picks the reader.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Str,
    Bool,
    Int,
    Uuid,
    Date,
    UuidList,
}

/// One constructor parameter of a request data class.
struct Param {
    name: &'static str,
    kind: Kind,
    nullable: bool,
    /// Has a Kotlin default (`""` for `String`, `false` for `Boolean` in these types).
    default: bool,
}

const fn p(name: &'static str, kind: Kind) -> Param {
    Param {
        name,
        kind,
        nullable: false,
        default: false,
    }
}

const fn with_default(name: &'static str, kind: Kind) -> Param {
    Param {
        name,
        kind,
        nullable: false,
        default: true,
    }
}

const fn nullable(name: &'static str, kind: Kind) -> Param {
    Param {
        name,
        kind,
        nullable: true,
        default: false,
    }
}

/// A read value; `None` beside it is a JSON `null` (primitives are never `null`: their
/// deserializer turns `null` into `0`/`false`).
enum Val {
    Str(String),
    Bool(bool),
    Int(i32),
    Uuid(Uuid),
    Date(JavaLocalDate),
    UuidList(Vec<Option<Uuid>>),
}

fn read(kind: Kind, v: &Json) -> Result<Option<Val>, BodyError> {
    Ok(match kind {
        Kind::Str => read_string(v)?.map(Val::Str),
        Kind::Bool => Some(Val::Bool(read_boolean(v)?)),
        Kind::Int => Some(Val::Int(read_int(v)?)),
        Kind::Uuid => read_uuid(v)?.map(Val::Uuid),
        Kind::Date => read_local_date(v)?.map(Val::Date),
        Kind::UuidList => read_uuid_list(v)?.map(Val::UuidList),
    })
}

/// The value of a parameter that never came: its default, `null` when nullable, the zero of a
/// primitive; else the object cannot be built (`KotlinValueInstantiator.kt:60-103`).
fn missing(param: &Param) -> Result<Option<Val>, BodyError> {
    match (param.kind, param.default) {
        (Kind::Str, true) => Ok(Some(Val::Str(String::new()))),
        (Kind::Bool, _) => Ok(Some(Val::Bool(false))),
        (Kind::Int, _) => Ok(Some(Val::Int(0))),
        _ if param.nullable => Ok(None),
        _ => Err(null_or_missing(param.name)),
    }
}

fn null_or_missing(name: &str) -> BodyError {
    BodyError::Convert(format!("Parameter {name} is missing or null"))
}

/// The field loop of every request type (see the module doc): reads each known key in turn,
/// checks nulls when every parameter has been seen once, then fills the parameters that never
/// came. Returns one value per parameter, in the declared order.
fn decode(root: &Json, params: &[Param]) -> Result<Vec<Option<Val>>, BodyError> {
    let mut slots: Vec<Option<Option<Val>>> = params.iter().map(|_| None).collect();
    let mut built = false;
    for (name, value) in fields(root)? {
        let Some(i) = params.iter().position(|p| p.name == name) else {
            return Err(unknown(name));
        };
        slots[i] = Some(read(params[i].kind, value)?);
        if !built && slots.iter().all(Option::is_some) {
            for (param, slot) in params.iter().zip(&slots) {
                if matches!(slot, Some(None)) && !param.nullable {
                    return Err(null_or_missing(param.name));
                }
            }
            built = true;
        }
    }
    params
        .iter()
        .zip(slots)
        .map(|(param, slot)| match slot {
            None => missing(param),
            Some(None) if param.nullable => Ok(None),
            // a `null` into a non-null field (a late one, after the build, is outside the
            // signed boundary: the legacy keeps it)
            Some(None) => Err(null_or_missing(param.name)),
            Some(value) => Ok(value),
        })
        .collect()
}

// Accessors over the values `decode` returns; the kinds always match their `Param`.

fn string(v: &mut Option<Val>) -> String {
    match v.take() {
        Some(Val::Str(s)) => s,
        _ => String::new(),
    }
}

fn boolean(v: &mut Option<Val>) -> bool {
    matches!(v.take(), Some(Val::Bool(true)))
}

fn int(v: &mut Option<Val>) -> i32 {
    match v.take() {
        Some(Val::Int(i)) => i,
        _ => 0,
    }
}

fn uuid(v: &mut Option<Val>) -> Option<Uuid> {
    match v.take() {
        Some(Val::Uuid(u)) => Some(u),
        _ => None,
    }
}

fn date(v: &mut Option<Val>) -> Option<JavaLocalDate> {
    match v.take() {
        Some(Val::Date(d)) => Some(d),
        _ => None,
    }
}

fn uuid_list(v: &mut Option<Val>) -> Vec<Option<Uuid>> {
    match v.take() {
        Some(Val::UuidList(l)) => l,
        _ => Vec::new(),
    }
}

/// Non-null fields: `decode` has already refused a `null` or a missing value.
fn required_uuid(v: &mut Option<Val>, name: &str) -> Result<Uuid, BodyError> {
    uuid(v).ok_or_else(|| null_or_missing(name))
}

fn required_date(v: &mut Option<Val>, name: &str) -> Result<JavaLocalDate, BodyError> {
    date(v).ok_or_else(|| null_or_missing(name))
}

const DISH: [Param; 10] = [
    p("name", Kind::Str),
    with_default("description", Kind::Str),
    with_default("isVegetarian", Kind::Bool),
    with_default("isHalal", Kind::Bool),
    with_default("hasNuts", Kind::Bool),
    with_default("hasSeafood", Kind::Bool),
    with_default("hasPork", Kind::Bool),
    with_default("hasBeef", Kind::Bool),
    with_default("isGlutenFree", Kind::Bool),
    with_default("isLactoseFree", Kind::Bool),
];

/// `NewDish` and `UpdatedDish` (`domain/Dish.kt`, `routes/Dishes.kt:23`).
pub fn dish(root: &Json) -> Result<NewDish, BodyError> {
    let mut v = decode(root, &DISH)?;
    Ok(NewDish {
        name: string(&mut v[0]),
        description: string(&mut v[1]),
        is_vegetarian: boolean(&mut v[2]),
        is_halal: boolean(&mut v[3]),
        has_nuts: boolean(&mut v[4]),
        has_seafood: boolean(&mut v[5]),
        has_pork: boolean(&mut v[6]),
        has_beef: boolean(&mut v[7]),
        is_gluten_free: boolean(&mut v[8]),
        is_lactose_free: boolean(&mut v[9]),
    })
}

const MENU: [Param; 2] = [p("name", Kind::Str), p("dishesUuids", Kind::UuidList)];

/// `NewMenuWithDishesUuid` and `UpdatedMenu` (`domain/MenuWithDishesUuid.kt`, `routes/Menus.kt:24`).
pub fn menu(root: &Json) -> Result<NewMenuWithDishesUuid, BodyError> {
    let mut v = decode(root, &MENU)?;
    Ok(NewMenuWithDishesUuid {
        name: string(&mut v[0]),
        dishes_uuids: uuid_list(&mut v[1]),
    })
}

const SCHEDULE: [Param; 3] = [
    p("menuUuid", Kind::Uuid),
    p("date", Kind::Date),
    p("officeUuid", Kind::Uuid),
];

/// `NewSchedule` and `UpdatedSchedule` (`domain/Schedule.kt`, `routes/Schedules.kt:29`).
pub fn schedule(root: &Json) -> Result<NewSchedule, BodyError> {
    let mut v = decode(root, &SCHEDULE)?;
    Ok(NewSchedule {
        menu_uuid: required_uuid(&mut v[0], "menuUuid")?,
        date: required_date(&mut v[1], "date")?,
        office_uuid: required_uuid(&mut v[2], "officeUuid")?,
    })
}

const RECURRENT_SCHEDULE: [Param; 4] = [
    p("menuUuid", Kind::Uuid),
    p("officeUuid", Kind::Uuid),
    p("repetitionDays", Kind::Int),
    p("nextDate", Kind::Date),
];

/// `NewRecurrentSchedule` and `UpdatedRecurrentSchedule` (`domain/RecurrentSchedule.kt`,
/// `routes/RecurrentSchedules.kt:25`).
pub fn recurrent_schedule(root: &Json) -> Result<NewRecurrentSchedule, BodyError> {
    let mut v = decode(root, &RECURRENT_SCHEDULE)?;
    Ok(NewRecurrentSchedule {
        menu_uuid: required_uuid(&mut v[0], "menuUuid")?,
        office_uuid: required_uuid(&mut v[1], "officeUuid")?,
        repetition_days: int(&mut v[2]),
        next_date: required_date(&mut v[3], "nextDate")?,
    })
}

const NEW_USER: [Param; 4] = [
    p("name", Kind::Str),
    p("emailAddress", Kind::Str),
    nullable("officeUuid", Kind::Uuid),
    with_default("optOutLunches", Kind::Bool),
];

/// `NewUser` (`domain/User.kt`).
pub fn new_user(root: &Json) -> Result<NewUser, BodyError> {
    let mut v = decode(root, &NEW_USER)?;
    Ok(NewUser {
        name: string(&mut v[0]),
        email_address: string(&mut v[1]),
        office_uuid: uuid(&mut v[2]),
        opt_out_lunches: boolean(&mut v[3]),
    })
}

const UPDATED_USER: [Param; 2] = [
    nullable("officeUuid", Kind::Uuid),
    with_default("optOutLunches", Kind::Bool),
];

/// `UpdatedUser` (`routes/Users.kt:27`).
pub fn updated_user(root: &Json) -> Result<UpdatedUser, BodyError> {
    let mut v = decode(root, &UPDATED_USER)?;
    Ok(UpdatedUser {
        office_uuid: uuid(&mut v[0]),
        opt_out_lunches: boolean(&mut v[1]),
    })
}

const NEW_ATTENDANCE: [Param; 3] = [
    p("scheduleUuid", Kind::Uuid),
    p("userUuid", Kind::Uuid),
    p("isAttending", Kind::Bool),
];

/// `NewAttendance` (`domain/Attendance.kt`).
pub fn new_attendance(root: &Json) -> Result<NewAttendance, BodyError> {
    let mut v = decode(root, &NEW_ATTENDANCE)?;
    Ok(NewAttendance {
        schedule_uuid: required_uuid(&mut v[0], "scheduleUuid")?,
        user_uuid: required_uuid(&mut v[1], "userUuid")?,
        is_attending: boolean(&mut v[2]),
    })
}

const UPDATED_ATTENDANCE: [Param; 1] = [p("isAttending", Kind::Bool)];

/// `UpdatedAttendance` (`routes/Attendances.kt:23`).
pub fn updated_attendance(root: &Json) -> Result<UpdatedAttendance, BodyError> {
    let mut v = decode(root, &UPDATED_ATTENDANCE)?;
    Ok(UpdatedAttendance {
        is_attending: boolean(&mut v[0]),
    })
}

const UPDATED_EXTERNAL_ATTENDANCE: [Param; 1] = [p("attendancesCount", Kind::Int)];

/// `UpdatedExternalAttendance` (`routes/ExternalAttendances.kt:16`).
pub fn updated_external_attendance(root: &Json) -> Result<UpdatedExternalAttendance, BodyError> {
    let mut v = decode(root, &UPDATED_EXTERNAL_ATTENDANCE)?;
    Ok(UpdatedExternalAttendance {
        attendances_count: int(&mut v[0]),
    })
}
