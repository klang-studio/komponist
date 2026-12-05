//! Tempo suggestion for imported audio (#454, tempo-suggestion proposal, variant A, internal
//! notes): the detected tempo of the source as a chip after the original tempo (toolbar) or a
//! row of its own (inspector), the tempo menu both open, and the detected tempo a switch from
//! Fixed to Warp or Re-Pitch takes along. Finishing an analysis never changes the project.
use super::source::Source;
use crate::project_io::fmt_bpm;
use crate::views::ViewCtx;
use crate::{Action, EditAction};
use egui::{Response, Role, Ui, WidgetInfo};
use komponist_audiofile::{TempoEstimate, TempoState};
use komponist_model::{AudioClip, Clip, ClipTimeMode, Project, Tempo, edits::AudioClipProp};
use komponist_tokens::egui_support::color32;
use komponist_tokens::{color, size, typography};
use komponist_ui::widgets::{
    context_menu::{ContextMenu, Entry},
    suggestion::Chip,
};

/// An estimate this close to the original tempo matches it: the field shows two decimals, and the
/// estimate's own grid is finer than that (proposal §2).
pub const MATCH_BPM: f64 = 0.05;
/// The least confidence with which a switch from Fixed to Warp or Re-Pitch takes the detected tempo
/// along (owner decision Q2). Below it, the chip still offers the tempo.
pub const SWITCH_CONFIDENCE: f32 = 0.5;
/// The original tempo still is the import value when it equals the project tempo this closely
/// (owner decision Q3: no model flag; import sets exactly the project tempo).
pub const IMPORT_TEMPO_EPSILON: f64 = 0.005;

/// What the toolbar shows after the original tempo.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Suggestion {
    /// The analysis runs: a muted „Tempo wird erkannt …“.
    Detecting,
    /// The detected tempo differs from the original tempo: the chip.
    Differs(TempoEstimate),
    /// The detected tempo is the original tempo: a muted „✓ erkannt“.
    Matches,
}

/// The suggestion for `a`'s active source; `None` when nothing was analysed, no stable tempo was
/// found or the analysis failed (the „…“ menu says which).
pub fn suggestion(a: &AudioClip, source: &Source) -> Option<Suggestion> {
    suggestion_for(a, &source.file.as_ref()?.tempo_state())
}

fn suggestion_for(a: &AudioClip, state: &TempoState) -> Option<Suggestion> {
    match state {
        TempoState::Pending => Some(Suggestion::Detecting),
        TempoState::Ready(Some(estimate)) => Some(differs(a, *estimate)),
        TempoState::Idle | TempoState::Ready(None) | TempoState::Failed(_) => None,
    }
}

fn differs(a: &AudioClip, estimate: TempoEstimate) -> Suggestion {
    if (estimate.bpm - a.original_tempo.bpm).abs() > MATCH_BPM {
        Suggestion::Differs(estimate)
    } else {
        Suggestion::Matches
    }
}

/// The detected tempo a switch away from Fixed takes along, in the same undo step: only from
/// Fixed, with a differing estimate of at least [`SWITCH_CONFIDENCE`], while the original tempo is
/// still the import value (the project tempo, which is constant along the timeline).
pub fn switch_tempo(a: &AudioClip, project: &Project, source: &Source) -> Option<Tempo> {
    switch_tempo_for(a, project.tempo, &source.file.as_ref()?.tempo_state())
}

fn switch_tempo_for(a: &AudioClip, project_tempo: Tempo, state: &TempoState) -> Option<Tempo> {
    let fixed = !a.warp_enabled() && a.time_mode == ClipTimeMode::Fixed;
    let untouched = (a.original_tempo.bpm - project_tempo.bpm).abs() < IMPORT_TEMPO_EPSILON;
    match suggestion_for(a, state)? {
        Suggestion::Differs(estimate)
            if fixed
                && untouched
                && estimate.confidence >= SWITCH_CONFIDENCE
                && (Tempo::MIN_BPM..=Tempo::MAX_BPM).contains(&estimate.bpm) =>
        {
            Some(Tempo::new(estimate.bpm))
        }
        _ => None,
    }
}

