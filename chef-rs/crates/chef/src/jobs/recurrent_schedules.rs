//! `RSJob` (`schedulers/recurrentschedules/RSJob.kt`): the weekly job that turns recurrent rules
//! into lunches. Stub: written with the parity replay, before the job itself.

use chrono::NaiveDate;
use sqlx::PgPool;

use crate::store::StoreError;

pub async fn run(_pool: &PgPool, _today: NaiveDate) -> Result<usize, StoreError> {
    Ok(0)
}
