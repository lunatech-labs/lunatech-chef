//! U-02: the 20 golden steps of the catalogue unit (dishes, menus, menus with dishes), replayed
//! through the real app: fake Keycloak (admin and normal), a schema fixture per test, the service
//! clock on the capture day of each step.

#![allow(clippy::unwrap_used, clippy::expect_used)] // test binary: panics are the failure signal

mod common;

use common::*;
use parity::outcome::{Outcome, Report};
use parity::replay::Selection;
use sqlx::PgPool;

fn outcome(r: &Report, n: u32) -> &Outcome {
    &r.steps.iter().find(|(s, _)| *s == n).unwrap().1
}

#[sqlx::test(migrations = false)]
async fn the_20_steps_of_the_catalogue_unit_match_the_golden(pool: PgPool) {
    let (r, _) = replay_through_app(pool, Selection::Unit("U-02".into()), "catalogue-replay").await;
    assert_eq!(r.steps.len(), 20, "{}", r.summary());
    assert!(r.passes(), "{}", r.summary());
    let c = r.counts();
    assert_eq!((c.differs, c.failed, c.blocked, c.deferred), (0, 0, 0, 0));
    // the signed masks, where the manifest annotates them (the lists come back in the database's
    // order for the dishes of a menu; the JVM parse text of step 35 is wording)
    for n in [30, 32, 33, 34, 107] {
        assert!(
            matches!(
                outcome(&r, n),
                Outcome::Matched | Outcome::MatchedMasked { .. }
            ),
            "step {n}: {:?}",
            outcome(&r, n)
        );
    }
    // step 35's text is the JVM's, and `decode::uuid_from_string` reproduces it exactly: a plain
    // match (the mask would let a different wording through, and none is needed)
    assert_eq!(*outcome(&r, 35), Outcome::Matched);
    // the rules the loop ran to name the dishes and the menus
    for label in [
        "dish:Tomato soup",
        "dish:Bread",
        "dish:Fish",
        "menu:Menu A",
        "menu:Menu B",
        "menu:Menu Empty",
        "menu:Menu C",
    ] {
        assert!(
            r.rules
                .iter()
                .any(|x| x.label == label && x.result == "bound 1"),
            "{label}: {:?}",
            r.rules
        );
    }
}
