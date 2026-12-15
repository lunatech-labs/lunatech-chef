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
use super::readers::read_string;
use crate::domain::requests::{NewOffice, UpdatedOffice};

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
