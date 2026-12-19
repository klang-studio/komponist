//! The selected track's device dock. Cards have a shared height and follow signal order.
//! Track macros stay pinned on the left. The dashed add slot follows the last device.
//! Drag heads to reorder or Alt-drag to copy devices. The chain also accepts browser drops.

pub(crate) mod add_menu;
mod asset_waveform;
mod canvas;

#[cfg(test)]
mod canvas_tests;
pub(crate) mod cells;
pub(crate) use cells::{
    choose_pad, pad_bank_page, pad_choices, pad_overview_page, select_pad, selected_pad,
    show_pad_overview,
};
mod data_graph;
pub mod frame;
pub mod layout;
pub mod metrics;
pub mod model;
mod param_grid;
mod param_list;
mod parts;
mod sidechain;
mod slider_list;
#[cfg(test)]
mod test_support;
mod viewport;
mod waveform_slices;

use egui::{Rect, Role, Sense, Ui, UiBuilder, WidgetInfo, pos2, vec2};
use komponist_model::params::ParamId;
use komponist_model::{ChannelRef, DeviceId, PluginRef, Track, TrackId};
use komponist_tokens::egui_support::color32;
use komponist_tokens::{color, device, radius};
use komponist_ui::widgets::button::Button;
use komponist_ui::{px, state};

use self::frame::Placed;
use self::model::{Card, Placement};
use crate::actions::{
    Action, DropTarget, EditAction, PluginAction, SelectMode, SelectionChange, UiAction,
};
use crate::ui_state::Reveal;
use crate::views::browser::model::selected_track;
use crate::views::late::LateTracker;
use crate::views::track_macros;
use crate::views::{View, ViewCtx, group_bounds};

/// The drag payload of a frame being reordered or copied.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CardDrag {
    /// The device.
    pub device: DeviceId,
    /// Its track.
    pub track: TrackId,
    /// Its index in the chain.
    pub from: usize,
    /// Alt was held when the drag began: the drop copies.
    pub copy: bool,
}

/// The device chain view. Its view state is [`crate::ui_state::DevicesView`] (scroll, collapsed,
/// pages).
#[derive(Debug, Default)]
pub struct Devices {
    /// The "zu spät" state of the cards.
    late: LateTracker,
    asset_waveforms: asset_waveform::Cache,
    /// The track and devices of the last frame: a card that appears is scrolled into view.
    seen: Option<(TrackId, Vec<DeviceId>)>,
}

impl Devices {
    /// The view.
    pub fn new() -> Devices {
        Devices::default()
    }
}

/// Which pages of a native card show their canvases: the dock shows one page, a plugin window
/// may show any, since its page is its own.
#[derive(Clone, Copy)]
pub(crate) enum ShownPages {
    CurrentPage,
    AllPages,
}

/// Feeds the canvases a shown native card has on `pages`: asks the host for the device's display,
/// and reads their live channels if `live` (not while the device is bypassed: its controls stay
/// usable and its picture stays, but nothing plays to move it).
pub(crate) fn feed_canvases(
    card: &mut model::Card,
    pages: ShownPages,
    live: bool,
    host: &dyn komponist_session::device_host::DeviceHost,
    meters: &mut crate::meters::Meters,
) {
    let Some(layout) = card.native_layout.clone() else {
        card.canvas_live.clear();
        return;
    };
    let shown = match pages {
        ShownPages::AllPages => &layout.pages[..],
        ShownPages::CurrentPage => {
            let last = layout.pages.len().saturating_sub(1);
            layout
                .pages
                .get(card.page.min(last)..=card.page.min(last))
                .unwrap_or_default()
        }
    };
    let canvases = || {
        shown
            .iter()
            .flat_map(|page| &page.cells)
            .filter_map(|cell| cell.canvas.as_ref())
    };
    if canvases().next().is_some() {
        host.request_display(card.device);
    }
    card.canvas_live.clear();
    if live {
        for canvas in canvases() {
            if let Some(tap) = canvas
                .live
                .as_ref()
                .and_then(|live| host.signal_tap(card.device, &live.tap))
                && let Some(values) = meters.named_live_values(card.device, tap)
            {
                card.canvas_live.insert(canvas.key.clone(), values);
            }
        }
    }
}

