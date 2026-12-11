//! Track toggles M S R I (`tgl`, `toggleRows` of the design system): 18 × 16, `radius.s`, letter
//! in Mono 10 semibold.
//!
//! | | off | hover | on |
//! |---|---|---|---|
//! | M Mute | surface.4, text.2 | surface.5, text.1 | state.mute (text.2), surface.0 |
//! | in a track header | surface.4, text.1 | surface.5, text.1 | (as above) |
//! | S Solo | | | state.solo, surface.0 |
//! | R Record-Arm | | | state.record, text.1 |
//! | I Monitoring | | | state.play, surface.0 |
//!
//! R and I show a symbol instead of the letter (owner decision 2026-11-14, like Reaper): R a
//! filled record circle, I the Lucide `volume-2` speaker; M and S keep their letters. In a row
//! the toggles R and I stand [`metrics::TOGGLE_GROUP_GAP`] apart from M and S. Monitoring is
//! green (the design system has it accent blue).
//!
//! In a track header ([`TrackToggle::header`]; button reference design, owner, 2026-12-10) a
//! toggle is [`metrics::HEADER_TOGGLE`] large (letter and symbol keep their size), plastic
//! ([`super::surface::plastic`]) and shows its letter or symbol in text.1 while off; mixer strips
//! and the step sequencer keep the flat 18 × 16 look.
//!
//! I off on an armed track (it monitors anyway, auto-monitoring) shows the same implied look,
//! with "durch Record-Arm" in the tooltip and as AccessKit value.
//!
//! "Stumm durch Solo" (M implied by a solo elsewhere): surface.2 with a 1 px text.3 contour,
//! letter text.2. It is no click target of its own; M stays clickable. Disabled: surface.2 and
//! text.4 when off; an "on" toggle keeps its colours, so the value stays readable.
//!
//! Interaction ([`ToggleEvent`]): the toggle acts on **pointer press**, so a press can turn
//! into a drag across the other tracks ("Ziehen über Spuren überträgt den Zustand"). The widget
//! reports the press and the sweep; the caller (the arrangement) applies the value to the tracks
//! the pointer crosses. Alt-press on Solo or Record-Arm asks for "only this track". The caller
//! owns the track state; the widget only shows `on` and `implied`.
//!
//! Track toggles take no keyboard focus: M · S · R act on the selected tracks when the
//! arrangement is focused (app keymap). AccessKit can click them.

use egui::{Color32, Id, PointerButton, Pos2, Response, Role, Sense, Ui, Vec2, WidgetInfo, pos2};
use komponist_tokens::Icon;
use komponist_tokens::egui_support::color32;
use komponist_tokens::typography;
use komponist_tokens::{Srgba, color, radius, size, space};

use super::metrics;
use super::tooltip::Tip;
use crate::Lang;
use crate::platform::Platform;
use crate::state::{self, State};
use crate::{focus, px};

/// Which flag a track toggle switches.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ToggleKind {
    /// M: mute.
    Mute,
    /// S: solo.
    Solo,
    /// R: record arm.
    Arm,
    /// I: input monitoring.
    Monitor,
}

impl ToggleKind {
    /// M S R I in the order of the track header.
    pub const ALL: [Self; 4] = [Self::Mute, Self::Solo, Self::Arm, Self::Monitor];

