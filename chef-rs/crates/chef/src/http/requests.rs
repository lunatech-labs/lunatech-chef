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
    NewUser, UpdatedAttendance, UpdatedDish, UpdatedExternalAttendance, UpdatedMenu, UpdatedOffice,
    UpdatedRecurrentSchedule, UpdatedSchedule, UpdatedUser,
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
/// primitive; else the object cannot be built (`KotlinValueInstantiator.kt:60-103`). The defaults
/// are why a partial update resets the fields it does not send (known defect D-1-12, kept).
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
fn decode<const N: usize>(root: &Json, params: &[Param; N]) -> Result<[Option<Val>; N], BodyError> {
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
        .collect::<Result<Vec<_>, _>>()?
        .try_into()
        .map_err(|_| BodyError::Convert("parameter count".into()))
}

// Accessors over the values `decode` returns. Each decoder destructures `decode`'s array in the
// order of its `Param` table, so a field can only meet its own kind.

fn string(v: Option<Val>) -> String {
    match v {
        Some(Val::Str(s)) => s,
        _ => String::new(),
    }
}

fn boolean(v: Option<Val>) -> bool {
    matches!(v, Some(Val::Bool(true)))
}

fn int(v: Option<Val>) -> i32 {
    match v {
        Some(Val::Int(i)) => i,
        _ => 0,
    }
}

fn uuid(v: Option<Val>) -> Option<Uuid> {
    match v {
        Some(Val::Uuid(u)) => Some(u),
        _ => None,
    }
}

fn uuid_list(v: Option<Val>) -> Vec<Option<Uuid>> {
    match v {
        Some(Val::UuidList(l)) => l,
        _ => Vec::new(),
    }
}

/// Non-null fields: `decode` has already refused a `null` or a missing value.
fn required_uuid(v: Option<Val>, name: &str) -> Result<Uuid, BodyError> {
    uuid(v).ok_or_else(|| null_or_missing(name))
}