impl View for Devices {
    fn header(&mut self, ui: &mut Ui, ctx: &mut ViewCtx<'_>) {
        if let Some(rect) = ctx.dock_tools
            && let Some(track) = selected_track(ctx.project, &ctx.ui.selection.tracks)
        {
            add_button(ui, ctx, rect, track);
        }
    }

    fn show(&mut self, ui: &mut Ui, ctx: &mut ViewCtx<'_>) {
        let project = std::sync::Arc::clone(ctx.project);
        let Some(track) =
            selected_track(&project, &ctx.ui.selection.tracks).and_then(|t| project.track(t))
        else {
            self.asset_waveforms.clear();
            return;
        };
        let dock_body = ui.max_rect();
        let card_height =
            (dock_body.height() - 2.0 * metrics::BODY_PAD).max(device::frame::TOTAL_H);
        let mut cards = model::cards(ctx.lang, track, ctx.engine.host(), &ctx.ui.plugin_windows);
        let owner = komponist_model::automation::AutomationOwner::Track(track.id);
        let base = komponist_tokens::TrackPalette::new(track.hue.0).base;
        let ink = komponist_tokens::egui_support::color32(base);
        for c in &mut cards {
            c.automation_owner = Some(owner);
            c.macro_mapping = ctx.ui.track_macros.mapping == Some(track.id);
            c.macro_mappings = track.macros.0.iter().flat_map(|slot| slot.mappings.iter())
                .filter(|mapping| matches!(&mapping.target, komponist_model::automation::AutomationTarget::Param { device, .. } if *device == c.device))
                .count();
            for param in &mut c.params {
                let display = c
                    .native_layout
                    .as_ref()
                    .and_then(|layout| layout.parameter_display(param.wire));
                let target = komponist_model::automation::AutomationTarget::Param {
                    device: c.device,
                    param: param.info.id.clone(),
                };
                let control = param
                    .info
                    .automatable
                    .then(|| track_macros::Control::new(ctx, owner, target.clone()))
                    .flatten();
                let driven = control.as_ref().and_then(|control| control.driver.as_ref());
                if let Some(driver) = driven {
                    param.value = param.display_at_position(display, f64::from(driver.value));
                    param.text = param.info.format(param.value);
                } else if let Some(value) = ctx.automation_value(owner, &target) {
                    param.value = param.display_at_position(display, f64::from(value));
                    param.text = param.info.format(param.value);
                    let ink = if ctx
                        .automation_capture
                        .and_then(|pass| pass.current_value(owner, &target))
                        .is_some()
                    {
                        komponist_tokens::egui_support::color32(
                            komponist_tokens::color::STATE_RECORD,
                        )
                    } else {
                        ink
                    };
                    c.automation.insert(param.info.id.clone(), ink);
                }
                if let Some(control) = control {
                    c.macros.insert(param.info.id.clone(), control);
                }
            }
            c.page = c.pad_bank().map_or_else(
                || ctx.ui.devices.page(c.device),
                |bank| pad_bank_page(ui.ctx(), c.device, bank),
            );
            c.collapsed = ctx.ui.devices.collapsed.contains(&c.device);
        }
        let now = ui.input(|i| i.time);
        for c in &mut cards {
            let running = c.state == model::CardState::Ok;
            c.late = self.late.state(ctx.engine.host(), c.device, running, now);
            c.reflow_generic(card_height);
            c.part = parts::head(ui.ctx(), ctx, c);
            c.width = c.frame_width(frame::head_width(ui, c));
        }
        let ids: Vec<DeviceId> = cards.iter().map(|c| c.device).collect();
        self.late.retain(&ids);
        let new_card = match &self.seen {
            Some((t, old)) if *t == track.id => ids.iter().find(|d| !old.contains(d)).copied(),
            _ => None,
        };
        self.seen = Some((track.id, ids));

        clipboard_events(ui, ctx);
        let pinned = (track_macros::card_width(ctx, track) + metrics::BODY_PAD * 2.0)
            .min((dock_body.width() - metrics::DROP_AREA_WIDTH).max(dock_body.width() / 2.0));
        let macro_area = Rect::from_min_max(
            dock_body.min,
            pos2(dock_body.left() + pinned, dock_body.bottom()),
        );
        let body = Rect::from_min_max(pos2(macro_area.right(), dock_body.top()), dock_body.max);

        // Geometry and scroll.
        let widths: Vec<f32> = cards.iter().map(|c| c.width).collect();
        let spans = model::spans(&widths, metrics::BODY_PAD, metrics::CARD_GAP);
        let content = model::content_width(
            &spans,
            metrics::BODY_PAD,
            metrics::CARD_GAP,
            metrics::DROP_AREA_WIDTH,
        )
        .max(0.0);
        let max_x = (content - body.width()).max(0.0);
        let mut scroll_x = ctx.ui.devices.scroll_x.clamp(0.0, max_x);
        let request = ctx
            .ui
            .devices
            .reveal
            .take()
            .or_else(|| new_card.map(|d| (d, Reveal::Visible)));
        if let Some((device, mode)) = request
            && let Some(i) = cards.iter().position(|c| c.device == device)
        {
            scroll_x =
                model::reveal_scroll(spans[i], mode, body.width(), scroll_x, metrics::BODY_PAD)
                    .clamp(0.0, max_x);
        }
        let content_h = 2.0 * metrics::BODY_PAD + card_height;
        let max_y = (content_h - body.height()).max(0.0);
        let scroll_y = ctx.ui.devices.scroll_y.clamp(0.0, max_y);

        // Controls and the sampler waveform handle their own scrolling. Elsewhere, a
        // horizontal wheel scrolls the chain and the vertical wheel follows the available axis.
        let (mut scroll_x, mut scroll_y) = (scroll_x, scroll_y);
        let pointer = ui.input(|i| i.pointer.hover_pos());
        if let Some(pos) = pointer.filter(|pos| dock_body.contains(*pos)) {
            let delta = ui.input(|i| i.smooth_scroll_delta);
            if delta != egui::Vec2::ZERO
                && !komponist_ui::widgets::number_field::wheel_over_control(ui.ctx())
                && !cards.iter().zip(&spans).any(|(card, (left, _))| {
                    let origin = pos2(
                        body.left() + left - scroll_x,
                        body.top() + metrics::BODY_PAD + device::frame::HEAD_H - scroll_y,
                    );
                    asset_waveform::takes_wheel(ui, card, origin, body)
                })
            {
                let mut used = egui::Vec2::ZERO;
                if body.contains(pos) && max_x > 0.0 {
                    let dx = if max_y > 0.0 {
                        delta.x
                    } else {
                        delta.x + delta.y
                    };
                    scroll_x = (scroll_x - dx).clamp(0.0, max_x);
                    used.x = delta.x;
                    if max_y == 0.0 {
                        used.y = delta.y;
                    }
                }
                if max_y > 0.0 && delta.y != 0.0 {
                    scroll_y = (scroll_y - delta.y).clamp(0.0, max_y);
                    used.y = delta.y;
                }
                if used != egui::Vec2::ZERO {
                    ui.input_mut(|i| i.smooth_scroll_delta -= used);
                }
            }
        }

        let visible = model::visible(&spans, scroll_x, body.width());
        // The data of the visible frames (WP-92); hidden ones cost nothing.
        for ((c, on_screen), device) in cards.iter_mut().zip(&visible).zip(&track.channel.devices) {
            let visible_and_expanded =
                *on_screen && c.state == model::CardState::Ok && !c.collapsed;
            if visible_and_expanded {
                c.asset_waveforms =
                    self.asset_waveforms
                        .for_card(ui.ctx(), c, device, ctx.project_dir);
            }
            prepare_card(ui, ctx, c, visible_and_expanded, now);
        }
        self.asset_waveforms.retain_visible(ui.ctx());
        track_macros::card(ui, ctx, macro_area, track, card_height, scroll_y);
        let view = ChainView {
            body,
            scroll_x,
            scroll_y,
            max_x,
            max_y,
            content,
            content_h,
            card_height,
            spans,
        };
        let (sx, sy) = chain(ui, ctx, &view, track, &cards);
        ctx.ui.devices.scroll_x = sx;
        ctx.ui.devices.scroll_y = sy;
    }
}

