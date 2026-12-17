//! Pure domain code: types and rules. No framework crate (checked by `tests/architecture.rs`).

pub mod attendance;
pub mod auth;
pub mod clock;
pub mod dates;
pub mod dish;
pub mod mail;
pub mod menu;
pub mod office;
pub mod recurrent_schedule;
pub mod report;
pub mod requests;
pub mod schedule;
pub mod slack;
pub mod user;

use std::future::Future;
use std::pin::Pin;

/// The async trait shape of the whole project (`async-trait` is not an approved crate).
/// A trait method returns `BoxFuture<'_, T>`, and the implementation is held as
/// `Arc<dyn Trait + Send + Sync>` by whoever uses it (the application state for a route, the job for a job).
/// `TokenVerifier` (U-00c), `Mailer` (U-08) and `SlackApi` (U-09) copy this shape.
pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

#[cfg(test)]
mod tests {
    use super::BoxFuture;
    use std::sync::Arc;

    /// The pattern later traits copy: object-safe, `Send`, held behind `Arc<dyn ...>`.
    trait Greeter: Send + Sync {
        fn greet<'a>(&'a self, name: &'a str) -> BoxFuture<'a, String>;
    }

    struct Hello;

    impl Greeter for Hello {
        fn greet<'a>(&'a self, name: &'a str) -> BoxFuture<'a, String> {
            Box::pin(async move { format!("hello {name}") })
        }
    }

    fn assert_send<T: Send>(_: &T) {}

    #[test]
    fn async_trait_pattern_is_object_safe_and_send() {
        let g: Arc<dyn Greeter + Send + Sync> = Arc::new(Hello);
        let fut = g.greet("chef");
        assert_send(&fut);
        let out = futures_lite_block_on(fut);
        assert_eq!(out, "hello chef");
    }

    /// Minimal executor for a future that never waits (no tokio in domain).
    fn futures_lite_block_on<F: std::future::Future>(f: F) -> F::Output {
        use std::task::{Context, Poll, Waker};
        let mut f = std::pin::pin!(f);
        let mut cx = Context::from_waker(Waker::noop());
        loop {
            if let Poll::Ready(v) = f.as_mut().poll(&mut cx) {
                return v;
            }
        }
    }
}