    /// The letter on the toggle.
    pub const fn letter(self) -> &'static str {
        match self {
            Self::Mute => "M",
            Self::Solo => "S",
            Self::Arm => "R",
            Self::Monitor => "I",
        }
    }

    /// `true` for the toggles drawn with a symbol instead of a letter (R and I).
    pub const fn has_symbol(self) -> bool {
        matches!(self, Self::Arm | Self::Monitor)
    }

    /// The x offset of toggle `index` of [`Self::ALL`] in a row with `gap` between toggles and
    /// the extra group gap before R: `index × (width + gap)`, plus the group gap from R on.
    pub fn row_offset(index: usize, width: f32, gap: f32) -> f32 {
        let extra = if index >= 2 {
            metrics::TOGGLE_GROUP_GAP
        } else {
            0.0
        };
        index as f32 * (width + gap) + extra
    }

    /// The name in `t` ("Mute", "Solo", "Record-Arm", "Monitoring"), as in the design system.
    pub fn name(self, t: Lang) -> &'static str {
        match self {
            Self::Mute => t.ui_toggle_mute(),
            Self::Solo => t.ui_toggle_solo(),
            Self::Arm => t.ui_toggle_arm(),
            Self::Monitor => t.ui_toggle_monitor(),
        }
    }

    /// Surface and letter colour when on.
    pub const fn on_colors(self) -> (Srgba, Srgba) {
        match self {
            Self::Mute => (color::STATE_MUTE, color::SURFACE_0),
            Self::Solo => (color::STATE_SOLO, color::SURFACE_0),
            Self::Arm => (color::STATE_RECORD, color::TEXT_1),
            Self::Monitor => (color::STATE_PLAY, color::SURFACE_0),
        }
    }

    /// `true` if Alt-click makes it exclusive ("Solo bzw. Arm exklusiv: nur diese Spur").
    pub const fn alt_exclusive(self) -> bool {
        matches!(self, Self::Solo | Self::Arm)
    }

    /// The tooltip in `t`. `implied` adds "stumm durch Solo" to Mute.
    pub fn tip(self, t: Lang, implied: bool) -> Tip<'static> {
        let name = self.name(t);
        match self {
            Self::Mute if implied => Tip::new(name)
                .shortcut("M")
                .detail(t.ui_toggle_mute_implied()),
            Self::Mute => Tip::new(name).shortcut("M"),
            Self::Solo => Tip::new(name).shortcut("S").detail(
                Platform::current().pick(t.ui_toggle_solo_detail(), t.ui_toggle_solo_detail_mac()),
            ),
            Self::Arm => Tip::new(name).shortcut("R").detail(
                Platform::current().pick(t.ui_toggle_arm_detail(), t.ui_toggle_arm_detail_mac()),
            ),
            Self::Monitor if implied => Tip::new(name).detail(t.ui_toggle_monitor_implied()),
            Self::Monitor => Tip::new(name),
        }
    }
}

/// Colours of a track toggle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ToggleLook {
    /// Surface.
    pub fill: Color32,
    /// Letter.
    pub text: Color32,
    /// The 1 px inner contour of "stumm durch Solo", if shown.
    pub contour: Option<Color32>,
    /// Draw the focus ring.
    pub focus_ring: bool,
}

/// The [`ToggleLook`] of a `kind` toggle that is `on` (or `implied`: muted by a solo elsewhere)
/// in `state`; `header` is the look of a track header (text.1 while off).
pub fn look(kind: ToggleKind, on: bool, implied: bool, state: State, header: bool) -> ToggleLook {
    let focus_ring = state.focused && !state.disabled;
    // Disabled: "Werte bleiben lesbar", so an "on" toggle keeps its colours (without hover).
    if state.disabled && !on {
        return ToggleLook {
            fill: color32(color::SURFACE_2),
            text: color32(color::TEXT_4),
            contour: implied.then(|| color32(color::TEXT_4)),
            focus_ring,
        };
    }
    let (fill, text, contour) = if on {
        let (f, t) = kind.on_colors();
        (color32(f), color32(t), None)
    } else if implied {
        (
            color32(color::SURFACE_2),
            state::text_for(color::TEXT_2, state),
            Some(color32(color::TEXT_3)),
        )
    } else {
        let text = if header {
            color32(color::TEXT_1)
        } else {
            state::text_for(color::TEXT_2, state)
        };
        (state::surface_for(4, state), text, None)
    };
    ToggleLook {
        fill,
        text,
        contour,
        focus_ring,
    }
}

