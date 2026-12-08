use std::time::{Instant, SystemTime};

use komponist_model::DeviceId;

use crate::actions::Action;
use crate::app::STATUS_DURATION;
use crate::ui_state::{StatusKind, StatusMessage};

/// Problems with a known lifetime. A dismissed condition stays dismissed until it clears.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Condition {
    AudioInput,
    Compensation,
    Device(DeviceId),
    ProjectFiles,
}

pub(super) struct Entry {
    pub message: StatusMessage,
    pub time: Option<(u8, u8)>,
    pub in_history: bool,
    pub unread: bool,
    active: bool,
    condition: Option<Condition>,
}

#[derive(Default)]
pub(crate) struct StatusLog {
    entries: Vec<Entry>,
    next_id: usize,
    pub(crate) missing_files_revision: Option<u64>,
}

impl StatusLog {
    pub fn post(
        &mut self,
        text: String,
        kind: StatusKind,
        link: Option<(String, Box<Action>)>,
        condition: Option<Condition>,
    ) -> Option<StatusMessage> {
        if let Some(condition) = condition
            && let Some(entry) = self
                .entries
                .iter_mut()
                .rev()
                .find(|entry| entry.condition == Some(condition))
        {
            if entry.message.text == text {
                return None;
            }
            entry.message.text = text;
            return Some(entry.message.clone());
        }
        let message = StatusMessage {
            id: self.next_id,
            text,
            kind,
            since: Instant::now(),
            link,
        };
        self.next_id += 1;
        self.entries.push(Entry {
            message: message.clone(),
            time: crate::dialogs::format::local(SystemTime::now())
                .map(|time| (time.hour, time.minute)),
            in_history: true,
            unread: kind == StatusKind::Problem,
            active: true,
            condition,
        });
        Some(message)
    }

    /// Keep amendments made as part of the same operation in their original history entry.
    pub fn refresh(&mut self, current: Option<&StatusMessage>) {
        if let Some(current) = current
            && let Some(entry) = self
                .entries
                .iter_mut()
                .rev()
                .find(|entry| entry.message.id == current.id)
            && &entry.message != current
        {
            entry.unread |= current.kind == StatusKind::Problem
                && entry.message.kind != StatusKind::Problem
                && entry.in_history;
            entry.message.text.clone_from(&current.text);
            entry.message.kind = current.kind;
        }
    }

    pub fn document_replaced(&mut self) {
        self.missing_files_revision = None;
        use crate::actions::UiAction;

        for entry in &mut self.entries {
            if entry.message.link.as_ref().is_some_and(|(_, action)| {
                matches!(action.as_ref(), Action::Ui(UiAction::RevealDevice(_)))
            }) {
                entry.message.link = None;
            }
        }
        self.resolve_where(|condition| {
            matches!(condition, Condition::ProjectFiles | Condition::Device(_))
        });
    }

    pub fn resolve(&mut self, condition: Condition) {
        self.resolve_where(|source| source == condition);
    }

    pub fn resolve_where(&mut self, resolved: impl Fn(Condition) -> bool) {
        for entry in &mut self.entries {
            if entry.condition.is_some_and(&resolved) {
                entry.condition = None;
                entry.active = false;
            }
        }
        self.entries
            .retain(|entry| entry.in_history || entry.active || entry.condition.is_some());
    }

    pub(super) fn current(&self, now: Instant) -> Option<&StatusMessage> {
        self.entries
            .iter()
            .rev()
            .find(|entry| entry.active && entry.message.kind == StatusKind::Problem)
            .or_else(|| {
                self.entries.iter().rev().find(|entry| {
                    entry.active
                        && now.saturating_duration_since(entry.message.since) < STATUS_DURATION
                })
            })
            .map(|entry| &entry.message)
    }

    pub fn retire_notices(&mut self) {
        for entry in &mut self.entries {
            if entry.message.kind != StatusKind::Problem {
                entry.active = false;
            }
        }
    }

    pub(super) fn dismiss(&mut self, id: usize) {
        if let Some(entry) = self.entries.iter_mut().find(|entry| entry.message.id == id) {
            entry.active = false;
            entry.unread = false;
        }
    }

    #[cfg(test)]
    pub(super) fn set_fixture_times(&mut self) {
        for (entry, minute) in self.entries.iter_mut().zip([5, 15, 25]) {
            entry.time = Some((14, minute));
        }
    }

    pub(super) fn history(&self) -> impl Iterator<Item = &Entry> {
        self.entries.iter().rev().filter(|entry| entry.in_history)
    }

    pub(super) fn read(&mut self) {
        for entry in &mut self.entries {
            entry.unread = false;
        }
    }

    pub(super) fn clear(&mut self, now: Instant) {
        for entry in &mut self.entries {
            entry.in_history = false;
            entry.unread = false;
        }
        self.entries.retain(|entry| {
            entry.condition.is_some()
                || (entry.active
                    && (entry.message.kind == StatusKind::Problem
                        || now.saturating_duration_since(entry.message.since) < STATUS_DURATION))
        });
    }
}
