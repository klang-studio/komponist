//! Step rows per instrument (WP-54, #578; ARCHITECTURE §8.5, §13.3; S03).
//!
//! **The instrument decides the rows when a step clip is created**, and they are stored in the
//! model then (`NewClipContent::Step { rows }`):
//!
//! - an instrument that declares a pad bank ([`pad_rows`]): for each pad in bank order its primary
//!   note, then its articulations marked `default_row`, in declared order; as many rows as that
//!   gives (Klopfer: 8). A pad's row uses its primary note name, linked sample name, pad name
//!   or S03 row name in that order. Articulation rows take their own names;
//! - an instrument that reports note names: its first [`ROWS`] named keys in key order
//!   ([`rows_for_in`]);
//! - every other instrument (and a track without one): the prototype's General MIDI rows
//!   ([`DEFAULT_STEP_ROWS`]).
//!
//! **Rows can be added and removed later** (the row header's menu, [`row_menu`]): first the
//! instrument's pad notes that have no row yet (Kessel's cross-stick, clap, pedal and bell), named
//! as a new clip's rows are, then any other note.
//!
//! **Labels follow the track's current instrument** ([`row_names`], [`device_row_label`]): a row shows the
//! instrument's note name for its key where it has one, else its stored name; the small label
//! right of the name is the pad position ("P1", as S03 shows) for a pad grid's primary notes and the
//! note name ("C1") elsewhere (articulations, tab banks). A pad bank names its articulations' notes too. Changing the instrument later does not remap the rows of existing clips: a
//! pattern keeps the notes it was written for.

use std::borrow::Cow;

use komponist_bridge_protocol::NoteName;
use komponist_i18n::Lang;
use komponist_model::edits::StepRowSpec;
use komponist_model::format::note_name;
use komponist_model::project::DEFAULT_STEP_ROWS;
use komponist_model::{Device, StepClip, Track};
use komponist_plugin_contract::native_layout::{PadBank, PadNote, PadPresentation};

use komponist_session::device_host::DevicePresentationHost;

/// Rows of a new step clip for an instrument that reports note names (S03: 8 pads).
pub const ROWS: usize = 8;

/// The instrument of `track`: the device right behind the MIDI effects, if it is one.
pub fn instrument(track: &Track) -> Option<&Device> {
    track.channel.instrument().map(|(_, d)| &**d)
}

/// A native pad bank names an articulation after its own label. The primary note uses its
/// localized note name, project-linked sample name or pad name, in that order.
pub(crate) fn device_note_names<'a>(
    device: Option<&Device>,
    host: &'a dyn DevicePresentationHost,
    t: Lang,
) -> Cow<'a, [NoteName]> {
    let Some(device) = device else {
        return Cow::Borrowed(&[]);
    };
    let Some(layout) = host.native_layout(device.id) else {
        return Cow::Borrowed(host.note_names(device.id));
    };
    let Some(bank) = &layout.pad_bank else {
        return Cow::Borrowed(host.note_names(device.id));
    };
    let named = |key: u8, name: Option<String>| {
        name.map(|name| NoteName {
            kind: Default::default(),
            german: None,
            key,
            channel: None,
            name,
        })
    };
    Cow::Owned(
        bank.pads
            .iter()
            .flat_map(|pad| {
                let primary = pad
                    .note_name
                    .as_ref()
                    .and_then(|name| layout.label(name, t.code()))
                    .map(str::to_owned)
                    .or_else(|| {
                        let slot = pad.asset_slot?;
                        device.asset_links.get(&slot)?.name().map(Cow::into_owned)
                    })
                    .or_else(|| {
                        layout
                            .label(pad.name.as_ref()?, t.code())
                            .map(str::to_owned)
                    });
                std::iter::once(named(pad.note, primary))
                    .chain(pad.articulations.iter().map(|articulation| {
                        named(
                            articulation.note,
                            layout
                                .label(&articulation.name, t.code())
                                .map(str::to_owned),
                        )
                    }))
                    .flatten()
                    .collect::<Vec<_>>()
            })
            .collect(),
    )
}

