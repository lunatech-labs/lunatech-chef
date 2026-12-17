//! Scheduled jobs (U-05, U-08, U-09), driven by `croner` and a tokio loop in Europe/Amsterdam
//! (ADR-002 amendment 2). Empty in U-00a.

pub mod cron;
pub mod recurrent_schedules;
