//! Scheduled jobs (U-05, U-08, U-09), driven by `croner` and a tokio loop in Europe/Amsterdam
//! (ADR-002 amendment 2): `cron` (the Quartz expression and the loop, shared) and one module per job.

pub mod cron;
pub mod monthly_report;
pub mod recurrent_schedules;
pub mod slack_reminders;
