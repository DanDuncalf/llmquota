//! What the server knows about its own port: the one wanted, the one it
//! serves on, whether the user has seen a rolled port, and a restart asked for
//! from the port dialog (`PUT /api/access {"port": n}`).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

pub struct PortState {
    pub wanted: u16,
    pub serving: u16,
    confirmed: AtomicBool,
    /// A client (or the tray) has taken the job of asking the user.
    claimed: AtomicBool,
    restart: Mutex<Option<u16>>,
    /// Notified when a restart on another port is asked for.
    pub restart_notify: tokio::sync::Notify,
}

impl PortState {
    /// Serving on the wanted port: nothing to ask.
    pub fn fixed(port: u16) -> Arc<PortState> {
        PortState::new(port, port, true)
    }

    pub fn new(wanted: u16, serving: u16, confirmed: bool) -> Arc<PortState> {
        Arc::new(PortState {
            wanted,
            serving,
            confirmed: AtomicBool::new(confirmed || wanted == serving),
            claimed: AtomicBool::new(false),
            restart: Mutex::new(None),
            restart_notify: tokio::sync::Notify::new(),
        })
    }

    pub fn rolled(&self) -> bool {
        self.serving != self.wanted
    }

    pub fn confirmed(&self) -> bool {
        self.confirmed.load(Ordering::SeqCst)
    }

    pub fn confirm(&self) {
        self.confirmed.store(true, Ordering::SeqCst);
    }

    /// True once, for whoever asks first while the user has not yet seen the
    /// rolled port: that client shows the port dialog, so it shows only once.
    pub fn claim(&self) -> bool {
        self.rolled() && !self.confirmed() && !self.claimed.swap(true, Ordering::SeqCst)
    }

    pub fn request_restart(&self, port: u16) {
        *self.restart.lock().unwrap() = Some(port);
        self.restart_notify.notify_one();
    }

    pub fn restart_requested(&self) -> Option<u16> {
        *self.restart.lock().unwrap()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn claim_is_once_and_only_when_rolled_and_unseen() {
        assert!(!PortState::fixed(8787).claim());
        let p = PortState::new(8787, 8788, false);
        assert!(p.claim());
        assert!(!p.claim(), "only the first asker shows the dialog");
        let seen = PortState::new(8787, 8788, true);
        assert!(!seen.claim());
    }
}