/// Prepares a chain card for drawing: requests what a shown card needs (its device data, its
/// display, its waveform markers) when `visible_and_expanded`, and reads its live signals (pad
/// activity, step positions, canvas channels, meters, analysis) only when it also is not
/// bypassed. A bypassed card keeps its picture; only what plays through it pauses.
fn prepare_card(
    ui: &Ui,
    ctx: &mut ViewCtx<'_>,
    c: &mut model::Card,
    visible_and_expanded: bool,
    now: f64,
) {
    let reads_live_signals = visible_and_expanded && !c.bypass;
    let host = ctx.engine.host();
    c.pad_activity = c
        .pad_bank()
        .filter(|_| reads_live_signals)
        .and_then(|bank| {
            let tap = host.signal_tap(c.device, bank.activity_tap.as_deref()?)?;
            ctx.meters
                .named_pad_activity(c.device, tap, bank.pads.len(), now)
        });
    // A tab bank's lamps follow the activity tap while it reports (the pad grid repaints
    // with its playheads).
    if c.pad_activity.is_some()
        && c.pad_bank().is_some_and(|bank| {
            bank.presentation == komponist_plugin_contract::native_layout::PadPresentation::Tabs
        })
    {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(50));
    }
    if visible_and_expanded
        && c.native_layout
            .as_ref()
            .is_some_and(|layout| layout.uses_device_data())
    {
        ctx.send(Action::Plugin(PluginAction::RequestDeviceData {
            device: c.device,
        }));
    }
    c.step_positions = c
        .native_layout
        .clone()
        .filter(|_| reads_live_signals)
        .and_then(|layout| {
            let tap = c
                .native_page()?
                .cells
                .iter()
                .filter_map(|cell| cell.graph.as_ref()?.signal_taps.get("playheads"))
                .next()?;
            let tap = host.signal_tap(c.device, tap)?;
            let lengths: Vec<u16> = layout.device_data().iter().map(|a| a.len).collect();
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(50));
            ctx.meters
                .named_step_positions(c.device, tap, &lengths, now)
        });
    // A bypassed card keeps its picture; only its motion pauses.
    if visible_and_expanded {
        feed_canvases(c, ShownPages::CurrentPage, !c.bypass, host, ctx.meters);
    } else {
        c.canvas_live.clear();
    }
    c.native_meter_levels = c
        .native_page()
        .filter(|_| reads_live_signals)
        .into_iter()
        .flat_map(|page| &page.cells)
        .filter_map(|cell| {
            let tap = host.signal_tap(c.device, cell.reduction_tap.as_deref()?)?;
            let levels = ctx.meters.named_device_levels(c.device, tap, now)?;
            Some((cell.col, levels))
        })
        .collect();
    c.graph_signals = graph_signals(ui, ctx, c, visible_and_expanded, reads_live_signals, now);
}

