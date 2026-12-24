//! Logging in. A server can take the password directly, or ask questions one after another
//! ("keyboard-interactive"): for the password, a one-time code, or both. It can also want a second
//! step after the first one was accepted.

use std::{future::Future, pin::Pin, sync::Arc};

use russh::{
    MethodKind, MethodSet,
    client::{AuthResult, Handle, Handler, KeyboardInteractiveAuthResponse as Reply},
    keys::PrivateKeyWithHashAlg,
};

use tokio::sync::watch;

use crate::{
    Error, Result, Secret,
    connection::{Auth, load_key},
};

/// More steps than any real server asks for.
const MAX_STEPS: usize = 6;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoginPrompt {
    pub text: String,
    /// The answer is not secret and may be shown while it is typed.
    pub echo: bool,
}

/// What the server wants to know. All texts come from the server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoginQuestion {
    pub title: String,
    pub instructions: String,
    pub prompts: Vec<LoginPrompt>,
}

/// Asks the user what the saved password does not answer.
pub trait LoginPrompts: Send + Sync {
    /// One answer for each prompt, or `None` if the user gave up.
    fn ask<'a>(
        &'a self,
        question: &'a LoginQuestion,
    ) -> Pin<Box<dyn Future<Output = Option<Vec<Secret>>> + Send + 'a>>;
}

/// Nobody can be asked.
pub struct NoPrompts;

impl LoginPrompts for NoPrompts {
    fn ask<'a>(
        &'a self,
        _: &'a LoginQuestion,
    ) -> Pin<Box<dyn Future<Output = Option<Vec<Secret>>> + Send + 'a>> {
        Box::pin(async { None })
    }
}

enum Step {
    In,
    Refused { methods: MethodSet, partial: bool },
}

impl From<AuthResult> for Step {
    fn from(result: AuthResult) -> Self {
        match result {
            AuthResult::Success => Self::In,
            AuthResult::Failure { remaining_methods, partial_success } => {
                Self::Refused { methods: remaining_methods, partial: partial_success }
            }
        }
    }
}

pub(crate) async fn log_in<H: Handler<Error = Error>>(
    handle: &mut Handle<H>,
    user: &str,
    auth: Auth,
    user_prompts: &dyn LoginPrompts,
    mut alive: watch::Receiver<()>,
) -> Result<()> {
    // Sent at most once as an answer, and only if the server has not accepted it already.
    let mut saved = None;
    let mut may_ask = false;
    let mut step: Step = match auth {
        Auth::Password(password) => {
            let step = handle.authenticate_password(user, password.expose()).await?.into();
            if matches!(step, Step::Refused { partial: false, .. }) {
                saved = Some(password);
                may_ask = true;
            }
            step
        }
        Auth::KeyFile { path, passphrase } => {
            let key = load_key(&path, passphrase.as_ref())?;
            let hash = handle.best_supported_rsa_hash().await?.flatten();
            let key = PrivateKeyWithHashAlg::new(Arc::new(key), hash);
            handle.authenticate_publickey(user, key).await?.into()
        }
    };
    for _ in 0..MAX_STEPS {
        let (methods, partial) = match step {
            Step::In => return Ok(()),
            Step::Refused { methods, partial } => (methods, partial),
        };
        step = if (partial || may_ask) && methods.contains(&MethodKind::KeyboardInteractive) {
            may_ask = false;
            let mut reply = handle.authenticate_keyboard_interactive_start(user, None).await?;
            loop {
                let (title, instructions, prompts) = match reply {
                    Reply::Success => break Step::In,
                    Reply::Failure { remaining_methods, partial_success } => {
                        break Step::Refused { methods: remaining_methods, partial: partial_success };
                    }
                    Reply::InfoRequest { name, instructions, prompts } => (name, instructions, prompts),
                };
                let prompts = prompts.into_iter().map(|p| LoginPrompt { text: p.prompt, echo: p.echo });
                let (mut answers, mut open) = (Vec::new(), Vec::new());
                for prompt in prompts {
                    let known = if wants_password(&prompt) { saved.take() } else { None };
                    if known.is_none() {
                        open.push(prompt);
                    }
                    answers.push(known);
                }
                if !open.is_empty() {
                    let count = open.len();
                    let question = LoginQuestion { title, instructions, prompts: open };
                    let given = ask(user_prompts, &question, &mut alive).await?;
                    if given.len() != count {
                        return Err(Error::LoginCancelled);
                    }
                    let mut given = given.into_iter();
                    for answer in answers.iter_mut().filter(|answer| answer.is_none()) {
                        *answer = given.next();
                    }
                }
                let answers =
                    answers.into_iter().flatten().map(|answer| answer.expose().to_owned()).collect();
                reply = handle.authenticate_keyboard_interactive_respond(answers).await?;
            }
        } else if partial && methods.contains(&MethodKind::Password) {
            let prompts = vec![LoginPrompt { text: "Password:".into(), echo: false }];
            let question = LoginQuestion { title: String::new(), instructions: String::new(), prompts };
            let password =
                ask(user_prompts, &question, &mut alive).await?.pop().ok_or(Error::LoginCancelled)?;
            handle.authenticate_password(user, password.expose()).await?.into()
        } else {
            return Err(Error::AuthRejected(accepted(&methods)));
        };
    }
    match step {
        Step::In => Ok(()),
        Step::Refused { methods, .. } => Err(Error::AuthRejected(accepted(&methods))),
    }
}

async fn ask(
    prompts: &dyn LoginPrompts,
    question: &LoginQuestion,
    alive: &mut watch::Receiver<()>,
) -> Result<Vec<Secret>> {
    tokio::select! {
        answers = prompts.ask(question) => answers.ok_or(Error::LoginCancelled),
        // Servers stop waiting after a while. Nothing is ever sent; this ends with the connection.
        _ = alive.changed() => Err(Error::LoginTimeout),
    }
}

/// Whether the saved password answers this. A one-time or a new password is something else.
fn wants_password(prompt: &LoginPrompt) -> bool {
    let text = prompt.text.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|word| text.contains(word));
    !prompt.echo
        && has(&["password", "passwort", "parola", "mot de passe", "contraseña", "senha"])
        && !has(&["one-time", "one time", "otp", "code", "token", "new ", "yeni", "retype", "again"])
}

/// The end of the message that tells the user why the login failed.
fn accepted(methods: &MethodSet) -> String {
    let mut names: Vec<&str> = Vec::new();
    for method in methods.iter() {
        names.push(match method {
            MethodKind::Password => "a password",
            MethodKind::PublicKey => "an SSH key",
            MethodKind::KeyboardInteractive => "answers to its questions, such as a password or a code",
            MethodKind::HostBased => "a trusted computer",
            MethodKind::GssapiWithMic => "a Kerberos login",
            _ => continue,
        });
    }
    if names.is_empty() { String::new() } else { format!("; it accepts {}", names.join(", or ")) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saved_password_answers_only_password_questions() {
        let wants = |text: &str, echo| wants_password(&LoginPrompt { text: text.into(), echo });
        assert!(wants("Password: ", false));
        assert!(wants("(demo@host) Password:", false));
        assert!(wants("Parola: ", false));
        assert!(!wants("Password: ", true));
        for other in [
            "Verification code: ",
            "One-time password (OATH) for `demo': ",
            "New password: ",
            "OTP Password:",
            "PIN",
        ] {
            assert!(!wants(other, false), "{other}");
        }
    }
}
