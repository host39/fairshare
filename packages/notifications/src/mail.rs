use std::fmt::Write;
use std::time::Duration;

use fairshare_core::ports::notifier::Notification;
use fairshare_core::{BoxError, DomainError, DomainResult};
use lettre::message::{Mailbox, MultiPart};
use lettre::{AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor};

/// Sends notifications by email.
pub struct Mailer {
    app: String,
    from: Mailbox,
    reply_to: Option<Mailbox>,
    /// `None` writes to the log instead, for development.
    transport: Option<AsyncSmtpTransport<Tokio1Executor>>,
}

impl Mailer {
    /// A mailer for `app`. It connects to the server at `url`, such as
    /// `smtps://user:password@mail.example.com`, on the first email. Without one it only logs.
    pub fn new(
        app: String,
        from: &str,
        reply_to: Option<&str>,
        url: Option<(&str, Duration)>,
    ) -> DomainResult<Self> {
        let mailbox = |text: &str| {
            text.parse::<Mailbox>()
                .map_err(|error| DomainError::internal("notifications.mail.address.invalid", error))
        };
        let transport = match url {
            None => None,
            Some((url, timeout)) => {
                // The library's error can quote the URL with its password.
                let builder =
                    AsyncSmtpTransport::<Tokio1Executor>::from_url(url).map_err(|_| {
                        DomainError::internal(
                            "notifications.mail.url.invalid",
                            "AUTH_SMTP_URL is not accepted",
                        )
                    })?;
                Some(builder.timeout(Some(timeout)).build())
            }
        };
        Ok(Self {
            app,
            from: mailbox(from)?,
            reply_to: reply_to.map(mailbox).transpose()?,
            transport,
        })
    }

    pub(crate) async fn send(&self, notification: &Notification) -> Result<(), BoxError> {
        let Some(to) = &notification.email else {
            return Ok(());
        };
        let Some(transport) = &self.transport else {
            tracing::info!(
                kind = notification.kind,
                subject = notification.subject,
                link = notification.link,
                "notifications.mail.logged"
            );
            return Ok(());
        };
        let mut message = Message::builder()
            .from(self.from.clone())
            .to(to.parse()?)
            .subject(&notification.subject);
        if let Some(reply_to) = &self.reply_to {
            message = message.reply_to(reply_to.clone());
        }
        let body = MultiPart::alternative_plain_html(text(notification), self.html(notification));
        transport.send(message.multipart(body)?).await?;
        Ok(())
    }

    fn html(&self, notification: &Notification) -> String {
        let app = escape(&self.app);
        let mut rows = String::new();
        let mut row = |style: &str, content: &str| {
            let _ = writeln!(rows, r#"<tr><td style="{style}">{content}</td></tr>"#);
        };
        row(
            "font-size:20px;font-weight:700;color:#00796B;padding-bottom:16px",
            &app,
        );
        if !notification.name.is_empty() {
            let greeting = format!("Hi {},", escape(&notification.name));
            row("padding-bottom:12px", &greeting);
        }
        for line in &notification.lines {
            row(
                "padding-bottom:12px;font-size:15px;line-height:1.5",
                &escape(line),
            );
        }
        if !notification.link.is_empty() {
            let link = escape(&notification.link);
            let style = "background:#00796B;color:#ffffff;text-decoration:none;padding:12px 20px;\
                         border-radius:10px;display:inline-block;font-weight:600";
            let button = format!(r#"<a href="{link}" style="{style}">Open {app}</a>"#);
            row("padding-top:8px", &button);
        }
        format!(
            r#"<!doctype html>
<html><body style="margin:0;background:#f4f7f6;font-family:-apple-system,Segoe UI,Roboto,Helvetica,Arial,sans-serif;color:#1b2b28">
<table role="presentation" width="100%" cellpadding="0" cellspacing="0"><tr><td align="center" style="padding:32px 16px">
<table role="presentation" width="100%" cellpadding="0" cellspacing="0" style="max-width:520px;background:#ffffff;border-radius:16px;padding:32px">
{rows}</table></td></tr></table></body></html>
"#
        )
    }
}

fn text(notification: &Notification) -> String {
    let mut text = String::new();
    if !notification.name.is_empty() {
        let _ = write!(text, "Hi {},\n\n", notification.name);
    }
    for line in &notification.lines {
        let _ = write!(text, "{line}\n\n");
    }
    if !notification.link.is_empty() {
        let _ = writeln!(text, "{}", notification.link);
    }
    text
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn notification() -> Notification {
        Notification {
            kind: "expense",
            email: Some("ben@example.com".to_owned()),
            person: None,
            account: None,
            name: "<b>Ben</b>".to_owned(),
            subject: "Dinner".to_owned(),
            lines: vec!["Ada added \"Dinner\" & more.".to_owned()],
            link: "https://fairshare.example/?a=1&b='2'".to_owned(),
        }
    }

    #[tokio::test]
    async fn writes_text_and_escaped_html() -> Result<(), BoxError> {
        let app = "Fair<share>".to_owned();
        let mailer = Mailer::new(app, "Fairshare <no-reply@example.com>", None, None)?;
        let html = mailer.html(&notification());
        assert!(html.contains("Hi &lt;b&gt;Ben&lt;/b&gt;,"));
        assert!(html.contains("Ada added &quot;Dinner&quot; &amp; more."));
        assert!(html.contains(r#"href="https://fairshare.example/?a=1&amp;b=&#39;2&#39;""#));
        assert!(html.contains("Open Fair&lt;share&gt;"));
        assert_eq!(
            text(&notification()),
            "Hi <b>Ben</b>,\n\nAda added \"Dinner\" & more.\n\nhttps://fairshare.example/?a=1&b='2'\n"
        );
        mailer.send(&notification()).await
    }

    #[tokio::test]
    async fn never_repeats_a_refused_url() {
        let url = Some(("smtp//user:hunter2@mail", Duration::from_secs(1)));
        let refused = Mailer::new("Fairshare".to_owned(), "a@example.com", None, url);
        let error = refused.err().map(|error| format!("{error:?}"));
        assert!(error.is_some_and(|error| !error.contains("hunter2")));
    }
}
