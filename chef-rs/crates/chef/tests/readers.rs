//! U-00d2b: the body readers and the 13 other request types against the JVM oracle (kind
//! `jackson`: Jackson 2.23.0 with jsr310 and the Kotlin module, as Ktor builds the mapper).

#![allow(clippy::unwrap_used, clippy::expect_used)] // test binary: panics are the failure signal

use chef::domain::dates::JavaLocalDate;
use chef::http::json::{Json, Source, parse_root};
use chef::http::requests::{
    new_attendance, new_dish, new_menu, new_recurrent_schedule, new_schedule, new_user,
    updated_attendance, updated_dish, updated_external_attendance, updated_menu,
    updated_recurrent_schedule, updated_schedule, updated_user,
};
use serde_json::{Value, json};
use uuid::Uuid;

fn oracle_jackson() -> Vec<Value> {
    let p = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/jvm/jvm-oracle.json"
    );
    let all: Vec<Value> = serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap();
    all.into_iter().filter(|c| c["kind"] == "jackson").collect()
}

/// Jackson writes a `LocalDate` as `[y, m, d]` and a UUID in lower case.
fn d(date: JavaLocalDate) -> Value {
    json!([date.year, date.month, date.day])
}

fn u(uuid: Uuid) -> Value {
    json!(uuid.to_string())
}

fn uo(uuid: Option<Uuid>) -> Value {
    uuid.map_or(Value::Null, u)
}

/// Decodes `root` as the legacy class and writes it as Jackson writes the data class.
fn decode_as(class: &str, root: &Json) -> Option<Option<Value>> {
    let short = class.rsplit('.').next().unwrap();
    let v = match short {
        "NewDish" | "UpdatedDish" => if short == "NewDish" { new_dish(root) } else { updated_dish(root) }.ok().map(|x| {
            json!({"name": x.name, "description": x.description, "isVegetarian": x.is_vegetarian,
                   "isHalal": x.is_halal, "hasNuts": x.has_nuts, "hasSeafood": x.has_seafood,
                   "hasPork": x.has_pork, "hasBeef": x.has_beef, "isGlutenFree": x.is_gluten_free,
                   "isLactoseFree": x.is_lactose_free})
        }),
        "NewMenuWithDishesUuid" | "UpdatedMenu" => if short == "UpdatedMenu" { updated_menu(root) } else { new_menu(root) }.ok().map(|x| {
            json!({"name": x.name, "dishesUuids": x.dishes_uuids.into_iter().map(uo).collect::<Vec<_>>()})
        }),
        "NewSchedule" | "UpdatedSchedule" => if short == "NewSchedule" { new_schedule(root) } else { updated_schedule(root) }.ok().map(|x| {
            json!({"menuUuid": u(x.menu_uuid), "date": d(x.date), "officeUuid": u(x.office_uuid)})
        }),
        "NewRecurrentSchedule" | "UpdatedRecurrentSchedule" => if short == "NewRecurrentSchedule" { new_recurrent_schedule(root) } else { updated_recurrent_schedule(root) }.ok().map(|x| {
            json!({"menuUuid": u(x.menu_uuid), "officeUuid": u(x.office_uuid),
                   "repetitionDays": x.repetition_days, "nextDate": d(x.next_date)})
        }),
        "NewUser" => new_user(root).ok().map(|x| {
            json!({"name": x.name, "emailAddress": x.email_address,
                   "officeUuid": uo(x.office_uuid), "optOutLunches": x.opt_out_lunches})
        }),
        "UpdatedUser" => updated_user(root)
            .ok()
            .map(|x| json!({"officeUuid": uo(x.office_uuid), "optOutLunches": x.opt_out_lunches})),
        "NewAttendance" => new_attendance(root).ok().map(|x| {
            json!({"scheduleUuid": u(x.schedule_uuid), "userUuid": u(x.user_uuid),
                   "isAttending": x.is_attending})
        }),
        "UpdatedAttendance" => updated_attendance(root)
            .ok()
            .map(|x| json!({"isAttending": x.is_attending})),
        "UpdatedExternalAttendance" => updated_external_attendance(root)
            .ok()
            .map(|x| json!({"attendancesCount": x.attendances_count})),
        _ => return None, // the office types are U-00d2a's (tests/body.rs)
    };
    Some(v)
}

/// The nullable fields of the 13 types: a `null` there is a value, not a late `null`.
const NULLABLE: [&str; 1] = ["officeUuid"];

/// A legacy value holding `null` in a non-null field: a late `null` after the build, outside
/// the signed boundary (`parity.md`).
fn late_null(class: &str, want: &Value) -> bool {
    let nullable = |k: &str| NULLABLE.contains(&k) && class.ends_with("User");
    want.as_object()
        .is_some_and(|o| o.iter().any(|(k, v)| v.is_null() && !nullable(k)))
}

#[test]
fn oracle_jackson_thirteen_types() {
    let (mut checked, mut late, mut wrong) = (0, 0, Vec::new());
    for c in oracle_jackson() {
        let class = c["class"].as_str().unwrap();
        if class.ends_with("Office") {
            continue; // U-00d2a's (tests/body.rs)
        }
        let input = c["input"].as_str().unwrap();
        let parsed = parse_root(input.as_bytes(), Source::Bytes);
        let got = match &parsed {
            Ok(Json::Null) => Some(Some(Value::Null)),
            Ok(root) => decode_as(class, root),
            Err(_) => Some(None),
        };
        let Some(got) = got else { continue };
        checked += 1;
        let mut want = c["ok"].as_bool().unwrap().then(|| c["value"].clone());
        if want.as_ref().is_some_and(|w| late_null(class, w)) {
            late += 1;
            want = None;
        }
        if got != want {
            wrong.push(format!("{class} {input:?}: got {got:?}, legacy {want:?}"));
        }
    }
    assert!(
        wrong.is_empty(),
        "{} of {checked} differ:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
    assert_eq!(checked, 596, "every jackson case of the 13 types");
    assert_eq!(
        late, 6,
        "only late values that decode to null in a non-null field are outside the boundary"
    );
}
