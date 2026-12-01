//! The editor's template actions: the entries of the two „Vorlage“ / "Template" menus (Pixel
//! proposal, sheets 03 and 05; action dropdown plus the graph's context menu, `DECISIONS.md` Q10).
//!
//! An action id is opaque to the host and unique in the device: `100 × (lane + 1) + n` for the
//! `n`-th template (1-based) of a sequence lane, [`WAVE_BASE`]` + n` for the `n`-th wave template.
//! A sequence template writes its values from step 1 and sets its lane's length, loop and release
//! step (device-data note Q-B); the echo template also raises the release ramp
//! ([`Template::raised_release`]).

use komponist_i18n::Lang;

use crate::data::{Lane, Template, WAVE_LEN, templates};

/// The first id of the wave templates (the next one is `WAVE_BASE + 1`).
pub const WAVE_BASE: u32 = 700;

/// What an action does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    /// Load a sequence template into its lane.
    Sequence(Lane, Template),
    /// Load a wave template into the drawn wave.
    Wave(&'static [u8; WAVE_LEN]),
}

/// The templates of `lane`, in menu order.
pub fn lane_templates(lane: Lane) -> &'static [Template] {
    match lane {
        Lane::Vol => &templates::VOLUME,
        Lane::Arp => &templates::ARP,
        Lane::Pitch => &templates::PITCH,
        Lane::Fine => &templates::FINE,
        Lane::Shape => &templates::SHAPE,
        Lane::Pw => &templates::PW,
    }
}

/// The action id of template `index` (0-based) of `lane`.
pub fn sequence_id(lane: Lane, index: usize) -> u32 {
    100 * (lane.index() as u32 + 1) + index as u32 + 1
}

/// The action id of wave template `index` (0-based).
pub fn wave_id(index: usize) -> u32 {
    WAVE_BASE + index as u32 + 1
}

/// The action of `id`; `None` for an id that is no template.
pub fn action(id: u32) -> Option<Action> {
    let index = (id % 100).checked_sub(1)? as usize;
    match id / 100 {
        7 => templates::WAVES
            .get(index)
            .map(|(_, wave)| Action::Wave(wave)),
        lane @ 1..=6 => {
            let lane = Lane::ALL[lane as usize - 1];
            lane_templates(lane)
                .get(index)
                .map(|template| Action::Sequence(lane, *template))
        }
        _ => None,
    }
}

/// The name of the template with language-free id `id` in `t` (a sequence or a wave template).
pub fn template_name(t: Lang, id: &str) -> &'static str {
    match id {
        "pluck" => t.choice_pixel_template_pluck(),
        "decay" => t.choice_pixel_template_decay(),
        "hold" => t.choice_pixel_template_hold(),
        "tremolo" => t.choice_pixel_template_tremolo(),
        "echo" => t.choice_pixel_template_echo(),
        "swell" => t.choice_pixel_template_swell(),
        "major" => t.choice_pixel_template_major(),
        "minor" => t.choice_pixel_template_minor(),
        "major_7" => t.choice_pixel_template_major_7(),
        "octave" => t.choice_pixel_template_octave(),
        "fifth" => t.choice_pixel_template_fifth(),
        "drop" => t.choice_pixel_template_drop(),
        "rise" => t.choice_pixel_template_rise(),
        "wobble" => t.choice_pixel_template_wobble(),
        "kick" => t.choice_pixel_template_kick(),
        "snare" => t.choice_pixel_template_snare(),
        "sweep" => t.choice_pixel_template_sweep(),
        "saw" => t.choice_pixel_template_saw(),
        "sine" => t.choice_pixel_template_sine(),
        "organ" => t.choice_pixel_template_organ(),
        "bass" => t.choice_pixel_template_bass(),
        "bell" => t.choice_pixel_template_bell(),
        "steps" => t.choice_pixel_template_steps(),
        _ => unreachable!("template {id}"),
    }
}

/// The menu of `lane`'s templates in `t`: `(action id, name)` in menu order.
pub fn sequence_menu(t: Lang, lane: Lane) -> Vec<(u32, &'static str)> {
    lane_templates(lane)
        .iter()
        .enumerate()
        .map(|(index, template)| (sequence_id(lane, index), template_name(t, template.id)))
        .collect()
}

/// The menu of the wave templates in `t`.
pub fn wave_menu(t: Lang) -> Vec<(u32, &'static str)> {
    templates::WAVES
        .iter()
        .enumerate()
        .map(|(index, (id, _))| (wave_id(index), template_name(t, id)))
        .collect()
}
