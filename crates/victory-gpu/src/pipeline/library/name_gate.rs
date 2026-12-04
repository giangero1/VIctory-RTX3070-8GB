//! Excludes simultaneous library loads of one exact pipeline name.
//!
//! Ported from `lobomfz/VIctory-xmem` (`GPL-3.0`, commit `00aa4d38820e94c2f85d14dcf93ee7e12d9d735f`, PR #335).

use std::collections::HashSet;
use std::sync::{Condvar, Mutex};

#[derive(Default)]
pub(crate) struct NameGate {
    active: Mutex<HashSet<String>>,
    changed: Condvar,
}

impl NameGate {
    pub(crate) fn enter(&self, name: &str) -> Guard<'_> {
        let mut active = self.active.lock().unwrap_or_else(|e| e.into_inner());
        while active.contains(name) {
            active = self.changed.wait(active).unwrap_or_else(|e| e.into_inner());
        }
        active.insert(name.to_owned());
        Guard {
            gate: self,
            name: name.to_owned(),
        }
    }
}

/// Keeps the name active without holding the bookkeeping mutex while the driver loads.
#[must_use]
pub(crate) struct Guard<'a> {
    gate: &'a NameGate,
    name: String,
}

impl Drop for Guard<'_> {
    fn drop(&mut self) {
        self.gate
            .active
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&self.name);
        self.gate.changed.notify_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::thread;
    use std::time::Duration;

    const FIRST: &str = "00000000000000000000000000000000";
    const COLLIDING: &str = "00000000000000000000000000000022";
    const DEADLINE: Duration = Duration::from_secs(5);

    #[test]
    fn different_names_do_not_wait_and_same_name_serializes() {
        let gate = NameGate::default();
        let first = gate.enter(FIRST);
        thread::scope(|scope| {
            let gate = &gate;
            let (tx, rx) = mpsc::channel();
            let worker = scope.spawn(move || {
                let _other = gate.enter(COLLIDING);
                tx.send(()).unwrap();
            });
            let entered = rx.recv_timeout(DEADLINE);
            drop(first);
            worker.join().unwrap();
            assert!(entered.is_ok(), "a different name waited for the first load");
        });
    }
}