/// Paints the symbol of an R or I toggle centred in `rect` in `ink`: the record circle or the
/// speaker. Returns `false` (and paints nothing) for M and S.
pub fn paint_symbol(
    painter: &egui::Painter,
    rect: egui::Rect,
    kind: ToggleKind,
    ink: Color32,
) -> bool {
    let ppp = painter.pixels_per_point();
    match kind {
        ToggleKind::Arm => {
            let d = metrics::TOGGLE_RECORD_DOT;
            let c = pos2(
                px::snap(rect.center().x - d / 2.0, ppp) + d / 2.0,
                px::snap(rect.center().y - d / 2.0, ppp) + d / 2.0,
            );
            crate::icons::paint_record(
                painter,
                egui::Rect::from_center_size(c, Vec2::splat(d)),
                ink,
            );
            true
        }
        ToggleKind::Monitor => {
            let s = metrics::TOGGLE_MONITOR_ICON;
            let r = egui::Rect::from_min_size(
                pos2(
                    px::snap(rect.center().x - s / 2.0, ppp),
                    px::snap(rect.center().y - s / 2.0, ppp),
                ),
                Vec2::splat(s),
            );
            crate::timeline::paint_icon(painter, r, Icon::Volume2, ink);
            true
        }
        ToggleKind::Mute | ToggleKind::Solo => false,
    }
}

/// What a track toggle asks the caller to do.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ToggleEvent {
    /// Set the flag of this track to `value` (pointer press, AccessKit click). With
    /// `exclusive` (Alt-press on Solo or Record-Arm), set it on this track only and clear it on
    /// all others; `value` is then `true`.
    Set {
        /// The new value for this track.
        value: bool,
        /// Only this track.
        exclusive: bool,
    },
    /// The press on this toggle is being dragged: the pointer moved from `from` to `to` in this
    /// pass. Set the flag to `value` (the one the press set) on every track whose toggle row the
    /// segment crosses, including tracks skipped by a fast move.
    Sweep {
        /// The value to apply.
        value: bool,
        /// Pointer position at the previous pass of the gesture (the press position at first).
        from: Pos2,
        /// Pointer position now.
        to: Pos2,
    },
}

/// A track toggle with its event.
#[derive(Debug)]
pub struct ToggleResponse {
    /// The widget's response.
    pub response: Response,
    /// What the user did in this pass, if anything.
    pub event: Option<ToggleEvent>,
}

/// One drag gesture: the value it spreads and the last pointer position.
#[derive(Clone, Copy, Debug)]
struct Gesture {
    value: Option<bool>,
    last: Pos2,
}

/// A track toggle (M, S, R or I).
#[must_use = "call `.show(ui)`"]
#[derive(Clone, Copy, Debug)]
pub struct TrackToggle<'a> {
    kind: ToggleKind,
    on: bool,
    implied: bool,
    track: Option<&'a str>,
    size: Vec2,
    header: bool,
}

impl<'a> TrackToggle<'a> {
    /// A `kind` toggle showing `on`.
    pub fn new(kind: ToggleKind, on: bool) -> Self {
        Self {
            kind,
            on,
            implied: false,
            track: None,
            size: Vec2::from(size::TOGGLE),
            header: false,
        }
    }

    /// Shows Mute as implied by a solo elsewhere (only while off).
    pub fn implied(mut self, implied: bool) -> Self {
        self.implied = implied;
        self
    }

    /// The track's name, for the accessible name ("Mute · Lead").
    pub fn track(mut self, track: &'a str) -> Self {
        self.track = Some(track);
        self
    }

    /// The look of a track header: [`metrics::HEADER_TOGGLE`] large, plastic, text.1 while off.
    pub fn header(mut self) -> Self {
        self.header = true;
        self.size = Vec2::from(metrics::HEADER_TOGGLE);
        self
    }

    /// Another size than `size.toggle` (18 × 16), e.g. in a mixer strip.
    pub fn size(mut self, size: Vec2) -> Self {
        self.size = size;
        self
    }

    /// The accessible name in `t`: the kind's name, with the track's after " · ".
    pub fn accessible_name(&self, t: Lang) -> String {
        match self.track {
            Some(track) => format!("{} · {track}", self.kind.name(t)),
            None => self.kind.name(t).to_owned(),
        }
    }

