//! The SMTP session of the monthly mail (ADR-002: `lettre`, the only place that names it). The
//! legacy's mailer (simple-java-mail on Jakarta Mail, `MRJob.kt:62-71`) is described by
//! `tests/fixtures/jvm/oracle-mail.jsh`: **STARTTLS is used when the server advertises it, and a
//! refusal fails the send** (no fallback to plain); otherwise the session is plain; the
//! authentication is **`AUTH LOGIN`** (the server also offered `PLAIN`).

use lettre::message::header::ContentType;
use lettre::message::{Attachment, Mailbox, MultiPart, SinglePart};
use lettre::transport::smtp::authentication::{Credentials, Mechanism};
use lettre::transport::smtp::client::{Tls, TlsParameters};
use lettre::{AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor};

use crate::domain::BoxFuture;
use crate::domain::mail::{Mail, MailError, Mailer};

pub struct SmtpMailer {
    host: String,
    port: u16,
    user: String,
    password: String,
}

impl SmtpMailer {
    /// `MailerBuilder.withSMTPServer(host, port, user, password)` (`MRJob.kt:62-69`). Like the
    /// legacy, which builds its mailer inside the job, nothing is checked or connected here: a
    /// host that is not a name only fails the run that sends (a logged error), never the start.
    pub fn new(host: &str, port: u16, user: &str, password: &str) -> SmtpMailer {
        SmtpMailer {
            host: host.to_owned(),
            port,
            user: user.to_owned(),
            password: password.to_owned(),
        }
    }

    fn transport(&self) -> Result<AsyncSmtpTransport<Tokio1Executor>, MailError> {
        let tls = TlsParameters::new(self.host.clone()).map_err(|e| MailError(e.to_string()))?;
        Ok(
            AsyncSmtpTransport::<Tokio1Executor>::builder_dangerous(&self.host)
                .port(self.port)
                .tls(Tls::Opportunistic(tls))
                .credentials(Credentials::new(self.user.clone(), self.password.clone()))
                .authentication(vec![Mechanism::Login, Mechanism::Plain])
                .build(),
        )
    }
}

fn message(mail: &Mail) -> Result<Message, MailError> {
    let err = |e: &dyn std::fmt::Display| MailError(e.to_string());
    let from: Mailbox = mail.from.parse().map_err(|e| err(&e))?;
    let mut builder = Message::builder().from(from).subject(mail.subject.clone());
    for to in &mail.to {
        let address = to.parse().map_err(|e| err(&e))?;
        builder = builder.to(Mailbox::new(Some(mail.to_name.clone()), address));
    }
    let content_type = ContentType::parse(&mail.attachment.content_type).map_err(|e| err(&e))?;
    builder
        .multipart(
            MultiPart::mixed()
                .singlepart(SinglePart::plain(mail.text.clone()))
                .singlepart(
                    Attachment::new(mail.attachment.file_name.clone())
                        .body(mail.attachment.bytes.clone(), content_type),
                ),
        )
        .map_err(|e| err(&e))
}

impl Mailer for SmtpMailer {
    fn send<'a>(&'a self, mail: &'a Mail) -> BoxFuture<'a, Result<(), MailError>> {
        Box::pin(async move {
            let message = message(mail)?;
            self.transport()?
                .send(message)
                .await
                .map(|_| ())
                .map_err(|e| MailError(e.to_string()))
        })
    }
}