/// The two-decimal BPM of the original-tempo field („180.00“).
pub fn bpm_text(bpm: f64) -> String {
    format!("{bpm:.2}")
}

/// The confidence as a percentage („82“).
fn percent(estimate: &TempoEstimate) -> String {
    format!("{:.0}", estimate.confidence * 100.0)
}

/// An action of the tempo part of the menus.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TempoAction {
    /// Start (or retry) the analysis.
    Detect,
    /// Set the original tempo: one undo step.
    Apply(Tempo),
}

/// The tempo part of the file menu, also the whole menu of the chip: the state or the estimate
/// with its confidence, „Tempo erneut erkennen“ after a failure, and the estimate, its half and
/// its double within 40–240 BPM. Owned labels with their action and whether they are enabled.
pub fn entries(
    t: komponist_i18n::Lang,
    state: Option<&TempoState>,
) -> Vec<(String, TempoAction, bool)> {
    let description = match state {
        Some(TempoState::Pending) => t.audio_tempo_analyzing().to_owned(),
        Some(TempoState::Ready(Some(value))) => {
            t.audio_tempo_estimate(fmt_bpm(value.bpm), percent(value))
        }
        Some(TempoState::Ready(None)) => t.audio_tempo_unknown().to_owned(),
        Some(TempoState::Failed(_)) => t.audio_tempo_failed().to_owned(),
        _ => t.audio_tempo_detect().to_owned(),
    };
    let mut out = vec![(
        description,
        TempoAction::Detect,
        matches!(state, Some(TempoState::Idle)),
    )];
    if matches!(state, Some(TempoState::Failed(_))) {
        out.push((t.audio_tempo_retry().to_owned(), TempoAction::Detect, true));
    }
    if let Some(TempoState::Ready(Some(value))) = state {
        let half = (value.bpm * 50.0).round() / 100.0;
        let double = value.bpm * 2.0;
        for (bpm, label) in [
            (value.bpm, t.audio_tempo_use(fmt_bpm(value.bpm))),
            (half, t.audio_tempo_use_half(fmt_bpm(half))),
            (double, t.audio_tempo_use_double(fmt_bpm(double))),
        ] {
            if (Tempo::MIN_BPM..=Tempo::MAX_BPM).contains(&bpm) {
                out.push((label, TempoAction::Apply(Tempo::new(bpm)), true));
            }
        }
    }
    out
}

/// Carries out a tempo action for `clip`.
pub fn act(ui: &Ui, ctx: &mut ViewCtx<'_>, clip: &Clip, source: &Source, action: TempoAction) {
    match action {
        TempoAction::Detect => {
            if let Some(file) = &source.file {
                let repaint = ui.ctx().clone();
                file.request_tempo(move || repaint.request_repaint());
            }
        }
        TempoAction::Apply(tempo) => ctx.send(Action::Edit(EditAction::SetAudioClipProp {
            clip: clip.id,
            prop: AudioClipProp::OriginalTempo(tempo),
        })),
    }
}

/// Opens the tempo menu below `response` on a click and shows it while it is open.
fn menu(ui: &mut Ui, ctx: &mut ViewCtx<'_>, clip: &Clip, source: &Source, response: &Response) {
    if response.clicked() {
        ContextMenu::<TempoAction>::open_at(ui.ctx(), response.id, response.rect.left_bottom());
        // The opening press may share this frame with the release of an accessibility click.
        ui.ctx().request_repaint();
        return;
    }
    if !ContextMenu::<TempoAction>::is_open(ui.ctx(), response.id) {
        return;
    }
    let state = source.file.as_ref().map(|file| file.tempo_state());
    let owned = entries(ctx.lang, state.as_ref());
    let items: Vec<Entry<'_, TempoAction>> = owned
        .iter()
        .map(|(label, action, enabled)| {
            let entry = Entry::action(label, *action);
            if *enabled { entry } else { entry.disabled() }
        })
        .collect();
    if let Some(action) = ContextMenu::new(ctx.lang.audio_tempo_menu(), &items).show_on(response) {
        act(ui, ctx, clip, source, action);
    }
}