    /// Adds the toggle; returns its response and what the user did.
    pub fn show(self, ui: &mut Ui) -> ToggleResponse {
        let still = super::is_still(ui);
        let (rect, response) =
            ui.allocate_exact_size(self.size, super::sense(ui, Sense::CLICK | Sense::DRAG));
        let st = State::of(ui, &response);
        let enabled = ui.is_enabled() && !st.disabled;
        let t = crate::lang(ui.ctx());
        let name = self.accessible_name(t);
        let on = self.on;
        // An I that only monitors because the track is armed says so in its value.
        let implied_monitor = self.implied && !on && self.kind == ToggleKind::Monitor;
        response.widget_info(|| {
            let mut info = WidgetInfo::selected(Role::Button, enabled, on, &name);
            if implied_monitor {
                info.current_text_value = Some(t.ui_toggle_monitor_implied_value().to_owned());
            }
            info
        });

        let event = if still || !enabled {
            None
        } else {
            self.interact(ui, &response)
        };

        if ui.is_rect_visible(rect) {
            let l = look(self.kind, self.on, self.implied, st, self.header);
            let painter = ui.painter();
            if self.header {
                super::surface::plastic(painter, rect, radius::S, l.fill);
            } else {
                px::fill(painter, rect, radius::S, l.fill);
            }
            if let Some(contour) = l.contour {
                let ppp = ui.pixels_per_point();
                painter.rect_stroke(
                    px::snap_rect(rect, ppp),
                    crate::theme::corner_radius(radius::S),
                    egui::Stroke::new(px::line_width(ppp), contour),
                    egui::StrokeKind::Inside,
                );
            }
            let ink = if self.header {
                super::surface::ink_rect(rect)
            } else {
                rect
            };
            if !paint_symbol(painter, ink, self.kind, l.text) {
                let galley = super::galley(
                    ui,
                    self.kind.letter(),
                    super::toggle_letter_font(),
                    typography::VALUE_S.line_height,
                );
                let pos = super::text_pos_centered(ink, &galley, ui.pixels_per_point());
                painter.galley(pos, galley, l.text);
            }
            if l.focus_ring {
                focus::paint_ring(painter, rect, radius::S);
            }
        }
        if !still {
            self.kind.tip(t, self.implied && !self.on).attach(&response);
        }
        ToggleResponse { response, event }
    }

    fn interact(&self, ui: &Ui, response: &Response) -> Option<ToggleEvent> {
        let gesture_id: Id = response.id.with("komponist_toggle_gesture");
        let (pressed, alt, pos) = ui.input(|i| {
            (
                i.pointer.button_pressed(PointerButton::Primary),
                i.modifiers.alt,
                i.pointer.interact_pos(),
            )
        });
        let exclusive = alt && self.kind.alt_exclusive();
        let set = ToggleEvent::Set {
            value: exclusive || !self.on,
            exclusive,
        };
        if pressed && response.is_pointer_button_down_on() {
            let g = Gesture {
                value: (!exclusive).then_some(exclusive || !self.on),
                last: pos.unwrap_or_else(|| response.rect.center()),
            };
            ui.data_mut(|d| d.insert_temp(gesture_id, g));
            return Some(set);
        }
        let gesture: Option<Gesture> = ui.data(|d| d.get_temp(gesture_id));
        if response.clicked() && gesture.is_none() {
            // A click without a press seen before: Enter / Space, AccessKit, or press and
            // release within one pass.
            return Some(if response.clicked_by(PointerButton::Primary) {
                set
            } else {
                ToggleEvent::Set {
                    value: !self.on,
                    exclusive: false,
                }
            });
        }
        if !response.is_pointer_button_down_on() && !response.dragged() {
            if gesture.is_some() {
                ui.data_mut(|d| d.remove::<Gesture>(gesture_id));
            }
            return None;
        }
        let (g, to) = (gesture?, pos?);
        let value = g.value?;
        if to == g.last {
            return None;
        }
        ui.data_mut(|d| d.insert_temp(gesture_id, Gesture { last: to, ..g }));
        Some(ToggleEvent::Sweep {
            value,
            from: g.last,
            to,
        })
    }
}

