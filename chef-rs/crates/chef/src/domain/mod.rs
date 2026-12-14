//! Pure domain code: types and rules. No framework crate (checked by `tests/architecture.rs`).

pub mod clock;
pub mod dates;

use std::future::Future;
use std::pin::Pin;

/// The async trait shape of the whole project (`async-trait` is not an approved crate).
/// A trait method returns `BoxFuture<'_, T>`, and the implementation is held as
/// `Arc<dyn Trait + Send + Sync>` in the application state.
/// `TokenVerifier` (U-00c), `Mailer` (U-08) and `SlackApi` (U-09) copy this shape.
pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;