/// A muted note in `type.value.s` `text.3` with an accessible name of its own.
fn note(ui: &mut Ui, text: &str, name: &str) {
    let response = ui.add(
        egui::Label::new(
            egui::RichText::new(text)
                .font(komponist_ui::fonts::font_id(&typography::VALUE_S))
                .color(color32(color::TEXT_3)),
        )
        .extend(),
    );
    response.widget_info(|| WidgetInfo::labeled(Role::Label, true, name));
    komponist_ui::widgets::accesskit(&response, |node| node.set_label(name));
}

/// The text the toolbar shows after the original tempo, for layouts that reserve its room.
pub fn toolbar_text(t: komponist_i18n::Lang, suggestion: Suggestion) -> String {
    match suggestion {
        Suggestion::Detecting => t.audio_tempo_detecting().to_owned(),
        Suggestion::Differs(estimate) => t.audio_tempo_detected(bpm_text(estimate.bpm)),
        Suggestion::Matches => t.audio_tempo_matches().to_owned(),
    }
}

/// The width the toolbar needs after the original tempo (0 without a suggestion).
pub fn toolbar_width(ui: &Ui, t: komponist_i18n::Lang, suggestion: Option<Suggestion>) -> f32 {
    let Some(suggestion) = suggestion else {
        return 0.0;
    };
    let text = toolbar_text(t, suggestion);
    match suggestion {
        Suggestion::Differs(_) => Chip::width_for(ui, &text),
        _ => {
            let style = typography::VALUE_S;
            komponist_ui::widgets::galley(
                ui,
                &text,
                komponist_ui::fonts::font_id(&style),
                style.line_height,
            )
            .size()
            .x
            .ceil()
        }
    }
}

/// The toolbar part after the original tempo: the chip, or a muted note while analysing or when
/// the tempo matches.
pub fn toolbar(
    ui: &mut Ui,
    ctx: &mut ViewCtx<'_>,
    clip: &Clip,
    source: &Source,
    suggestion: Option<Suggestion>,
) {
    let t = ctx.lang;
    let Some(suggestion) = suggestion else {
        return;
    };
    let text = toolbar_text(t, suggestion);
    match suggestion {
        Suggestion::Detecting => note(ui, &text, &text),
        Suggestion::Matches => note(ui, &text, t.audio_tempo_matches_name()),
        Suggestion::Differs(estimate) => {
            let name = t.audio_tempo_suggestion(bpm_text(estimate.bpm));
            let value = t.audio_tempo_confidence(percent(&estimate));
            let response = ui.add(Chip::new(&text, &name).value(&value));
            menu(ui, ctx, clip, source, &response);
        }
    }
}

/// The inspector row below „Modus · Originaltempo“ while a differing suggestion exists:
/// „Erkannt 180.00 BPM“, „Übernehmen“ (one undo step) and ▾ for the menu. Its height, `None`
/// without. The caller reads [`suggestion`] once per frame and passes it to both.
pub fn inspector_row_height(suggestion: Option<Suggestion>) -> Option<f32> {
    matches!(suggestion, Some(Suggestion::Differs(_))).then_some(size::CONTROL)
}

