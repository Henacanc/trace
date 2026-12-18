//! Where the session token is kept: the system keyring (Secret Service on Linux, Keychain
//! on macOS, Credential Manager on Windows), so it isn't a plain file any process running as
//! the user, or a backup, can copy. With no keyring available it falls back to
//! ~/.trace/config.json (mode 0600) and says so in Settings.

use std::sync::Arc;
#[cfg(test)]
use std::sync::Mutex;

const SERVICE: &str = "dev.usetrace.trace";

/// A place to keep one secret.
pub trait Store: Send + Sync {
    /// `Ok(None)` when nothing is stored; `Err` when the store can't be read (no keyring,
    /// locked, D-Bus down), which is not the same as signed out.
    fn get(&self) -> Result<Option<String>, String>;
    fn set(&self, token: &str) -> Result<(), String>;
    /// Removing what isn't there is fine.
    fn delete(&self) -> Result<(), String>;
}

/// The platform keyring.
pub struct Keyring { pub user: String }

impl Keyring {
    fn entry(&self) -> Result<keyring::Entry, String> {
        keyring::Entry::new(SERVICE, &self.user).map_err(|e| e.to_string())
    }
}

impl Store for Keyring {
    fn get(&self) -> Result<Option<String>, String> {
        match self.entry()?.get_password() {
            Ok(t) => Ok(Some(t)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(e.to_string()),
        }
    }
    fn set(&self, token: &str) -> Result<(), String> {
        self.entry()?.set_password(token).map_err(|e| e.to_string())
    }
    fn delete(&self) -> Result<(), String> {
        match self.entry()?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(e.to_string()),
        }
    }
}

/// In memory only: what tests use, so they never touch the real keyring.
#[cfg(test)]
#[derive(Default)]
pub struct Memory(Mutex<Option<String>>);

#[cfg(test)]
impl Store for Memory {
    fn get(&self) -> Result<Option<String>, String> { Ok(self.0.lock().map_err(|e| e.to_string())?.clone()) }
    fn set(&self, token: &str) -> Result<(), String> { *self.0.lock().map_err(|e| e.to_string())? = Some(token.into()); Ok(()) }
    fn delete(&self) -> Result<(), String> { *self.0.lock().map_err(|e| e.to_string())? = None; Ok(()) }
}

/// The token for this run, read once at launch, and where it is kept.
#[derive(Clone)]
pub struct Slot {
    pub(crate) token: Option<String>,
    pub(crate) store: Arc<dyn Store>,
    /// Sessions signed out here that the server hasn't confirmed ended yet, kept in a
    /// keyring entry of their own (see account::sign_out).
    pub(crate) pending: Arc<dyn Store>,
    /// Set by a sign-out: the app should try to end the queued sessions now.
    pub(crate) flush_requested: bool,
    /// Shown in Settings when the keyring couldn't be used.
    pub(crate) note: Option<String>,
}

impl Slot {
    pub fn with_store(store: Arc<dyn Store>) -> Self { Slot::with_stores(store, default_pending()) }
    pub fn with_stores(store: Arc<dyn Store>, pending: Arc<dyn Store>) -> Self {
        Slot { token: None, store, pending, flush_requested: false, note: None }
    }
    pub fn note(&self) -> Option<&str> { self.note.as_deref() }
}

impl Default for Slot {
    fn default() -> Self { Slot::with_store(default_store()) }
}

impl std::fmt::Debug for Slot {
    // Never print the token.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Slot").field("signed_in", &self.token.is_some()).field("note", &self.note).finish()
    }
}

#[cfg(not(test))]
fn default_store() -> Arc<dyn Store> { Arc::new(Keyring { user: "session".into() }) }
#[cfg(not(test))]
fn default_pending() -> Arc<dyn Store> { Arc::new(Keyring { user: "pending-logout".into() }) }

#[cfg(test)]
fn default_store() -> Arc<dyn Store> { Arc::new(Memory::default()) }
#[cfg(test)]
fn default_pending() -> Arc<dyn Store> { Arc::new(Memory::default()) }