pub(crate) fn pad_bank<'a>(
    device: Option<&Device>,
    host: &'a dyn DevicePresentationHost,
) -> Option<&'a PadBank> {
    host.native_layout(device?.id)?.pad_bank.as_ref()
}

/// The rows of a new step clip on `track` in `t`: [`pad_rows`] when its instrument declares a pad
/// bank, else `None` (the arrangement then creates a MIDI clip).
pub fn new_clip_rows(
    t: Lang,
    track: &Track,
    host: &dyn DevicePresentationHost,
) -> Option<Vec<StepRowSpec>> {
    let device = instrument(track);
    let bank = pad_bank(device, host)?;
    Some(pad_rows(t, bank, &device_note_names(device, host, t)))
}

/// The rows of a new step clip for a plugin-declared pad bank: for each pad in bank order its
/// primary note, then its articulations with `default_row`, in declared order. `names` are the
/// bank's note names ([`device_note_names`]); a pad without one takes the S03 row name of its
/// position, a note without either its key name.
pub(crate) fn pad_rows(t: Lang, bank: &PadBank, names: &[NoteName]) -> Vec<StepRowSpec> {
    pad_notes(t, bank, names, |articulation| articulation.default_row)
        .map(|(note, name)| StepRowSpec { name, note })
        .collect()
}

/// The pad bank's notes with their row names: for each pad in bank order its primary note, then
/// its articulations that `keep` accepts. A note takes its name from `names`, else (a pad's
/// primary note) the S03 row name of the pad's position, else its key name.
fn pad_notes<'a>(
    t: Lang,
    bank: &'a PadBank,
    names: &'a [NoteName],
    keep: impl Fn(&PadNote) -> bool + Copy + 'a,
) -> impl Iterator<Item = (u8, String)> + 'a {
    let defaults = default_rows(t);
    bank.pads
        .iter()
        .enumerate()
        .flat_map(move |(index, pad)| {
            let default = defaults.get(index).map(|&(name, _)| name);
            std::iter::once((pad.note, default)).chain(
                pad.articulations
                    .iter()
                    .filter(move |articulation| keep(articulation))
                    .map(|articulation| (articulation.note, None)),
            )
        })
        .map(move |(note, default)| {
            let name = named(names, note)
                .or(default)
                .map_or_else(|| note_name(note), str::to_owned);
            (note, name)
        })
}

/// The trimmed name `names` gives `note`, if any.
fn named(names: &[NoteName], note: u8) -> Option<&str> {
    names
        .iter()
        .find(|n| n.key == note && !n.name.trim().is_empty())
        .map(|n| n.name.trim())
}

/// What the row header's menu offers for a pattern with rows on `used` notes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RowMenu {
    /// The pad bank's notes without a row, in bank order (per pad the primary note, then its
    /// articulations), with their names.
    pub instrument: Vec<(u8, String)>,
    /// Every other note without a row, rising, with the instrument's name where it has one.
    pub other: Vec<(u8, Option<String>)>,
}

/// The row header's menu entries in `t` for `bank` (if the instrument declares one) with the note
/// `names` of [`device_note_names`] and rows on `used` notes. The pad notes are named as
/// [`pad_rows`] names them.
pub(crate) fn row_menu(
    t: Lang,
    bank: Option<&PadBank>,
    names: &[NoteName],
    used: &[u8],
) -> RowMenu {
    let instrument: Vec<(u8, String)> = bank
        .into_iter()
        .flat_map(|bank| pad_notes(t, bank, names, |_| true))
        .filter(|(note, _)| !used.contains(note))
        .collect();
    let other = (0..=127)
        .filter(|note| !used.contains(note) && instrument.iter().all(|&(n, _)| n != *note))
        .map(|note| (note, named(names, note).map(str::to_owned)))
        .collect();
    RowMenu { instrument, other }
}

