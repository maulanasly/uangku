//! Account email: signing up, resetting a password, and changing an address (ADR-0011).
//!
//! Links start with the configured public address, never the request's `Host` header,
//! which a stranger can set. Their token sits after the `#`, so it reaches no server log.

use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
    time::Duration,
};

use anyhow::{Context, bail};
use lettre::{
    AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor,
    message::{Mailbox, header::ContentType},
};

#[derive(Debug, Clone)]
pub struct Mail {
    pub to: String,
    pub subject: String,
    pub body: String,
}

enum Transport {
    Smtp(Box<AsyncSmtpTransport<Tokio1Executor>>, Box<Mailbox>),
    /// Writes messages to files instead of sending them: browser tests.
    Folder(PathBuf),
    Memory(Arc<Mutex<Vec<Mail>>>),
}

pub struct Mailer {
    transport: Transport,
    public_url: String,
}

impl Mailer {
    /// `None` when email is not set up. Half a setup is an error, so a typo stops the
    /// server instead of quietly leaving people without their messages.
    pub fn from_env() -> anyhow::Result<Option<Self>> {
        let var = |name: &str| {
            std::env::var(name)
                .ok()
                .map(|v| v.trim().to_string())
                .filter(|v| !v.is_empty())
        };
        let (smtp, folder) = (var("UANGKU_SMTP_URL"), var("UANGKU_MAIL_DIR"));
        if smtp.is_none() && folder.is_none() {
            return Ok(None);
        }
        let public_url =
            var("UANGKU_PUBLIC_URL").context("email needs UANGKU_PUBLIC_URL for its links")?;
        let transport = match (smtp, folder) {
            (Some(url), _) => {
                let from = var("UANGKU_MAIL_FROM").context("email needs UANGKU_MAIL_FROM")?;
                smtp_transport(&url, &from)?
            }
            (None, Some(folder)) => Transport::Folder(folder.into()),
            (None, None) => unreachable!("checked above"),
        };
        Self::new(transport, &public_url).map(Some)
    }

    /// Keeps messages in memory, for tests.
    pub fn memory(public_url: &str) -> (Self, Arc<Mutex<Vec<Mail>>>) {
        let sent = Arc::new(Mutex::new(Vec::new()));
        let mailer = Self::new(Transport::Memory(sent.clone()), public_url)
            .expect("tests use a valid address");
        (mailer, sent)
    }

    fn new(transport: Transport, public_url: &str) -> anyhow::Result<Self> {
        let public_url = public_url.trim_end_matches('/').to_string();
        if !public_url.starts_with("https://") && !public_url.starts_with("http://") {
            bail!("UANGKU_PUBLIC_URL must start with https://");
        }
        Ok(Self {
            transport,
            public_url,
        })
    }

    pub async fn send(&self, mail: Mail) -> anyhow::Result<()> {
        match &self.transport {
            Transport::Smtp(smtp, from) => {
                let message = Message::builder()
                    .from(from.as_ref().clone())
                    .to(Mailbox::new(None, mail.to.parse()?))
                    .subject(mail.subject)
                    .header(ContentType::TEXT_PLAIN)
                    .body(mail.body)?;
                smtp.send(message).await?;
            }
            Transport::Folder(folder) => {
                std::fs::create_dir_all(folder)?;
                let name = format!("{}.txt", uuid::Uuid::new_v4());
                let text = format!(
                    "To: {}\nSubject: {}\n\n{}",
                    mail.to, mail.subject, mail.body
                );
                // Complete before it is visible under its final name.
                let partial = folder.join(format!(".{name}"));
                std::fs::write(&partial, text)?;
                std::fs::rename(partial, folder.join(name))?;
            }
            Transport::Memory(sent) => sent.lock().unwrap_or_else(|e| e.into_inner()).push(mail),
        }
        Ok(())
    }

    pub fn finish_sign_up(&self, to: &str, token: &str) -> Mail {
        Mail {
            to: to.into(),
            subject: "Finish signing up for Uangku".into(),
            body: format!(
                "Someone started signing up for Uangku with this email address.\n\n\
                 If it was you, open this link to choose a password. It works for 24 hours:\n\n\
                 {}/welcome#{token}\n\n\
                 If it was not you, ignore this message. No account is made.\n",
                self.public_url
            ),
        }
    }

    /// For the owner of an address that someone, perhaps they, tried to use again.
    pub fn already_registered(&self, to: &str) -> Mail {
        Mail {
            to: to.into(),
            subject: "You already have a Uangku account".into(),
            body: format!(
                "Someone tried to use this email address for a Uangku account, but it already \
                 has one.\n\n\
                 If it was you, sign in, or choose a new password if you forgot yours:\n\n\
                 {0}/login\n{0}/forgot\n\n\
                 If it was not you, ignore this message. Nothing has changed.\n",
                self.public_url
            ),
        }
    }