fn required_date(v: Option<Val>, name: &str) -> Result<JavaLocalDate, BodyError> {
    match v {
        Some(Val::Date(d)) => Ok(d),
        _ => Err(null_or_missing(name)),
    }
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

fn dish(root: &Json) -> Result<NewDish, BodyError> {
    let [
        name,
        description,
        veg,
        halal,
        nuts,
        seafood,
        pork,
        beef,
        gluten,
        lactose,
    ] = decode(root, &DISH)?;
    Ok(NewDish {
        name: string(name),
        description: string(description),
        is_vegetarian: boolean(veg),
        is_halal: boolean(halal),
        has_nuts: boolean(nuts),
        has_seafood: boolean(seafood),
        has_pork: boolean(pork),
        has_beef: boolean(beef),
        is_gluten_free: boolean(gluten),
        is_lactose_free: boolean(lactose),
    })
}

/// `call.receive<NewDish>()` (`Dishes.kt:48`, `domain/Dish.kt`).
pub fn new_dish(root: &Json) -> Result<NewDish, BodyError> {
    dish(root)
}

/// `call.receive<UpdatedDish>()` (`Dishes.kt:72`, `routes/Dishes.kt:23`).
pub fn updated_dish(root: &Json) -> Result<UpdatedDish, BodyError> {
    dish(root)
}

const MENU: [Param; 2] = [p("name", Kind::Str), p("dishesUuids", Kind::UuidList)];

fn menu(root: &Json) -> Result<NewMenuWithDishesUuid, BodyError> {
    let [name, dishes] = decode(root, &MENU)?;
    Ok(NewMenuWithDishesUuid {
        name: string(name),
        dishes_uuids: uuid_list(dishes),
    })
}

/// `call.receive<NewMenuWithDishesUuid>()` (`Menus.kt:41`).
pub fn new_menu(root: &Json) -> Result<NewMenuWithDishesUuid, BodyError> {
    menu(root)
}

/// `call.receive<UpdatedMenu>()` (`Menus.kt:71`, `routes/Menus.kt:24`).
pub fn updated_menu(root: &Json) -> Result<UpdatedMenu, BodyError> {
    menu(root)
}

const SCHEDULE: [Param; 3] = [
    p("menuUuid", Kind::Uuid),
    p("date", Kind::Date),
    p("officeUuid", Kind::Uuid),
];

fn schedule(root: &Json) -> Result<NewSchedule, BodyError> {
    let [menu, date, office] = decode(root, &SCHEDULE)?;
    Ok(NewSchedule {
        menu_uuid: required_uuid(menu, "menuUuid")?,
        date: required_date(date, "date")?,
        office_uuid: required_uuid(office, "officeUuid")?,
    })
}

/// `call.receive<NewSchedule>()` (`Schedules.kt:51`).
pub fn new_schedule(root: &Json) -> Result<NewSchedule, BodyError> {
    schedule(root)
}

/// `call.receive<UpdatedSchedule>()` (`Schedules.kt:97`, `routes/Schedules.kt:29`).
pub fn updated_schedule(root: &Json) -> Result<UpdatedSchedule, BodyError> {
    schedule(root)
}

const RECURRENT_SCHEDULE: [Param; 4] = [
    p("menuUuid", Kind::Uuid),
    p("officeUuid", Kind::Uuid),
    p("repetitionDays", Kind::Int),
    p("nextDate", Kind::Date),
];

fn recurrent_schedule(root: &Json) -> Result<NewRecurrentSchedule, BodyError> {
    let [menu, office, days, next] = decode(root, &RECURRENT_SCHEDULE)?;
    Ok(NewRecurrentSchedule {
        menu_uuid: required_uuid(menu, "menuUuid")?,
        office_uuid: required_uuid(office, "officeUuid")?,
        repetition_days: int(days),
        next_date: required_date(next, "nextDate")?,
    })
}

/// `call.receive<NewRecurrentSchedule>()` (`RecurrentSchedules.kt:43`).
pub fn new_recurrent_schedule(root: &Json) -> Result<NewRecurrentSchedule, BodyError> {
    recurrent_schedule(root)
}

/// `call.receive<UpdatedRecurrentSchedule>()` (`RecurrentSchedules.kt:67`).
pub fn updated_recurrent_schedule(root: &Json) -> Result<UpdatedRecurrentSchedule, BodyError> {
    recurrent_schedule(root)
}

const NEW_USER: [Param; 4] = [
    p("name", Kind::Str),
    p("emailAddress", Kind::Str),
    nullable("officeUuid", Kind::Uuid),
    with_default("optOutLunches", Kind::Bool),
];

/// `call.receive<NewUser>()` (`Users.kt:46`, `domain/User.kt`).
pub fn new_user(root: &Json) -> Result<NewUser, BodyError> {
    let [name, email, office, opt_out] = decode(root, &NEW_USER)?;
    Ok(NewUser {
        name: string(name),
        email_address: string(email),
        office_uuid: uuid(office),
        opt_out_lunches: boolean(opt_out),
    })
}

const UPDATED_USER: [Param; 2] = [
    nullable("officeUuid", Kind::Uuid),
    with_default("optOutLunches", Kind::Bool),
];

/// `call.receive<UpdatedUser>()` (`Users.kt:77`, `routes/Users.kt:27`).
pub fn updated_user(root: &Json) -> Result<UpdatedUser, BodyError> {
    let [office, opt_out] = decode(root, &UPDATED_USER)?;
    Ok(UpdatedUser {
        office_uuid: uuid(office),
        opt_out_lunches: boolean(opt_out),
    })
}

const NEW_ATTENDANCE: [Param; 3] = [
    p("scheduleUuid", Kind::Uuid),
    p("userUuid", Kind::Uuid),
    p("isAttending", Kind::Bool),
];

/// `call.receive<NewAttendance>()` (`Attendances.kt:34`, `domain/Attendance.kt`).
pub fn new_attendance(root: &Json) -> Result<NewAttendance, BodyError> {
    let [schedule, user, attending] = decode(root, &NEW_ATTENDANCE)?;
    Ok(NewAttendance {
        schedule_uuid: required_uuid(schedule, "scheduleUuid")?,
        user_uuid: required_uuid(user, "userUuid")?,
        is_attending: boolean(attending),
    })
}

const UPDATED_ATTENDANCE: [Param; 1] = [p("isAttending", Kind::Bool)];

/// `call.receive<UpdatedAttendance>()` (`Attendances.kt:50`, `routes/Attendances.kt:23`).
pub fn updated_attendance(root: &Json) -> Result<UpdatedAttendance, BodyError> {
    let [attending] = decode(root, &UPDATED_ATTENDANCE)?;
    Ok(UpdatedAttendance {
        is_attending: boolean(attending),
    })
}

const UPDATED_EXTERNAL_ATTENDANCE: [Param; 1] = [p("attendancesCount", Kind::Int)];

/// `call.receive<UpdatedExternalAttendance>()` (`ExternalAttendances.kt:33`).
pub fn updated_external_attendance(root: &Json) -> Result<UpdatedExternalAttendance, BodyError> {
    let [count] = decode(root, &UPDATED_EXTERNAL_ATTENDANCE)?;
    Ok(UpdatedExternalAttendance {
        attendances_count: int(count),
    })
}