/// The name of a new row on `note`: the instrument's name for it, else the key name ("D#2").
pub(crate) fn new_row_name(names: &[NoteName], note: u8) -> String {
    named(names, note).map_or_else(|| note_name(note), str::to_owned)
}

/// The pad position or key name that appears next to this row's name: the pad position for a
/// pad grid's primary notes, else the key name (tabs have no pad positions).
pub(crate) fn device_row_label(bank: Option<&PadBank>, note: u8) -> String {
    match bank.filter(|bank| bank.presentation == PadPresentation::Grid) {
        Some(bank) => bank
            .pads
            .iter()
            .position(|pad| pad.note == note)
            .map_or_else(|| note_name(note), |pad| format!("P{}", pad + 1)),
        None => note_name(note),
    }
}

/// At most eight rows for pads on `notes`, named after `names` or the default row names of `t`
/// (the beat template's drum pads).
pub(crate) fn rows_for_pads(
    t: Lang,
    notes: impl Iterator<Item = u8>,
    names: &[NoteName],
) -> Vec<StepRowSpec> {
    default_rows(t)
        .iter()
        .zip(notes)
        .map(|(&(default, _), note)| spec(named(names, note).unwrap_or(default), note))
        .collect()
}

/// [`DEFAULT_STEP_ROWS`] with the names of `t`: the same notes, "Hat zu" and "Hat offen" are
/// "Closed Hat" and "Open Hat" in English. The names are content once a clip has them.
pub fn default_rows(t: Lang) -> [(&'static str, u8); 8] {
    let mut rows = DEFAULT_STEP_ROWS;
    rows[3].0 = t.default_name_hat_closed();
    rows[4].0 = t.default_name_hat_open();
    rows
}

/// The rows of a new step clip in German; see [`rows_for_in`].
pub fn rows_for(note_names: &[NoteName]) -> Vec<StepRowSpec> {
    rows_for_in(Lang::De, note_names)
}

/// The rows of a new step clip for `instrument` with the `note_names` it reports now (see the
/// module docs); the default names are those of `t`.
pub fn rows_for_in(t: Lang, note_names: &[NoteName]) -> Vec<StepRowSpec> {
    let defaults = default_rows(t);
    let mut named: Vec<&NoteName> = note_names
        .iter()
        .filter(|n| n.key <= 127 && !n.name.trim().is_empty())
        .collect();
    named.sort_by_key(|n| n.key);
    named.dedup_by_key(|n| n.key);
    if !named.is_empty() {
        return named
            .into_iter()
            .take(ROWS)
            .map(|n| spec(n.name.trim(), n.key))
            .collect();
    }
    defaults
        .iter()
        .map(|&(name, note)| spec(name, note))
        .collect()
}

fn spec(name: &str, note: u8) -> StepRowSpec {
    StepRowSpec {
        name: name.to_owned(),
        note,
    }
}

/// The names `pattern`'s rows show: the instrument's note name for the row's key where it has
/// one, else the stored name.
pub fn row_names(pattern: &StepClip, note_names: &[NoteName]) -> Vec<String> {
    pattern
        .rows
        .iter()
        .map(|r| {
            note_names
                .iter()
                .find(|n| n.key == r.note && !n.name.trim().is_empty())
                .map_or_else(|| r.name.clone(), |n| n.name.trim().to_owned())
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn name(key: u8, name: &str) -> NoteName {
        NoteName {
            kind: Default::default(),
            german: None,
            key,
            channel: None,
            name: name.into(),
        }
    }

    fn pairs(rows: &[StepRowSpec]) -> Vec<(&str, u8)> {
        rows.iter().map(|r| (r.name.as_str(), r.note)).collect()
    }

    #[test]
    fn a_native_pad_bank_preserves_declared_order_and_labels() {
        use komponist_plugin_contract::native_layout::Pad;

        let bank = PadBank {
            pads: vec![
                Pad {
                    note: 61,
                    asset_slot: Some(9),
                    name: None,
                    note_name: None,
                    articulations: Vec::new(),
                },
                Pad {
                    note: 23,
                    asset_slot: Some(4),
                    name: None,
                    note_name: None,
                    articulations: Vec::new(),
                },
            ],
            presentation: Default::default(),
            overview: false,
            activity_tap: None,
            follow_param: None,
        };
        let rows = pad_rows(Lang::En, &bank, &[name(23, " Snare sample ")]);
        assert_eq!(pairs(&rows), [("Kick", 61), ("Snare sample", 23)]);
        assert_eq!(device_row_label(Some(&bank), 61), "P1");
        assert_eq!(device_row_label(Some(&bank), 23), "P2");
        assert_eq!(device_row_label(Some(&bank), 48), note_name(48));
        // Tabs have no pad positions: their rows show the key.
        let tabs = PadBank {
            presentation: PadPresentation::Tabs,
            ..bank
        };
        assert_eq!(device_row_label(Some(&tabs), 61), note_name(61));
    }

    fn pad(
        note: u8,
        articulations: &[(u8, bool)],
    ) -> komponist_plugin_contract::native_layout::Pad {
        use komponist_plugin_contract::native_layout::{Pad, PadNote};
        Pad {
            note,
            asset_slot: None,
            name: None,
            note_name: None,
            articulations: articulations
                .iter()
                .map(|&(note, default_row)| PadNote {
                    note,
                    name: Default::default(),
                    default_row,
                })
                .collect(),
        }
    }

    fn bank(pads: Vec<komponist_plugin_contract::native_layout::Pad>) -> PadBank {
        PadBank {
            pads,
            presentation: PadPresentation::Tabs,
            overview: true,
            activity_tap: None,
            follow_param: None,
        }
    }

    /// Kessel's kit (concept §3): kick; snare with rimshot, cross-stick and clap; hats closed
    /// with open and pedal; three toms; ride with its bell; crash.
    fn kessel() -> (PadBank, Vec<NoteName>) {
        let bank = bank(vec![
            pad(36, &[]),
            pad(38, &[(40, true), (37, false), (39, false)]),
            pad(42, &[(46, true), (44, false)]),
            pad(48, &[]),
            pad(45, &[]),
            pad(43, &[]),
            pad(51, &[(53, false)]),
            pad(49, &[]),
        ]);
        let names = [
            (36, "Bassdrum"),
            (38, "Snare"),
            (40, "Rimshot"),
            (37, "Rimclick"),
            (39, "Clap"),
            (42, "Hat zu"),
            (46, "Hat offen"),
            (44, "Pedal"),
            (48, "Tom 1"),
            (45, "Tom 2"),
            (43, "Tom 3"),
            (51, "Ride"),
            (53, "Glocke"),
            (49, "Crash"),
        ]
        .map(|(key, text)| name(key, text))
        .to_vec();
        (bank, names)
    }

    #[test]
    fn a_pad_bank_gives_its_pads_then_their_default_row_articulations() {
        let (kit, names) = kessel();
        let rows = pad_rows(Lang::De, &kit, &names);
        assert_eq!(
            pairs(&rows),
            [
                ("Bassdrum", 36),
                ("Snare", 38),
                ("Rimshot", 40),
                ("Hat zu", 42),
                ("Hat offen", 46),
                ("Tom 1", 48),
                ("Tom 2", 45),
                ("Tom 3", 43),
                ("Ride", 51),
                ("Crash", 49),
            ],
            "ten rows in kit order, more than the eight GM rows"
        );
        // Without names: the S03 names by pad position, then key names; an articulation has no
        // position.
        let nameless = bank((0..10).map(|i| pad(60 + i, &[])).collect());
        let mut with_articulation = nameless.clone();
        with_articulation.pads[0].articulations = pad(0, &[(90, true)]).articulations;
        let rows = pad_rows(Lang::En, &with_articulation, &[]);
        assert_eq!(rows.len(), 11);
        assert_eq!(
            pairs(&rows[..3]),
            [("Kick", 60), ("F#6", 90), ("Snare", 61)]
        );
        assert_eq!(pairs(&rows[8..]), [("Perc", 67), ("G#4", 68), ("A4", 69)]);
    }

    #[test]
    fn the_row_menu_offers_the_unused_pad_notes_then_every_other_note() {
        let (bank, names) = kessel();
        let used: Vec<u8> = pad_rows(Lang::De, &bank, &names)
            .iter()
            .map(|row| row.note)
            .collect();
        let menu = row_menu(Lang::De, Some(&bank), &names, &used);
        assert_eq!(
            menu.instrument,
            [
                (37, "Rimclick"),
                (39, "Clap"),
                (44, "Pedal"),
                (53, "Glocke")
            ]
            .map(|(note, name)| (note, name.to_owned()))
        );
        assert_eq!(menu.other.len(), 128 - 14);
        assert!(menu.other.windows(2).all(|w| w[0].0 < w[1].0));
        assert!(menu.other.iter().all(|(note, name)| {
            !used.contains(note) && name.is_none() && menu.instrument.iter().all(|i| i.0 != *note)
        }));
        // A removed pad row comes back first; without a bank only the other notes, named after
        // the instrument where it names them.
        let menu = row_menu(Lang::De, Some(&bank), &names, &used[1..]);
        assert_eq!(menu.instrument[0], (36, "Bassdrum".to_owned()));
        let gm = row_menu(Lang::De, None, &[name(36, "808 Kick")], &[38]);
        assert!(gm.instrument.is_empty());
        assert_eq!(gm.other.len(), 127);
        assert_eq!(gm.other[36], (36, Some("808 Kick".to_owned())));
        // Pads without names: the S03 names by position, as a new clip's rows have them.
        let nameless = self::bank((0..5).map(|i| pad(60 + i, &[])).collect());
        let menu = row_menu(Lang::En, Some(&nameless), &[], &[60, 61]);
        assert_eq!(
            menu.instrument,
            [(62, "Clap"), (63, "Closed Hat"), (64, "Open Hat")]
                .map(|(note, name)| (note, name.to_owned()))
        );
        assert_eq!(new_row_name(&names, 39), "Clap");
        assert_eq!(new_row_name(&names, 41), "F2");
    }

    #[test]
    fn the_default_rows_are_named_in_the_language() {
        assert_eq!(default_rows(Lang::De), DEFAULT_STEP_ROWS);
        let gm = default_rows(Lang::En).to_vec();
        assert_eq!(pairs(&rows_for_in(Lang::En, &[])), gm);
        assert_eq!(gm[3], ("Closed Hat", 42));
        // A name the instrument reports wins in every language.
        let named = [name(36, "808 Kick")];
        assert_eq!(rows_for_in(Lang::En, &named)[0].name, "808 Kick");
    }

    #[test]
    fn note_names_decide_the_rows_in_key_order() {
        // Unordered, a duplicate key, an empty name, more than eight names.
        let mut names = vec![name(40, "Hat"), name(36, " Kick "), name(37, "Snare")];
        names.push(name(36, "Kick again"));
        names.push(name(38, "  "));
        names.extend((50..60).map(|k| name(k, &format!("Key {k}"))));
        let rows = rows_for(&names);
        assert_eq!(rows.len(), ROWS);
        assert_eq!(
            pairs(&rows[..4]),
            [("Kick", 36), ("Snare", 37), ("Hat", 40), ("Key 50", 50)]
        );
        assert_eq!(pairs(&rows[7..]), [("Key 54", 54)]);
    }
}
