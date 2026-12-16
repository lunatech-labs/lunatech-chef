//! `domain/Dish.kt`: a dish as the service holds it. Plain data; the wire shape is
//! `http::dishes`' job.

use uuid::Uuid;

/// A row of `dishes`. All columns are NOT NULL (V2), so there is no `Option`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dish {
    pub uuid: Uuid,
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
    pub is_deleted: bool,
}