/// The signals of a card's graphs on its shown page: analysis, dynamics and playheads while it
/// reads live signals, and the waveform markers it asks for while it is shown.
fn graph_signals(
    ui: &Ui,
    ctx: &mut ViewCtx<'_>,
    c: &model::Card,
    visible_and_expanded: bool,
    reads_live_signals: bool,
    now: f64,
) -> std::collections::BTreeMap<(u8, u8), model::GraphSignals> {
    let host = ctx.engine.host();
    c.native_page()
        .into_iter()
        .flat_map(|page| &page.cells)
        .filter_map(|cell| {
            let graph = cell.graph.as_ref()?;
            let pad = c.pad_for_asset(graph.asset_slot);
            if graph.signal_taps.is_empty() && !graph.waveform_markers && pad.is_none() {
                return None;
            }
            let named = |role| {
                let key = graph.signal_taps.get(role)?;
                host.signal_tap(c.device, key)
            };
            let analysis = named("spectrum").and_then(|tap| {
                let enabled = graph.slots.get("spectrum_enabled").is_none_or(|&wire| {
                    c.param(&ParamId::plugin(wire))
                        .is_some_and(|param| param.value >= 0.5)
                });
                ctx.meters
                    .named_analysis(c.device, tap, reads_live_signals && enabled, now)
            });
            let (detector, reduction) = (named("level"), named("reduction"));
            let dynamics = (reads_live_signals && (detector.is_some() || reduction.is_some()))
                .then(|| {
                    ctx.meters
                        .named_dynamics(c.device, detector, reduction, now)
                });
            let playable_asset = graph.asset_slot.is_some_and(|id| {
                c.asset_waveforms.contains_key(&id)
                    && c.asset_slots.iter().any(|(slot, _)| {
                        slot.id == id
                            && slot.status
                                == komponist_plugin_contract::device_assets::AssetStatus::Ready
                    })
            });
            let playhead = (reads_live_signals && playable_asset)
                .then(|| {
                    pad.and_then(|pad| c.pad_activity.as_ref()?.playheads[pad])
                        .or_else(|| ctx.meters.named_playhead(c.device, named("playhead")?, now))
                })
                .flatten();
            let markers = graph
                .asset_slot
                .filter(|_| {
                    visible_and_expanded
                        && graph.waveform_markers
                        && (playable_asset || graph.waveform_slice_controls.is_some())
                })
                .and_then(|slot| {
                    ctx.send(Action::Plugin(PluginAction::RequestWaveformMarkers {
                        device: c.device,
                        slot,
                    }));
                    ui.ctx()
                        .request_repaint_after(std::time::Duration::from_millis(100));
                    host.waveform_markers(c.device, slot).cloned()
                });
            Some((
                (cell.row, cell.col),
                model::GraphSignals {
                    analysis,
                    dynamics,
                    playhead,
                    markers,
                },
            ))
        })
        .collect()
}