/// A raised toggle whose lamp shows the current state in the supplied track colour.
pub struct LampToggle<'a> {
    on: &'a mut bool,
    label: &'a str,
    lit: Color32,
}

impl<'a> LampToggle<'a> {
    /// Creates a toggle with a stable visible and accessible label.
    pub fn new(on: &'a mut bool, label: &'a str, lit: Color32) -> Self {
        Self { on, label, lit }
    }
}

impl egui::Widget for LampToggle<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        let galley = super::galley(
            ui,
            self.label,
            crate::fonts::font_id(&typography::UI),
            typography::UI.line_height,
        );
        let pad = space::SPACE_2;
        let lamp = super::metrics::base::LAMP_DIAMETER;
        let start = 2.0 * pad + lamp;
        let width = start + galley.size().x.ceil() + pad;
        let (rect, mut response) = ui.allocate_exact_size(
            egui::vec2(width, size::CONTROL),
            super::sense(ui, Sense::click()),
        );
        if !super::is_still(ui) && response.enabled() && response.clicked() {
            *self.on = !*self.on;
            response.mark_changed();
        }
        let st = State::of(ui, &response);
        let on = *self.on;
        response.widget_info(|| WidgetInfo::selected(Role::Button, !st.disabled, on, self.label));
        let painter = &super::surface::field_painter(ui.painter(), st.disabled);
        let fill = state::surface_for(3, st);
        super::surface::raised(painter, rect, radius::M, fill);
        let lamp_x = rect.left() + pad + lamp / 2.0;
        painter.circle_filled(
            egui::pos2(lamp_x, rect.center().y),
            lamp / 2.0,
            if on { self.lit } else { color32(color::TEXT_4) },
        );
        let pos = super::text_pos(rect, &galley, rect.left() + start, ui.pixels_per_point());
        painter.galley(pos, galley, color32(color::TEXT_2));
        if st.focused && !st.disabled {
            focus::paint_ring(painter, rect, radius::M);
        }
        response
    }
}

/// switches, then a live row.
pub fn gallery(ui: &mut Ui) {
    ui.spacing_mut().item_spacing.y = space::SPACE_4;
    egui::Grid::new("komponist_gallery_toggles")
        .min_row_height(size::TOGGLE[1])
        .spacing([space::SPACE_4 + space::SPACE_1, space::SPACE_3])
        .show(ui, |ui| {
            ui.label("");
            for head in ["aus", "hover", "an", "sonderfall"] {
                super::caption_text(ui, head);
            }
            ui.end_row();
            for kind in ToggleKind::ALL {
                ui.label(
                    crate::fonts::rich_text(kind.name(Lang::De), &typography::UI)
                        .color(color32(color::TEXT_2)),
                );
                for (on, st) in [
                    (false, State::REST),
                    (false, State::HOVERED),
                    (true, State::REST),
                ] {
                    state::force(ui, st, |ui| TrackToggle::new(kind, on).show(ui));
                }
                if kind == ToggleKind::Mute {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = space::SPACE_1_5;
                        state::force(ui, State::REST, |ui| {
                            TrackToggle::new(kind, false).implied(true).show(ui)
                        });
                        super::caption_text(ui, "stumm durch Solo");
                    });
                } else {
                    super::caption_text(ui, "—");
                }
                ui.end_row();
            }
        });
    super::switch::gallery_row(ui);
    live_row(ui);
}

fn live_row(ui: &mut Ui) {
    let id = Id::unique("komponist_gallery_toggle_live");
    let (mut flags, mut last): ([bool; 4], String) = ui
        .data(|d| d.get_temp(id))
        .unwrap_or(([false; 4], "—".to_owned()));
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = space::SPACE_0_5;
        for (i, kind) in ToggleKind::ALL.into_iter().enumerate() {
            if i == 2 {
                ui.add_space(metrics::TOGGLE_GROUP_GAP);
            }
            let r = TrackToggle::new(kind, flags[i]).track("Lead").show(ui);
            if let Some(ToggleEvent::Set { value, exclusive }) = r.event {
                flags[i] = value;
                let what = if exclusive {
                    "exklusiv"
                } else if value {
                    "an"
                } else {
                    "aus"
                };
                last = format!("{} {what}", kind.letter());
            }
        }
        ui.add_space(space::SPACE_3);
        super::caption_text(ui, &format!("live · Lead · {last}"));
    });
    ui.data_mut(|d| d.insert_temp(id, (flags, last)));
}

