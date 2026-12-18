//! `WithDoubles`: the caller's hooks with the doubles answering what the loop asks of them: the
//! mail of step 105 from the SMTP sink, a workbook answer from the dump. `before`, `after`, the
//! other triggers and `now` go to the wrapped hooks: the Slack timestamp stays on the wall clock,
//! never on the tokens' clock.

use std::time::Duration;

use serde_json::{Value, json};

use super::smtp::{SmtpSink, observe};
use super::workbook::decode_report_body;
use crate::labels::Labels;
use crate::replay::{BoxFuture, Hooks};

/// The step that observes the monthly mail (`manifest.triggers`: `monthly-report` at 105).
pub const MAIL_STEP: u32 = 105;
pub const MONTHLY_REPORT: &str = "monthly-report";

pub struct WithDoubles<'a> {
    pub inner: &'a mut dyn Hooks,
    pub smtp: Option<&'a SmtpSink>,
    /// How long `observe` waits for the mail (the job may send it after `trigger` returned).
    pub mail_deadline: Duration,
}

impl<'a> WithDoubles<'a> {
    pub fn new(inner: &'a mut dyn Hooks, smtp: Option<&'a SmtpSink>) -> WithDoubles<'a> {
        WithDoubles {
            inner,
            smtp,
            mail_deadline: Duration::from_secs(5),
        }
    }
}

impl Hooks for WithDoubles<'_> {
    fn before<'a>(
        &'a mut self,
        step: u32,
        labels: &'a mut Labels,
    ) -> BoxFuture<'a, Result<(), String>> {
        self.inner.before(step, labels)
    }

    fn after<'a>(
        &'a mut self,
        step: u32,
        labels: &'a mut Labels,
    ) -> BoxFuture<'a, Result<(), String>> {
        self.inner.after(step, labels)
    }

    /// The monthly report clears the sink first, so that `observe` sees only the mail of this
    /// run; every trigger then goes to the wrapped hooks.
    fn trigger<'a>(&'a mut self, name: &'a str) -> BoxFuture<'a, Result<(), String>> {
        if name == MONTHLY_REPORT
            && let Some(smtp) = self.smtp
        {
            smtp.clear();
        }
        self.inner.trigger(name)
    }

    /// The first message the sink gets, in the shape of `golden/E-01`; with none by the deadline
    /// the error object the capture recorded (`capture.py:530`), so a missing mail is a
    /// difference, never a quiet deferral.
    fn observe<'a>(&'a mut self, step: u32) -> BoxFuture<'a, Option<Value>> {
        let smtp = self.smtp.filter(|_| step == MAIL_STEP);
        let deadline = self.mail_deadline;
        match smtp {
            Some(smtp) => Box::pin(async move {
                Some(match smtp.wait_for_message(deadline).await {
                    Some(mail) => observe(&mail),
                    None => json!({"error": "no email reached the SMTP sink"}),
                })
            }),
            None => self.inner.observe(step),
        }
    }

    /// The dump of a report answer (base64 text of an `.xlsx`); a body that is not one is an
    /// error object, which differs from any golden workbook.
    fn workbook<'a>(&'a mut self, body: &'a [u8]) -> BoxFuture<'a, Option<Value>> {
        Box::pin(
            async move { Some(decode_report_body(body).unwrap_or_else(|e| json!({"error": e}))) },
        )
    }

    fn now(&self) -> i64 {
        self.inner.now()
    }
}
