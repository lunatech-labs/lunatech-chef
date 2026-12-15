//! Field readers with Jackson 2.23's coercions (U-00d2a: `String`; U-00d2b: the others), proven by
//! the JVM oracle. Each returns `Ok(None)` for a JSON `null`, so the type's decoder applies the
//! Kotlin module's null and default rules.

use super::body::BodyError;
use super::json::Json;

fn mismatch(what: &str) -> BodyError {
    BodyError::Convert(format!("Cannot deserialize value of type `{what}`"))
}

/// `StringDeserializer` (`StdDeserializer.java:1605-1669`): a string as is (no trim); a number's
/// source text; `true`/`false` as text; an object or an array is an error.
pub fn read_string(v: &Json) -> Result<Option<String>, BodyError> {
    match v {
        Json::Null => Ok(None),
        Json::String(s) => Ok(Some(s.clone())),
        Json::Number(text) => Ok(Some(text.clone())),
        Json::Bool(b) => Ok(Some(b.to_string())),
        Json::Array(_) | Json::Object(_) => Err(mismatch("java.lang.String")),
    }
}