/// Strg C and Strg V as the desktop delivers them: egui-winit turns the key press into
/// `Event::Copy` / `Event::Paste(text)` and sends no key event, so the keymap never sees it (kittest
/// sends the keys, which the keymap handles). With the chain focused and no text field holding the
/// keyboard, a copy event copies the selected devices and a paste event pastes them. Paste only
/// arrives while the system clipboard holds text.
fn clipboard_events(ui: &Ui, ctx: &mut ViewCtx<'_>) {
    if !ctx.focused || ui.memory(|m| m.focused().is_some()) {
        return;
    }
    let (copy, paste) = ui.input(|i| {
        (
            i.events.iter().any(|e| matches!(e, egui::Event::Copy)),
            i.events.iter().any(|e| matches!(e, egui::Event::Paste(_))),
        )
    });
    if copy {
        ctx.send(Action::Ui(UiAction::CopyDevices));
    }
    if paste {
        ctx.send(Action::Edit(EditAction::PasteDevices));
    }
}

fn add_button(ui: &mut Ui, ctx: &mut ViewCtx<'_>, rect: Rect, track: TrackId) {
    let mut row = ui.new_child(
        UiBuilder::new()
            .max_rect(rect)
            .id_salt("devices-add-button")
            .layout(egui::Layout::right_to_left(egui::Align::Center)),
    );
    let add = row.add(Button::new(ctx.lang.devices_add()));
    add_menu::show(
        ui,
        ctx,
        &add,
        ChannelRef::Track(track),
        add_menu::Anchor::Below,
    );
}

/// The chain's geometry for one frame.
struct ChainView {
    /// The scrolling area beside the pinned macro card.
    body: Rect,
    scroll_x: f32,
    scroll_y: f32,
    max_x: f32,
    max_y: f32,
    /// Content size.
    content: f32,
    content_h: f32,
    card_height: f32,
    /// `(left, right)` of every frame in the content.
    spans: Vec<(f32, f32)>,
}

