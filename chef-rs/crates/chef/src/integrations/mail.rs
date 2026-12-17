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
    transport: AsyncSmtpTransport<Tokio1Executor>,
}

impl SmtpMailer {
    /// `MailerBuilder.withSMTPServer(host, port, user, password)` (`MRJob.kt:62-69`).
    pub fn new(host: &str, port: u16, user: &str, password: &str) -> Result<SmtpMailer, MailError> {
        let tls = TlsParameters::new(host.to_owned()).map_err(|e| MailError(e.to_string()))?;
        let transport = AsyncSmtpTransport::<Tokio1Executor>::builder_dangerous(host)
            .port(port)
            .tls(Tls::Opportunistic(tls))
            .credentials(Credentials::new(user.to_owned(), password.to_owned()))
            .authentication(vec![Mechanism::Login, Mechanism::Plain])
            .build();
        Ok(SmtpMailer { transport })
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
            self.transport
                .send(message)
                .await
                .map(|_| ())
                .map_err(|e| MailError(e.to_string()))
        })
    }
}
