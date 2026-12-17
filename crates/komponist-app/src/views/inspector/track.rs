//! Source controls for the selected track and recording controls for a bus.

use egui::{Rangef, Ui};
use komponist_bridge_protocol::PluginKind;
use komponist_i18n::Lang;
use komponist_model::edits::TrackProp;
use komponist_model::{MidiChannelSel, MidiInputSel, PluginRef, Project, Track};
use komponist_ui::widgets::dropdown::{Dropdown, Item};

use super::{Col, Meta, field_grid, frame, place};
use crate::actions::{Action, DropTarget, EditAction, PluginAction};
use crate::views::ViewCtx;

/// Existing source controls for the selected track or bus.
pub(super) fn section(
    ui: &mut Ui,
    ctx: &mut ViewCtx<'_>,
    project: &Project,
    x: Rangef,
    y: &mut f32,
    track: &Track,
) {
    let title = if track.is_bus() {
        ctx.lang.inspector_section_bus()
    } else {
        ctx.lang.inspector_group_source()
    };
    frame(ui, x, y, title, Meta::None, |ui, col| {
        if track.is_audio() {
            audio_fields(ui, ctx, project, col, track);
        } else if !track.is_bus() {
            dropdowns(ui, ctx, col, track);
        } else {
            let rect = col.take(komponist_tokens::size::CONTROL);
            crate::views::audio_inputs::record_bus_button(ui, ctx, track, rect);
        }
    });
}

/// Instrument, Eingang and Kanal: keys in a 72 px column, the dropdowns filling the rest.
fn audio_fields(
    ui: &mut Ui,
    ctx: &mut ViewCtx<'_>,
    project: &Project,
    col: &mut Col,
    track: &Track,
) {
    let t = ctx.lang;
    let cells = field_grid(col, 4);
    let (key, input) = cells[0];
    super::field_key(ui, key, t.new_track_input());
    crate::views::audio_inputs::input_button(ui, ctx, project, track, input);
    let (key, field) = cells[1];
    super::field_key(ui, key, t.audio_monitoring());
    let modes = [
        komponist_model::MonitorMode::Off,
        komponist_model::MonitorMode::Auto,
        komponist_model::MonitorMode::On,
    ];
    let mut selected = modes
        .iter()
        .position(|mode| *mode == track.audio.monitor)
        .unwrap_or(0);
    let items = [
        Item::new(t.ui_monitor_menu_off()),
        Item::new(t.ui_monitor_menu_auto()),
        Item::new(t.ui_monitor_menu_on()),
    ];
    let response = place(ui, field, "audio_monitor_mode", |ui| {
        ui.add(Dropdown::new(t.audio_monitoring(), &mut selected, &items).width(field.width()))
    });
    if response.changed() {
        ctx.send(Action::Edit(EditAction::SetTrackProp {
            tracks: vec![track.id],
            prop: TrackProp::MonitorMode(modes[selected]),
        }));
    }
    let (key, field) = cells[2];
    super::field_key(ui, key, t.audio_input_gain());
    crate::views::audio_inputs::input_meter(ui, ctx, track, cells[3].1);
    let mut gain = f64::from(track.audio.input_gain_tenths_db) / 10.0;
    let response = place(ui, field, "audio_input_gain", |ui| {
        ui.add_enabled(
            matches!(track.audio.input, komponist_model::AudioInput::Hardware(_)),
            komponist_ui::widgets::number_field::NumberField::new(&mut gain, t.audio_input_gain())
                .range(-60.0..=60.0)
                .step(0.1)
                .default_value(0.0)
                .unit("dB")
                .format(|v| komponist_model::format::fmt_db(v as f32))
                .parse(|v| komponist_model::format::parse_db(v).map(f64::from))
                .width(field.width()),
        )
    });
    crate::views::gesture::send_gesture(ctx, &response, "undo-audio-input", || {
        Action::Edit(EditAction::SetTrackProp {
            tracks: vec![track.id],
            prop: TrackProp::InputGain((gain * 10.0).round() as i16),
        })
    });
}