/// Shows the inspector row in `rect` (see [`inspector_row_height`]) for the same `suggestion`.
pub fn inspector_row(
    ui: &mut Ui,
    rect: egui::Rect,
    ctx: &mut ViewCtx<'_>,
    clip: &Clip,
    source: &Source,
    suggestion: Option<Suggestion>,
) {
    use komponist_ui::widgets::{button::Button, metrics::suggestion as sm};
    let Some(Suggestion::Differs(estimate)) = suggestion else {
        return;
    };
    let t = ctx.lang;
    komponist_ui::widgets::suggestion::paint_frame(ui, rect);
    let bpm = bpm_text(estimate.bpm);
    let text = t.audio_tempo_detected(&bpm);
    let value = t.audio_tempo_confidence(percent(&estimate));
    let inner = egui::Rect::from_min_max(
        rect.min + egui::vec2(sm::ROW_PADDING_X[0], 0.0),
        rect.max - egui::vec2(sm::ROW_PADDING_X[1], 0.0),
    );
    let mut row = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(inner)
            .id_salt("audio-tempo-suggestion")
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    let response = row.add(
        egui::Label::new(
            egui::RichText::new(&text)
                .font(komponist_ui::fonts::font_id(&typography::VALUE_S))
                .color(color32(color::ACCENT)),
        )
        .extend(),
    );
    response.widget_info(|| WidgetInfo::labeled(Role::Label, true, &text));
    row.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = komponist_tokens::space::SPACE_1;
        let name = t.audio_tempo_suggestion(&bpm);
        let more = ui.add(Button::icon(komponist_tokens::Icon::ChevronDown, &name).compact());
        komponist_ui::widgets::accesskit(&more, |node| node.set_value(value.as_str()));
        let apply_name = t.audio_tempo_apply_name(&bpm);
        let apply = ui.add(
            Button::primary(t.audio_tempo_apply())
                .compact()
                .small()
                .name(&apply_name),
        );
        komponist_ui::widgets::accesskit(&apply, |node| node.set_value(value.as_str()));
        if apply.clicked() {
            act(
                ui,
                ctx,
                clip,
                source,
                TempoAction::Apply(Tempo::new(estimate.bpm)),
            );
        }
        menu(ui, ctx, clip, source, &more);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use komponist_model::AudioFile;

    fn clip(original: f64) -> AudioClip {
        AudioClip::new(
            AudioFile::new(
                std::path::Path::new("/missing/loop.wav"),
                None,
                384000,
                48000,
                2,
            ),
            0,
            Tempo::new(original),
        )
    }

    fn ready(bpm: f64, confidence: f32) -> TempoState {
        TempoState::Ready(Some(TempoEstimate { bpm, confidence }))
    }

    #[test]
    fn the_suggestion_differs_only_beyond_the_field_precision() {
        let a = clip(120.0);
        assert_eq!(suggestion_for(&a, &TempoState::Idle), None);
        assert_eq!(suggestion_for(&a, &TempoState::Ready(None)), None);
        assert_eq!(
            suggestion_for(&a, &TempoState::Pending),
            Some(Suggestion::Detecting)
        );
        assert_eq!(
            suggestion_for(&a, &ready(120.04, 0.9)),
            Some(Suggestion::Matches)
        );
        assert!(matches!(
            suggestion_for(&a, &ready(120.06, 0.9)),
            Some(Suggestion::Differs(_))
        ));
    }

    #[test]
    fn a_switch_takes_a_confident_tempo_along_only_from_an_untouched_fixed_clip() {
        let project = Tempo::new(124.0);
        let a = clip(124.0);
        assert_eq!(
            switch_tempo_for(&a, project, &ready(90.0, 0.5)),
            Some(Tempo::new(90.0))
        );
        assert_eq!(switch_tempo_for(&a, project, &ready(90.0, 0.49)), None);
        assert_eq!(switch_tempo_for(&a, project, &ready(124.0, 0.9)), None);
        assert_eq!(switch_tempo_for(&a, project, &TempoState::Pending), None);
        // A tempo the user typed is kept.
        assert_eq!(
            switch_tempo_for(&clip(100.0), project, &ready(90.0, 0.9)),
            None
        );
        // Only from Fixed.
        let mut repitch = clip(124.0);
        repitch.time_mode = ClipTimeMode::RePitch;
        assert_eq!(switch_tempo_for(&repitch, project, &ready(90.0, 0.9)), None);
        let mut warp = clip(124.0);
        warp.warp = Some(komponist_model::AudioWarp::new(true));
        assert_eq!(switch_tempo_for(&warp, project, &ready(90.0, 0.9)), None);
    }
}