/// The frames, the drop slot, drag and drop and the scrollbars. Returns the scroll offsets after
/// dragging a scrollbar.
fn chain(
    ui: &mut Ui,
    ctx: &mut ViewCtx<'_>,
    view: &ChainView,
    track: &Track,
    cards: &[Card],
) -> (f32, f32) {
    let t = ctx.lang;
    let body = view.body;
    let pad = metrics::BODY_PAD;
    let gap = metrics::CARD_GAP;
    let mut cu = ui.new_child(
        UiBuilder::new()
            .max_rect(body)
            .id_salt(("komponist_device_chain", track.id.0))
            .accessibility_role(Role::Group)
            .accessibility_label(t.devices_chain()),
    );
    cu.set_clip_rect(body.intersect(ui.clip_rect()));
    group_bounds(&cu, body);
    let top = body.top() + pad - view.scroll_y;
    let bottom = top + view.card_height;
    let origin = body.left() - view.scroll_x;
    let alt = ui.input(|i| i.modifiers.alt);
    let mut spans = Vec::with_capacity(cards.len());
    for (i, card) in cards.iter().enumerate() {
        let (l, r) = view.spans[i];
        let rect = Rect::from_min_max(pos2(origin + l, top), pos2(origin + r, bottom));
        let selected = ctx.ui.selection.devices.contains(&card.device);
        let at = Placed {
            track,
            index: i,
            selected,
        };
        let head = frame::show(&mut cu, ctx, card, rect, &at);
        if head.clicked() {
            ctx.send(Action::Ui(UiAction::Select(SelectionChange::Devices {
                devices: vec![card.device],
                mode: SelectMode::Replace,
            })));
            if card.collapsed {
                ctx.send(Action::Ui(UiAction::ToggleDeviceCollapsed {
                    device: card.device,
                    all: false,
                }));
            }
        }
        if head.double_clicked() && !card.collapsed {
            ctx.send(Action::Ui(UiAction::ToggleDeviceCollapsed {
                device: card.device,
                all: alt,
            }));
        }
        // The instrument stays where it is; with Alt it can still be copied (onto another track).
        if !card.instrument || alt {
            head.dnd_set_drag_payload(CardDrag {
                device: card.device,
                track: track.id,
                from: i,
                copy: alt,
            });
        }
        spans.push((rect.left(), rect.right()));
    }
    let x = spans.last().map_or(origin + pad, |(_, r)| r + gap);
    let area = Rect::from_min_max(pos2(x, top), pos2(x + metrics::DROP_AREA_WIDTH, bottom));
    drop_area(&mut cu, ctx, area, track);

    if let Some(drop) = drop_over(&mut cu, ctx, body, track, cards, &spans) {
        match drop {
            Placement::Line(slot) => {
                let x = match spans.get(slot) {
                    Some((left, _)) => left - gap / 2.0,
                    None => spans
                        .last()
                        .map_or(origin + pad - gap / 2.0, |(_, r)| r + gap / 2.0),
                };
                let line = Rect::from_min_max(
                    pos2(x - metrics::INSERT_LINE / 2.0, top),
                    pos2(x + metrics::INSERT_LINE / 2.0, bottom),
                );
                px::fill(cu.painter(), line, 0.0, color32(color::ACCENT));
            }
            Placement::Instrument(index) => {
                if let Some((l, r)) = spans.get(index) {
                    let rect = Rect::from_min_max(pos2(*l, top), pos2(*r, bottom));
                    state::paint_select_ring(cu.painter(), rect, radius::M);
                }
            }
        }
    }

    let sx = scrollbar(
        &mut cu,
        body,
        false,
        view.content,
        view.scroll_x,
        view.max_x,
    );
    let sy = scrollbar(
        &mut cu,
        body,
        true,
        view.content_h,
        view.scroll_y,
        view.max_y,
    );
    (sx, sy)
}

/// A 4 px scrollbar along the bottom (or right) edge of `body`, shown while there is something
/// to scroll: a `surface.4` thumb, `surface.5` while dragged. Returns the scroll after dragging.
fn scrollbar(ui: &mut Ui, body: Rect, vertical: bool, content: f32, scroll: f32, max: f32) -> f32 {
    let t = komponist_ui::lang(ui.ctx());
    if max <= 0.0 {
        return scroll;
    }
    let ppp = ui.pixels_per_point();
    let thickness = metrics::SCROLLBAR;
    let view = if vertical {
        body.height()
    } else {
        body.width()
    };
    let thumb_len = (view * view / content).clamp(thickness * 4.0, view);
    let travel = view - thumb_len;
    let at = if max > 0.0 {
        scroll / max * travel
    } else {
        0.0
    };
    let thumb = if vertical {
        Rect::from_min_size(
            pos2(body.right() - thickness, body.top() + at),
            vec2(thickness, thumb_len),
        )
    } else {
        Rect::from_min_size(
            pos2(body.left() + at, body.bottom() - thickness),
            vec2(thumb_len, thickness),
        )
    };
    let id = ui.scope_id().with(("komponist_device_scrollbar", vertical));
    let r = ui.interact(thumb, id, Sense::drag());
    r.widget_info(|| {
        WidgetInfo::labeled(
            Role::ScrollBar,
            true,
            if vertical {
                t.devices_scroll_v()
            } else {
                t.devices_scroll_h()
            },
        )
    });
    let mut scroll = scroll;
    if r.dragged() && travel > 0.0 {
        let d = if vertical {
            r.drag_delta().y
        } else {
            r.drag_delta().x
        };
        scroll = (scroll + d / travel * max).clamp(0.0, max);
    }
    let fill = if r.dragged() {
        color::SURFACE_5
    } else {
        color::SURFACE_4
    };
    let _ = ppp;
    px::fill(ui.painter(), thumb, thickness / 2.0, color32(fill));
    scroll
}

