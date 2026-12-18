//! U-03: the 17 golden steps of the users unit (`/me` and `/users`), replayed through the real
//! app: fake Keycloak (admin, normal, unverified), a schema fixture per test, the service clock on
//! the capture day of each step. Steps 74-77 send `{{office:Rotterdam}}`, which U-01's step 15
//! makes in the capture: the unit does not replay U-01, so the office is seeded by SQL and its
//! label is bound before the first step (the rule that would learn it is then skipped).

#![allow(clippy::unwrap_used, clippy::expect_used)] // test binary: panics are the failure signal

mod common;

use common::*;
use parity::outcome::{Outcome, Report};
use parity::replay::Selection;
use sqlx::PgPool;
use uuid::Uuid;

fn outcome(r: &Report, n: u32) -> &Outcome {
    &r.steps.iter().find(|(s, _)| *s == n).unwrap().1
}

fn rotterdam() -> Seed {
    Seed {
        label: "office:Rotterdam",
        uuid: Uuid::from_u128(0x3000_0000_0000_4000_8000_0000_0000_0001),
        sql: "INSERT INTO offices (uuid, city, country, is_deleted) VALUES ($1, 'Rotterdam', 'Netherlands', false)",
    }
}

#[sqlx::test(migrations = false)]
async fn the_17_steps_of_the_users_unit_match_the_golden(pool: PgPool) {
    let (r, _) = replay_through_app_seeded(
        pool,
        Selection::Unit("U-03".into()),
        "users-replay",
        &[rotterdam()],
    )
    .await;
    assert_eq!(r.steps.len(), 17, "{}", r.summary());
    assert!(r.passes(), "{}", r.summary());
    let c = r.counts();
    assert_eq!((c.differs, c.failed, c.blocked, c.deferred), (0, 0, 0, 0));
    // no step of this unit is masked: every one is a plain match
    assert_eq!(c.matched, 17, "{}", r.summary());
    for label in ["user:normal", "user:admin"] {
        assert!(
            r.rules
                .iter()
                .any(|x| x.label == label && x.result == "bound 1"),
            "{label}: {:?}",
            r.rules
        );
    }
    // the office was seeded: the rule that would learn it at step 15 is skipped, not run
    assert!(
        r.rules
            .iter()
            .any(|x| x.label == "office:Rotterdam" && x.result == "seeded"),
        "{:?}",
        r.rules
    );
    // D-1-17: the deleted user still gets their profile at step 117
    assert_eq!(*outcome(&r, 117), Outcome::Matched);
}
