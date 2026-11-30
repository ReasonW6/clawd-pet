//! Locks that outlive a panic. A thread that panics while holding a std `Mutex` poisons
//! it, and `lock().unwrap()` would then panic every other thread that touches it: one
//! bug in a background thread would take the whole pet down. The data behind the locks
//! here stays usable after a panic (the worst case is a half-made change to some
//! bookkeeping), so the guard is taken back regardless. The panic itself is in the log.

use std::sync::{Mutex, MutexGuard, PoisonError};

pub trait Locked<T: ?Sized> {
    /// `lock()`, poisoned or not.
    fn locked(&self) -> MutexGuard<'_, T>;
}

impl<T: ?Sized> Locked<T> for Mutex<T> {
    fn locked(&self) -> MutexGuard<'_, T> {
        self.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_panic_does_not_lock_everyone_else_out() {
        let m = std::sync::Arc::new(Mutex::new(1));
        let held = m.clone();
        let _ = std::thread::spawn(move || {
            let mut g = held.lock().unwrap();
            *g = 2;
            panic!("while holding the lock");
        })
        .join();
        assert!(m.is_poisoned());
        assert_eq!(*m.locked(), 2);
    }
}