/// The drop area after the last card: a dashed frame with a plus. It is
/// also a button: a click, Enter or Space opens the add menu ([`add_menu`]).
fn drop_area(ui: &mut Ui, ctx: &mut ViewCtx<'_>, rect: Rect, track: &Track) {
    let t = ctx.lang;
    let ppp = ui.pixels_per_point();
    let r = px::snap_rect(rect, ppp);
    let id = ui.scope_id().with("komponist_devices_drop_area");
    let resp = ui.interact(rect, id, Sense::click());
    resp.widget_info(|| WidgetInfo::labeled(Role::Button, true, t.devices_add_device()));
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let open = komponist_ui::widgets::floating::is_open(ui.ctx(), id.with("add_menu"));
    let hot = resp.hovered() || open;
    let (edge, ink) = if hot {
        (color::SURFACE_5, color::TEXT_2)
    } else {
        (color::SURFACE_4, color::TEXT_3)
    };
    if hot {
        px::fill(ui.painter(), r, 0.0, color32(color::SURFACE_2));
    }
    px::dashed_border(ui.painter(), r, color32(edge), metrics::DASH);
    if komponist_ui::focus::ring_visible(&resp) {
        komponist_ui::focus::paint_ring(ui.painter(), r, 0.0);
    }
    let glyph = Rect::from_center_size(rect.center(), egui::Vec2::splat(metrics::ADD_GLYPH));
    let glyph = px::snap_rect(glyph, ppp);
    let plus = egui::Stroke::new(metrics::ADD_GLYPH_STROKE, color32(ink));
    ui.painter().line_segment(
        [
            pos2(glyph.left(), glyph.center().y),
            pos2(glyph.right(), glyph.center().y),
        ],
        plus,
    );
    ui.painter().line_segment(
        [
            pos2(glyph.center().x, glyph.top()),
            pos2(glyph.center().x, glyph.bottom()),
        ],
        plus,
    );
    add_menu::show(
        ui,
        ctx,
        &resp,
        ChannelRef::Track(track.id),
        add_menu::Anchor::TopLeft,
    );
}

/// A card or a browser plugin dragged over the chain: where it would go; on release, the action.
fn drop_over(
    ui: &mut Ui,
    ctx: &mut ViewCtx<'_>,
    body: Rect,
    track: &Track,
    cards: &[Card],
    spans: &[(f32, f32)],
) -> Option<Placement> {
    let dnd = ui.ctx().clone();
    let pos = ui.input(|i| i.pointer.hover_pos())?;
    if !body.contains(pos) {
        return None;
    }
    let released = ui.input(|i| i.pointer.any_released());
    let slot = model::slot_at(spans, pos.x);
    let first = model::first_effect_slot(cards);
    let midi = model::midi_slots(cards);
    if let Some(drag) = egui::DragAndDrop::payload::<CardDrag>(&dnd) {
        if drag.track != track.id || cards.get(drag.from).is_some_and(|c| c.instrument) {
            return None;
        }
        // A MIDI effect goes into the MIDI part, any other effect behind the instrument.
        let (lo, hi) = model::drop_bounds(cards, drag.from);
        let at = slot.clamp(lo, hi.max(lo));
        if drag.copy {
            if released {
                egui::DragAndDrop::clear_payload(&dnd);
                ctx.send(Action::Edit(EditAction::CopyDevice {
                    device: drag.device,
                    to: ChannelRef::Track(track.id),
                    index: at,
                }));
            }
            return Some(Placement::Line(at));
        }
        let to = model::move_target_in(drag.from, slot, lo, hi)?;
        if released {
            egui::DragAndDrop::clear_payload(&dnd);
            ctx.send(Action::Edit(EditAction::MoveDevice {
                device: drag.device,
                to_index: to,
            }));
        }
        return Some(Placement::Line(at));
    }
    let plugin = egui::DragAndDrop::payload::<PluginRef>(&dnd)?;
    let role = ctx.engine.host().role(&plugin)?;
    let drop = model::place_plugin(role, false, slot, first, midi)?;
    if released {
        egui::DragAndDrop::clear_payload(&dnd);
        ctx.send(Action::Plugin(PluginAction::Add {
            plugin: PluginRef::clone(&plugin),
            target: DropTarget::Chain {
                channel: ChannelRef::Track(track.id),
                index: drop.index(),
            },
        }));
    }
    Some(drop)
}
