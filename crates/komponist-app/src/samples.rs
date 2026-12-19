//! The pad selection of devices that declare a pad bank, and the project folder helper.
//!
//! Linked files of every plugin go through the managed asset slots (`crate::plugin_assets`); the
//! app never reads or writes a device's own link format. Saving, collecting and rebasing linked
//! files happen in `crate::project_assets`; missing files are listed in the S06 dialog
//! ([`crate::dialogs::missing_plugins`]).
//!
//! - **Pad selection**: the pad the device frame has selected (`{sel}`), the pad of the step
//!   sequencer's selected row and, with "Pad folgt Eingang", the pad the last note hit are one
//!   selection ([`App::sync_pads`], once a frame).
//!
//! Thread: UI thread.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use egui::Context;
use komponist_model::{ClipContent, ClipId, DeviceId, DeviceRole, TrackId};

use crate::app::App;
use crate::ui_state::StepCursor;

/// Transient state of the pad selection.
#[derive(Default)]
pub(crate) struct State {
    /// A "Sammeln und speichern" without a project file waits for the save.
    pub(crate) collect_after_save: bool,
    /// Per pad bank: the pad of the step row, the selected pad and the hit counter of the last
    /// frame.
    pads: HashMap<DeviceId, PadSync>,
    /// A step row or step was chosen since the last [`App::sync_pads`]: its pad is selected even
    /// when the row did not change (the pad changed in the device frame meanwhile).
    row_picked: bool,
}

impl State {
    pub(crate) fn forget_device_state(&mut self) {
        self.pads.clear();
    }

    /// A step row or step was chosen (a press in the step sequencer, a new row): the next
    /// [`App::sync_pads`] selects its pad.
    pub(crate) fn pick_step_row(&mut self) {
        self.row_picked = true;
    }
}

#[derive(Clone, Copy)]
struct PadSync {
    /// The step cursor's clip and row: a row change selects its pad, also between two rows
    /// (notes) of the same pad.
    cursor: Option<(ClipId, usize)>,
    sel: usize,
    hit: Option<u32>,
    /// The device's explicit pad choices ([`crate::views::devices::pad_choices`]).
    choices: u32,
}

struct PadInput {
    device: DeviceId,
    track: Option<TrackId>,
    /// Every note of the bank with its pad: per pad the primary note, then its articulations.
    notes: Vec<(u8, usize)>,
    /// The bank has an overview page in front of the pads' pages.
    overview: bool,
    follow: bool,
    hit: Option<(u32, usize)>,
}

impl App {
    /// The folder of the project file.
    pub(crate) fn project_dir(&self) -> Option<PathBuf> {
        self.session.project_dir().map(Path::to_path_buf)
    }

    /// Forgets the last hit of `device` so the next one counts as new.
    pub(crate) fn reset_pad_hit(&mut self, device: DeviceId) {
        if let Some(sync) = self.dialogs.samples.pads.get_mut(&device) {
            sync.hit = None;
        }
    }

