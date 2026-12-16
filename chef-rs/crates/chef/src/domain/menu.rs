//! `domain/MenuWithDishesUuid.kt`, `domain/MenuName.kt`: a menu as the service holds it. Plain data.

use uuid::Uuid;

use super::dish::Dish;

/// A menu with the uuids of its dishes (`GET /menus`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MenuWithDishesUuid {
    pub uuid: Uuid,
    pub name: String,
    pub dishes_uuids: Vec<Uuid>,
    pub is_deleted: bool,
}

/// A menu with its dishes in full (`GET /menusWithDishesInfo`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MenuWithDishes {
    pub uuid: Uuid,
    pub name: String,
    pub dishes: Vec<Dish>,
}