    pub fn confirm_change(&self, to: &str, token: &str) -> Mail {
        Mail {
            to: to.into(),
            subject: "Confirm your new email for Uangku".into(),
            body: format!(
                "Someone asked to use this email address for their Uangku account.\n\n\
                 If it was you, open this link to confirm it. It works for 24 hours:\n\n\
                 {}/email#{token}\n\n\
                 If it was not you, ignore this message.\n",
                self.public_url
            ),
        }
    }

    /// To the current address, while its owner can still stop it: resetting the password
    /// cancels the change.
    pub fn change_requested(&self, to: &str, new: &str) -> Mail {
        Mail {
            to: to.into(),
            subject: "Your Uangku email is about to change".into(),
            body: format!(
                "Someone with your password asked to change your Uangku email to {new}.\n\n\
                 If it was not you, choose a new password now, which cancels the change:\n\n\
                 {}/forgot\n",
                self.public_url
            ),
        }
    }

    pub fn email_changed(&self, to: &str, new: &str) -> Mail {
        Mail {
            to: to.into(),
            subject: "Your Uangku email was changed".into(),
            body: format!(
                "You now sign in to Uangku at {} with {new}. This address no longer works.\n\n\
                 If it was not you, tell the person who runs this Uangku.\n",
                self.public_url
            ),
        }
    }

    pub fn reset_password(&self, to: &str, token: &str) -> Mail {
        Mail {
            to: to.into(),
            subject: "Reset your Uangku password".into(),
            body: format!(
                "Someone asked to reset the Uangku password for this email address.\n\n\
                 If it was you, open this link to choose a new one. It works once, for 1 hour:\n\n\
                 {}/reset#{token}\n\n\
                 If it was not you, ignore this message. Your password stays the same.\n",
                self.public_url
            ),
        }
    }

    pub fn password_changed(&self, to: &str) -> Mail {
        Mail {
            to: to.into(),
            subject: "Your Uangku password was changed".into(),
            body: format!(
                "The password for your Uangku account was just changed, and every other\n\
                 browser was signed out.\n\n\
                 If it was not you, choose a new one now:\n\n{}/forgot\n",
                self.public_url
            ),
        }
    }

    pub fn test(&self, to: &str) -> Mail {
        Mail {
            to: to.into(),
            subject: "Uangku email works".into(),
            body: format!("Email from {} is set up correctly.\n", self.public_url),
        }
    }
}

fn smtp_transport(url: &str, from: &str) -> anyhow::Result<Transport> {
    // The URL holds a password, so errors describe it without repeating it.
    if !is_private(url) {
        bail!(
            "UANGKU_SMTP_URL must be encrypted: smtps://user:password@host:465, \
             or smtp://user:password@host:587?tls=required"
        );
    }
    let from: Mailbox = from
        .parse()
        .context("UANGKU_MAIL_FROM must look like Uangku <uangku@example.com>")?;
    let smtp = AsyncSmtpTransport::<Tokio1Executor>::from_url(url)
        .map_err(|_| {
            anyhow::anyhow!("UANGKU_SMTP_URL is not valid; percent-encode symbols in the password")
        })?
        .timeout(Some(Duration::from_secs(15)))
        .build();
    Ok(Transport::Smtp(Box::new(smtp), Box::new(from)))
}

/// Encrypted, or never leaving this machine.
fn is_private(url: &str) -> bool {
    if url.starts_with("smtps://") {
        return true;
    }
    let Some(rest) = url.strip_prefix("smtp://") else {
        return false;
    };
    let (address, query) = rest.split_once('?').unwrap_or((rest, ""));
    let authority = address.split('/').next().unwrap_or_default();
    let host = authority.rsplit('@').next().unwrap_or_default();
    let host = host.split(':').next().unwrap_or_default();
    query.split('&').any(|p| p == "tls=required") || matches!(host, "localhost" | "127.0.0.1")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_password_never_crosses_the_network_in_the_clear() {
        for good in [
            "smtps://u:p@mail.example.com:465",
            "smtp://u:p@mail.example.com:587?tls=required",
            "smtp://localhost:1025",
            "smtp://127.0.0.1",
        ] {
            assert!(is_private(good), "{good}");
            assert!(
                smtp_transport(good, "Uangku <me@example.com>").is_ok(),
                "{good}"
            );
        }
        for bad in [
            "smtp://u:p@mail.example.com:587",
            "smtp://u:p@mail.example.com:587?tls=opportunistic",
            "smtp://localhost@mail.example.com",
            "smtp://mail.example.com/localhost",
            "http://localhost",
            "",
        ] {
            assert!(!is_private(bad), "{bad}");
        }
    }

    #[test]
    fn a_bad_setup_is_explained_without_the_password() {
        let Err(error) = smtp_transport("smtp://u:hunter2@h:99999?tls=required", "a@example.com")
        else {
            panic!("a port this large is refused");
        };
        assert!(!format!("{error:?}").contains("hunter2"));
        assert!(smtp_transport("smtps://u:p@h", "nobody").is_err());
    }
}
