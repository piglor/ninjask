//! Showdown's `battle.queue` with an optional read note.
//!
//! The declared layer's `move_outcome` answer says whether the engine touched the action queue while it ran the asked move's
//! before-move event and move step (Areneon's probe puts a `Proxy` on `battle.queue` for the same purpose): when nothing did, the
//! answer cannot depend on which later actions the branch queued. Every access to the queue goes through [`Deref`] or
//! [`DerefMut`], so the note is generic: no handler, move or engine path is named, and a path added later is noted too.
//! The note is off unless [`ActionQueue::watch`] turned it on, and it never takes part in a battle's behaviour.

use std::collections::VecDeque;
use std::ops::{Deref, DerefMut};
use std::sync::atomic::{AtomicBool, Ordering};

use crate::state::Action;

// `mem::take(&mut queue)` and a whole-queue assignment bypass Deref and reset the watch, so they must never run inside the probe's window (today only turn-level paths do).
#[derive(Debug, Default)]
pub struct ActionQueue {
    items: VecDeque<Action>,
    watching: AtomicBool,
    read: AtomicBool,
}

impl ActionQueue {
    /// Start noting accesses (and forget any noted before).
    pub(crate) fn watch(&self) {
        self.read.store(false, Ordering::Relaxed);
        self.watching.store(true, Ordering::Relaxed);
    }

    /// Whether the queue was accessed since the last call (or since [`ActionQueue::watch`]); the note starts again.
    pub(crate) fn take_read(&self) -> bool {
        self.read.swap(false, Ordering::Relaxed)
    }

    /// Stop noting accesses; whether the queue was accessed since the last call.
    pub(crate) fn unwatch(&self) -> bool {
        self.watching.store(false, Ordering::Relaxed);
        self.take_read()
    }
}

impl Clone for ActionQueue {
    /// A copy holds the actions and no note: a clone is a new battle, watched by whoever asks.
    fn clone(&self) -> ActionQueue {
        ActionQueue::from(self.items.clone())
    }
}

impl From<VecDeque<Action>> for ActionQueue {
    fn from(items: VecDeque<Action>) -> ActionQueue {
        ActionQueue {
            items,
            watching: AtomicBool::new(false),
            read: AtomicBool::new(false),
        }
    }
}

impl Deref for ActionQueue {
    type Target = VecDeque<Action>;

    fn deref(&self) -> &VecDeque<Action> {
        if self.watching.load(Ordering::Relaxed) {
            self.read.store(true, Ordering::Relaxed);
        }
        &self.items
    }
}

impl DerefMut for ActionQueue {
    fn deref_mut(&mut self) -> &mut VecDeque<Action> {
        if *self.watching.get_mut() {
            *self.read.get_mut() = true;
        }
        &mut self.items
    }
}