fn dropdowns(ui: &mut Ui, ctx: &mut ViewCtx<'_>, col: &mut Col, track: &Track) {
    let t = ctx.lang;
    let cells = field_grid(col, 3);
    let (key, field) = cells[0];
    super::field_key(ui, key, t.inspector_track_instrument());
    let current = track.channel.instrument().map(|(_, d)| d.plugin.clone());
    let mut plugins: Vec<PluginRef> = ctx
        .engine
        .host()
        .catalog()
        .entries()
        .iter()
        .filter(|e| e.kind == PluginKind::Instrument)
        .map(|e| e.plugin.clone())
        .collect();
    let catalog = ctx.engine.host().catalog();
    let selected_entry = current.as_ref().and_then(|c| {
        catalog
            .resolve(c)
            .and_then(|e| plugins.iter().position(|p| *p == e.plugin))
    });
    let mut labels: Vec<String> = plugins
        .iter()
        .map(|p| crate::views::catalog_plugin_name(t, catalog, p))
        .collect();
    let mut enabled = vec![true; labels.len()];
    let mut selected = match (selected_entry, &current) {
        (Some(i), _) => i,
        (None, Some(c)) => {
            labels.insert(0, crate::views::catalog_plugin_name(t, catalog, c));
            plugins.insert(0, c.clone());
            enabled.insert(0, false);
            0
        }
        (None, None) => {
            labels.insert(0, t.inspector_track_no_instrument().to_owned());
            plugins.insert(0, no_instrument(t));
            enabled.insert(0, false);
            0
        }
    };
    let items: Vec<Item<'_>> = labels
        .iter()
        .zip(&enabled)
        .map(|(l, e)| {
            let item = Item::new(l);
            if *e { item } else { item.disabled() }
        })
        .collect();
    let before = selected;
    let r = place(ui, field, "instrument", |ui| {
        ui.add(
            Dropdown::new(t.inspector_track_instrument(), &mut selected, &items)
                .width(field.width()),
        )
    });
    if r.changed() && selected != before && enabled[selected] {
        ctx.send(Action::Plugin(PluginAction::Add {
            plugin: plugins[selected].clone(),
            target: DropTarget::Track(track.id),
        }));
    }

    // Eingang: all inputs, or one port by name (kept when the device is absent).
    let (key, field) = cells[1];
    super::field_key(ui, key, t.inspector_track_input());
    let mut ports: Vec<String> = ctx
        .engine
        .midi()
        .map(|h| h.ports().into_iter().map(|p| p.name).collect())
        .unwrap_or_default();
    if let MidiInputSel::Device(name) = &track.input
        && !ports.contains(name)
    {
        ports.push(name.clone());
    }
    let mut labels = vec![t.inspector_track_all_inputs().to_owned()];
    labels.extend(ports.iter().cloned());
    let mut selected = match &track.input {
        MidiInputSel::All => 0,
        MidiInputSel::Device(name) => ports.iter().position(|p| p == name).map_or(0, |i| i + 1),
    };
    let before = selected;
    let items: Vec<Item<'_>> = labels.iter().map(|l| Item::new(l)).collect();
    let r = place(ui, field, "input", |ui| {
        ui.add(Dropdown::new(t.inspector_track_input(), &mut selected, &items).width(field.width()))
    });
    if r.changed() && selected != before {
        let input = match selected {
            0 => MidiInputSel::All,
            i => MidiInputSel::Device(ports[i - 1].clone()),
        };
        ctx.send(Action::Edit(EditAction::SetTrackProp {
            tracks: vec![track.id],
            prop: TrackProp::Input(input),
        }));
    }

    // Kanal: Omni, 1 … 16.
    let (key, field) = cells[2];
    super::field_key(ui, key, t.inspector_track_midi_channel());
    let labels: Vec<String> = std::iter::once(t.inspector_track_omni().to_owned())
        .chain((1..=16).map(|c| c.to_string()))
        .collect();
    let items: Vec<Item<'_>> = labels.iter().map(|l| Item::new(l)).collect();
    let mut selected = match track.midi_channel {
        MidiChannelSel::Omni => 0,
        MidiChannelSel::Channel(c) => usize::from(c) + 1,
    };
    let before = selected;
    let r = place(ui, field, "midi_channel", |ui| {
        ui.add(
            Dropdown::new(t.inspector_track_midi_channel(), &mut selected, &items)
                .width(field.width()),
        )
    });
    if r.changed() && selected != before {
        let channel = match selected {
            0 => MidiChannelSel::Omni,
            c => MidiChannelSel::Channel((c - 1) as u8),
        };
        ctx.send(Action::Edit(EditAction::SetTrackProp {
            tracks: vec![track.id],
            prop: TrackProp::MidiChannel(channel),
        }));
    }
}

/// A placeholder reference for the disabled "Kein Instrument" entry (never sent).
fn no_instrument(t: Lang) -> PluginRef {
    PluginRef {
        format: komponist_model::PluginFormat::Clap,
        id: String::new(),
        name: t.inspector_track_no_instrument().to_owned(),
        vendor: String::new(),
        version: String::new(),
        module: Box::default(),
    }
}
