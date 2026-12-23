use std::{collections::HashMap, sync::Mutex};

use keyring::v1::{Entry, Error as KeyringError};

use crate::{Error, Result, Secret};

const SERVICE: &str = "Butterfile";

/// Where passwords and key passphrases live. None of them is written to the settings file. Calls
/// wait for the operating system; from async code, use them through `spawn_blocking`.
pub enum Vault {
    /// Windows Credential Manager or macOS Keychain.
    System,
    /// Gone when the app closes; for tests and the demo server.
    Memory(Mutex<HashMap<String, Secret>>),
}

fn failed(error: KeyringError) -> Error {
    Error::Vault(error.to_string())
}

impl Vault {
    pub fn memory() -> Self {
        Self::Memory(Mutex::default())
    }

    pub fn set(&self, server: &str, secret: Secret) -> Result<()> {
        match self {
            Self::System => {
                Entry::new(SERVICE, server).and_then(|e| e.set_password(secret.expose())).map_err(failed)
            }
            Self::Memory(secrets) => {
                secrets.lock().unwrap().insert(server.into(), secret);
                Ok(())
            }
        }
    }

    pub fn get(&self, server: &str) -> Result<Option<Secret>> {
        match self {
            Self::System => match Entry::new(SERVICE, server).and_then(|e| e.get_password()) {
                Ok(secret) => Ok(Some(Secret::new(secret))),
                Err(KeyringError::NoEntry) => Ok(None),
                Err(error) => Err(failed(error)),
            },
            Self::Memory(secrets) => Ok(secrets.lock().unwrap().get(server).cloned()),
        }
    }

    pub fn delete(&self, server: &str) -> Result<()> {
        match self {
            Self::System => match Entry::new(SERVICE, server).and_then(|e| e.delete_credential()) {
                Ok(()) | Err(KeyringError::NoEntry) => Ok(()),
                Err(error) => Err(failed(error)),
            },
            Self::Memory(secrets) => {
                secrets.lock().unwrap().remove(server);
                Ok(())
            }
        }
    }
}