#[cfg(test)]
mod tests {
    use super::*;
    use ToggleKind::*;

    #[test]
    fn colours_follow_tgl() {
        assert_eq!(
            look(Mute, false, false, State::REST, false).fill,
            color32(color::SURFACE_4)
        );
        assert_eq!(
            look(Mute, false, false, State::REST, false).text,
            color32(color::TEXT_2)
        );
        assert_eq!(
            look(Mute, false, false, State::HOVERED, false).fill,
            color32(color::SURFACE_5)
        );
        assert_eq!(
            look(Mute, false, false, State::REST, true).fill,
            color32(color::SURFACE_4)
        );
        assert_eq!(
            look(Mute, false, false, State::REST, true).text,
            color32(color::TEXT_1)
        );
        assert_eq!(
            look(Mute, false, false, State::HOVERED, false).text,
            color32(color::TEXT_1)
        );
        assert_eq!(
            look(Mute, true, false, State::REST, false).fill,
            color32(color::STATE_MUTE)
        );
        assert_eq!(
            look(Solo, true, false, State::REST, false).fill,
            color32(color::STATE_SOLO)
        );
        assert_eq!(
            look(Solo, true, false, State::REST, false).text,
            color32(color::SURFACE_0)
        );
        assert_eq!(
            look(Arm, true, false, State::REST, false).text,
            color32(color::TEXT_1)
        );
        assert_eq!(
            look(Monitor, true, false, State::REST, false).fill,
            color32(color::STATE_PLAY)
        );
        assert_eq!(
            look(Monitor, true, false, State::REST, false).text,
            color32(color::SURFACE_0)
        );
        assert!(Arm.has_symbol() && Monitor.has_symbol());
        assert!(!Mute.has_symbol() && !Solo.has_symbol());
        // R and I stand one group gap further right than a plain row.
        assert_eq!(ToggleKind::row_offset(1, 18.0, 2.0), 20.0);
        assert_eq!(ToggleKind::row_offset(2, 18.0, 2.0), 44.0);
        let implied = look(Mute, false, true, State::REST, false);
        assert_eq!(implied.fill, color32(color::SURFACE_2));
        assert_eq!(implied.contour, Some(color32(color::TEXT_3)));
        assert_eq!(implied.text, color32(color::TEXT_2));
        // An explicit mute wins over the implied one.
        assert_eq!(look(Mute, true, true, State::REST, false).contour, None);
        // Disabled keeps the value readable.
        assert_eq!(
            look(Solo, true, false, State::DISABLED, false).fill,
            color32(color::STATE_SOLO)
        );
        assert_eq!(
            look(Solo, false, false, State::DISABLED, false).fill,
            color32(color::SURFACE_2)
        );
    }

    #[test]
    fn names() {
        assert_eq!(
            TrackToggle::new(Solo, false).accessible_name(Lang::De),
            "Solo"
        );
        assert_eq!(
            TrackToggle::new(Arm, false)
                .track("Lead")
                .accessible_name(Lang::De),
            "Record-Arm · Lead"
        );
        assert!(Solo.alt_exclusive() && Arm.alt_exclusive());
        assert!(!Mute.alt_exclusive() && !Monitor.alt_exclusive());
        let letters: String = ToggleKind::ALL.iter().map(|k| k.letter()).collect();
        assert_eq!(letters, "MSRI");
    }

    #[test]
    fn letters_in_sans_semibold() {
        // Track toggles use the semibold value face.
        assert_eq!(
            crate::widgets::toggle_letter_font(),
            egui::FontId::new(
                typography::VALUE_S.size,
                egui::FontFamily::Name("KomponistSans-SemiBold".into())
            )
        );
    }
}
