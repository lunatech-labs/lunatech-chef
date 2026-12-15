//! The request types the legacy routes receive (`call.receive<T>()`), as plain data. Decoding them
//! from a body is `http::requests`' job; `store` takes them as the legacy services take
//! `routes.Updated*` (lead, 2026-12-15). Fields, names and nullability are the legacy data
//! classes'.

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