    /// Once a frame: the pad selected in the device frame (`{sel}`), the pad of the step
    /// sequencer's selected row and the pad the last note hit follow each other.
    ///
    /// Choosing a step row or a step, and any change of the step row, selects its pad (an
    /// articulation's row the pad it belongs to); a hit selects its pad while "Pad folgt Eingang"
    /// is on; either leaves an overview page for the pad's page. A pad selected in the device
    /// frame selects its row in the open step clip of the track (the primary note's row first).
    /// Hits never move the step row, so playback leaves the step sequencer's selection alone
    /// (#578).
    pub(crate) fn sync_pads(&mut self, ctx: &Context) {
        let open = self.ui.editor.clip;
        let cursor = self.ui.selection.step;
        let picked = std::mem::take(&mut self.dialogs.samples.row_picked);
        for PadInput {
            device,
            track,
            notes,
            overview,
            follow,
            hit,
        } in self.pad_inputs()
        {
            let hit_counter = hit.map(|(counter, _)| counter);
            let sel = crate::views::devices::selected_pad(ctx, device);
            let choices = crate::views::devices::pad_choices(ctx, device);
            let on_overview = overview && crate::views::devices::pad_overview_page(ctx, device);
            // The pattern of the open step clip, if it is this sampler's track's.
            let pattern = open
                .zip(track)
                .and_then(|(clip, track)| {
                    let (t, c) = self.project().find_clip(clip)?;
                    (t.id == track).then(|| match &c.content {
                        ClipContent::Step(p) => Some((clip, p.clone())),
                        ClipContent::Midi(_) | ClipContent::Audio(_) => None,
                    })
                })
                .flatten();
            let cursor_row = pattern.as_ref().and_then(|(clip, p)| {
                let index = cursor.filter(|c| c.clip == *clip)?.row;
                p.rows.get(index).map(|_| (*clip, index))
            });
            let cursor_pad = cursor_row.and_then(|(_, index)| {
                let (_, p) = pattern.as_ref()?;
                notes
                    .iter()
                    .find(|&&(note, _)| note == p.rows[index].note)
                    .map(|&(_, pad)| pad)
            });
            let last = self
                .dialogs
                .samples
                .pads
                .get(&device)
                .copied()
                .unwrap_or(PadSync {
                    cursor: cursor_row,
                    sel,
                    hit: hit_counter,
                    choices,
                });
            let mut chosen = None;
            let mut hit_chose = false;
            if (picked || cursor_row != last.cursor)
                && let Some(pad) = cursor_pad
            {
                chosen = Some(pad);
            } else if follow
                && let Some((counter, pad)) = hit
                && counter != 0
                && last.hit.is_some_and(|previous| previous != counter)
            {
                chosen = Some(pad);
                hit_chose = true;
            }
            let now = chosen.unwrap_or(sel);
            if chosen.is_some_and(|pad| pad != sel || on_overview) {
                crate::views::devices::select_pad(ctx, device, now);
                ctx.request_repaint();
            }
            let mut cursor_row = cursor_row;
            // A pad change moves the cursor to the pad's row, and so does an explicit choice of
            // the pad already selected (a hit may have chosen it without moving the cursor).
            if (now != last.sel || choices != last.choices)
                && !hit_chose
                && cursor_pad != Some(now)
                && let Some((clip, p)) = &pattern
                && let Some(row) = notes
                    .iter()
                    .filter(|&&(_, pad)| pad == now)
                    .find_map(|&(note, _)| p.rows.iter().position(|row| row.note == note))
            {
                self.ui.selection.step = Some(StepCursor {
                    clip: *clip,
                    row,
                    step: None,
                });
                cursor_row = Some((*clip, row));
            }
            self.dialogs.samples.pads.insert(
                device,
                PadSync {
                    cursor: cursor_row,
                    sel: now,
                    hit: hit_counter,
                    choices,
                },
            );
        }
    }

    fn pad_inputs(&self) -> Vec<PadInput> {
        let host = self.session.engine().host();
        let project = self.project();
        let instruments = project.tracks.iter().flat_map(|track| {
            track.channel.devices.iter().filter_map(|device| {
                (device.role == DeviceRole::Instrument).then_some((Some(track.id), device))
            })
        });
        instruments
            .filter_map(|(track, device)| {
                let bank = host.native_layout(device.id)?.pad_bank.as_ref()?;
                let follow = bank
                    .follow_param
                    .and_then(|id| host.param_value(device.id, id))
                    .is_some_and(|value| value.value >= 0.5);
                let hit = if follow {
                    bank.activity_tap
                        .as_deref()
                        .and_then(|key| host.signal_tap(device.id, key))
                        .and_then(|tap| tap.pad_activity(bank.pads.len()))
                        .map(|(_, frame)| (frame.hit, frame.last_pad))
                } else {
                    None
                };
                Some(PadInput {
                    device: device.id,
                    track,
                    follow,
                    hit,
                    notes: bank
                        .pads
                        .iter()
                        .enumerate()
                        .flat_map(|(index, pad)| pad.notes().map(move |note| (note, index)))
                        .collect(),
                    overview: bank.overview,
                })
            })
            .collect()
    }
}
