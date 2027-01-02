//! When something that failed is tried again.

use jiff::{SignedDuration, Timestamp};

/// How often something was tried for an item, and when it is tried next.
#[derive(Debug)]
pub struct Tries {
    /// How long after each failure the next try begins.
    pauses: &'static [SignedDuration],
    /// How long after the first try began another may still be waited for.
    patience: SignedDuration,
    began: Timestamp,
    failed: usize,
    pub next: Timestamp,
}

impl Tries {
    pub fn new(
        pauses: &'static [SignedDuration],
        patience: SignedDuration,
        now: Timestamp,
    ) -> Self {
        Self {
            pauses,
            patience,
            began: now,
            failed: 0,
            next: now,
        }
    }

    pub fn is_again(&self) -> bool {
        self.failed > 0
    }

    /// From when on another try would come too late.
    pub fn ends(&self) -> Timestamp {
        let ends = self.began.checked_add(self.patience);
        ends.unwrap_or(Timestamp::MAX)
    }

    pub fn is_over(&self, now: Timestamp) -> bool {
        now >= self.ends()
    }

    /// Notes a failure. Returns whether there is another try.
    pub fn again(&mut self, now: Timestamp) -> bool {
        let pause = self.pauses.get(self.failed);
        let pause = pause.filter(|_| !self.is_over(now));
        self.failed += 1;
        if let Some(pause) = pause {
            self.next = now + *pause;
        }
        pause.is_some()
    }
}
