//! Tests of the device canvas (#585) and the slider list on the documented instrument page, and
//! of the conversion between a parameter's CLAP values and the values its card shows.

use egui::accesskit::Role;
use egui_kittest::kittest::NodeT as _;
use egui_kittest::kittest::Queryable as _;
use komponist_i18n::Lang;
use komponist_model::params::ParamKind;
use komponist_tokens::TrackPalette;
use komponist_ui::widgets::device::cell_rect;

use super::model::{self, Card};
use super::test_support::{card, draw_test_cell, param, set_params};
use crate::actions::{Action, EditAction, PluginAction, UiAction};

/// A mechanism drawn into the documented instrument page's canvas (#585): a hammer that
/// turns with the `strikes` channel, a concave bar, a pickup with hover feedback, a drag
/// target and a select target.
fn mechanism() -> komponist_plugin_contract::device_canvas::DisplayList {
    use komponist_plugin_contract::device_canvas::{
        Action as Target, Alignment, Axis, Condition, DisplayList, Frame, INK, Live, Paint, Rotate,
        Scale, Shape, Style, Text, TextStyle, Transform, Value,
    };
    let fill = |role: &str| Style::fill(Paint::role(role));
    let outlined = |role: &str| Style {
        stroke: Some(Paint::role("line.2")),
        ..fill(role)
    };
    let rectangle = |min, max, radius, style| Shape::Rectangle {
        min,
        max,
        radius,
        style,
    };
    let group = |when, children| Shape::Group {
        transform: Transform::default(),
        clip: None,
        opacity: Value::Fixed(1.0),
        when,
        children,
    };
    let button = |id: &str, min: [f32; 2], action| Shape::Target {
        id: id.into(),
        points: vec![
            min,
            [min[0] + 56.0, min[1]],
            [min[0] + 56.0, min[1] + 20.0],
            [min[0], min[1] + 20.0],
        ],
        label: id.into(),
        action,
    };
    let swing = Live {
        live: "strikes".into(),
        since: vec![[0.0, 0.0], [40.0, 1.0], [160.0, 0.0]],
        map: Some([-20.0, 0.0]),
    };
    let pickup = [
        [300.0, 128.0],
        [368.0, 128.0],
        [368.0, 148.0],
        [300.0, 148.0],
    ];
    // A dashed pin that the damper channel shortens from its foot, and a wave clipped to
    // its window.
    let pin = Shape::Group {
        transform: Transform {
            scale: Some(Scale {
                pivot: [224.0, 171.0],
                x: 1.0.into(),
                y: Value::Live(Live {
                    live: "damper".into(),
                    since: Vec::new(),
                    map: Some([1.0, 0.5]),
                }),
            }),
            ..Transform::default()
        },
        clip: None,
        opacity: Value::Fixed(1.0),
        when: None,
        children: vec![Shape::Path {
            points: vec![[224.0, 171.0], [224.0, 110.0]],
            closed: false,
            style: Style {
                dash: Some([2.0, 2.0]),
                ..Style::stroke(Paint::role("text.3"), 1.0)
            },
        }],
    };
    let wave = Shape::Group {
        transform: Transform::default(),
        clip: Some([[200.0, 150.0], [280.0, 190.0]]),
        opacity: Value::Fixed(1.0),
        when: None,
        children: vec![Shape::Path {
            points: (0..=60)
                .map(|i| {
                    let x = 160.0 + 3.0 * i as f32;
                    [x, 170.0 + 12.0 * (x / 12.0).sin()]
                })
                .collect(),
            closed: false,
            style: Style::stroke(Paint::role(INK), 1.5),
        }],
    };
    let shapes = vec![
        rectangle([0.0, 0.0], [476.0, 200.0], 4.0, fill("surface.2")),
        pin,
        wave,
        group(
            Some(Condition::Hovered {
                target: "upright".into(),
            }),
            vec![rectangle([8.0, 8.0], [64.0, 28.0], 2.0, fill("surface.4"))],
        ),
        Shape::Text {
            at: [36.0, 18.0],
            text: Text::Label("upright".into()),
            alignment: Alignment::Center,
            style: TextStyle::Small,
            paint: Paint::role("text.1"),
        },
        button("upright", [8.0, 8.0], Target::Toggle { param_id: 1 }),
        Shape::Text {
            at: [406.0, 18.0],
            text: Text::Label("strike".into()),
            alignment: Alignment::Center,
            style: TextStyle::Small,
            paint: Paint::role("text.1"),
        },
        button("strike", [378.0, 8.0], Target::Audition { key: 60 }),
        Shape::Group {
            transform: Transform {
                scale: None,
                rotate: Some(Rotate {
                    pivot: [150.0, 120.0],
                    degrees: Value::Live(swing),
                }),
                translate: None,
            },
            clip: None,
            opacity: Value::Fixed(1.0),
            when: None,
            children: vec![
                rectangle([60.0, 117.0], [150.0, 123.0], 2.0, fill("text.3")),
                Shape::Ellipse {
                    center: [60.0, 120.0],
                    radius: [14.0, 14.0],
                    style: Style {
                        fill: Some(Paint::role(INK)),
                        stroke: Some(Paint::role("text.1")),
                        width: 1.0,
                        dash: None,
                    },
                },
            ],
        },
        Shape::Text {
            at: [60.0, 92.0],
            text: Text::Label("hammer".into()),
            alignment: Alignment::Center,
            style: TextStyle::Label,
            paint: Paint::role("text.2"),
        },
        Shape::Path {
            points: vec![
                [200.0, 60.0],
                [420.0, 60.0],
                [420.0, 72.0],
                [214.0, 72.0],
                [214.0, 100.0],
                [200.0, 100.0],
            ],
            closed: true,
            style: outlined("surface.4"),
        },
        group(
            Some(Condition::Selected {
                selector: "part".into(),
                option: 1,
            }),
            vec![rectangle(
                [200.0, 60.0],
                [420.0, 72.0],
                0.0,
                Style::fill(Paint::role(INK).opacity(0.6)),
            )],
        ),
        group(
            Some(Condition::Any(vec![
                Condition::Hovered {
                    target: "pickup".into(),
                },
                Condition::Dragged {
                    target: "pickup".into(),
                },
            ])),
            vec![rectangle(
                [296.0, 124.0],
                [372.0, 152.0],
                3.0,
                Style::stroke(Paint::role(INK), 1.5),
            )],
        ),
        rectangle([300.0, 132.0], [368.0, 144.0], 2.0, outlined("surface.4")),
        Shape::Text {
            at: [334.0, 166.0],
            text: Text::Value("0.50".into()),
            alignment: Alignment::Center,
            style: TextStyle::ValueXs,
            paint: Paint::role("text.1"),
        },
        Shape::Target {
            id: "pickup".into(),
            points: pickup.to_vec(),
            label: "pickup".into(),
            action: Target::Drag {
                x: Some(Axis {
                    param_id: 4,
                    per_unit: 0.01,
                }),
                y: Some(Axis {
                    param_id: 2,
                    per_unit: 0.01,
                }),
            },
        },
        // A target in a group clipped to a corner it lies outside of: never shown.
        Shape::Group {
            transform: Transform::default(),
            clip: Some([[0.0, 0.0], [10.0, 10.0]]),
            opacity: Value::Fixed(1.0),
            when: None,
            children: vec![Shape::Target {
                id: "clipped".into(),
                points: vec![
                    [400.0, 170.0],
                    [470.0, 170.0],
                    [470.0, 195.0],
                    [400.0, 195.0],
                ],
                label: "hammer".into(),
                action: Target::Select {
                    selector: "part".into(),
                    option: 0,
                },
            }],
        },
        Shape::Target {
            id: "bar".into(),
            points: vec![[200.0, 56.0], [424.0, 56.0], [424.0, 76.0], [200.0, 76.0]],
            label: "show-bar".into(),
            action: Target::Select {
                selector: "part".into(),
                option: 1,
            },
        },
    ];
    let list = DisplayList {
        frames: vec![Frame {
            key: "mechanism".into(),
            shapes,
        }],
        fm_topologies: Vec::new(),
    };
    DisplayList::decode(&list.encode().expect("a valid mechanism")).unwrap()
}

/// The documented instrument page (#585) of a card whose device drew [`mechanism`].
fn instrument_harness(lang: Lang) -> egui_kittest::Harness<'static, (Card, Vec<Action>)> {
    instrument_harness_with(
        lang,
        include_bytes!("../../../../../docs/device-extensions/canvas-example.json"),
    )
}

fn instrument_harness_with(
    lang: Lang,
    source: &[u8],
) -> egui_kittest::Harness<'static, (Card, Vec<Action>)> {
    use komponist_plugin_contract::native_layout::NativeLayout;
    use komponist_plugin_contract::signal_taps::LiveValues;
    use std::sync::Arc;

    let layout = Arc::new(NativeLayout::parse(source).unwrap());
    let mut card = card();
    card.layout = model::native_card_layout(&layout, lang);
    card.native_layout = Some(layout);
    card.display = Some(Arc::new(mechanism()));
    card.canvas_live = [("mechanism".to_owned(), LiveValues::default())].into();
    card.params = vec![
        param(
            1,
            "Model",
            ParamKind::Enum(vec!["Tine".into(), "Upright".into()]),
            0.0,
            0.0,
        ),
        param(2, "Hardness", ParamKind::lin(0.0, 1.0), 0.5, 0.5),
        param(3, "Felt", ParamKind::lin(0.0, 1.0), 0.3, 0.3),
        param(4, "Position", ParamKind::lin(0.0, 1.0), 0.5, 0.5),
    ];
    // Steps of a frame at 60 Hz, so two clicks can make a double click.
    let mut h = komponist_ui::snapshot::builder(1.0)
        .with_step_dt(1.0 / 60.0)
        .with_size(egui::vec2(500.0, 230.0))
        .build_ui_state(
            move |ui, (card, out): &mut (Card, Vec<Action>)| {
                komponist_ui::set_lang(ui.ctx(), lang);
                // The card's body, which the slider list draws on.
                ui.painter().rect_filled(
                    ui.max_rect(),
                    0.0,
                    komponist_tokens::egui_support::color32(komponist_tokens::color::SURFACE_2),
                );
                let palette = TrackPalette::new(150);
                let page = card.current_page().unwrap().clone();
                // A folded card draws nothing, as in the device chain.
                if !card.collapsed {
                    for cell in &page.cells {
                        let rect = cell_rect(cell).translate(ui.min_rect().min.to_vec2());
                        draw_test_cell(ui, out, card, &palette, cell, rect);
                    }
                }
                // As the app does after every pass.
                crate::views::gesture::end_orphaned_gestures(ui.ctx(), out);
            },
            (card, Vec::new()),
        );
    h.run();
    h
}

#[test]
fn a_device_canvas_draws_its_shapes_and_edits_through_its_targets() {
    let mut results = egui_kittest::SnapshotResults::new();
    for (lang, pickup, bar, part, strings, hardness, suffix) in [
        (
            Lang::De,
            "Position des Tonabnehmers",
            "Stab zeigen",
            "Teil: Stab",
            "Teil: Saiten",
            "Härte",
            "",
        ),
        (
            Lang::En,
            "Pickup position",
            "Show the bar",
            "Part: Bar",
            "Part: Strings",
            "Hardness",
            "-en",
        ),
    ] {
        let mut h = instrument_harness(lang);
        h.get_by_role_and_label(Role::Slider, hardness);
        h.get_by_role_and_label(Role::RadioButton, part);
        // Felt shows only while the model is the upright.
        assert!(h.query_by_role_and_label(Role::Slider, "Felt").is_none());
        let target = h.get_by_role_and_label(Role::Slider, pickup);
        assert_eq!(target.value().as_deref(), Some("0.50"));
        h.snapshot_options(
            format!("device-canvas-1x{suffix}"),
            &egui_kittest::SnapshotOptions::new(),
        );

        // The checkbox flips the model; the strike button plays a note.
        let (upright, strike) = match lang {
            Lang::De => ("Klavier", "Anschlagen"),
            _ => ("Upright", "Strike"),
        };
        let toggle = h.get_by_role_and_label(Role::CheckBox, upright);
        assert_eq!(
            toggle.accesskit_node().toggled(),
            Some(egui::accesskit::Toggled::False)
        );
        toggle.click();
        h.get_by_role_and_label(Role::Button, strike).click();
        h.run();
        assert_eq!(set_params(&h), vec![(1, 1.0)]);
        assert!(h.state().1.iter().any(|a| matches!(
            a,
            Action::Plugin(PluginAction::AuditionNote { key: 60, .. })
        )));
        h.state_mut().1.clear();

        // A drag on the pickup moves its parameter as one gesture.
        let at = h
            .get_by_role_and_label(Role::Slider, pickup)
            .rect()
            .center();
        let resting = h.output().shapes.len();
        h.hover_at(at);
        h.run();
        assert_eq!(
            h.output().shapes.len(),
            resting + 1,
            "the hovered pickup draws its outline"
        );
        h.event(egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        });
        h.step();
        for i in 1..=5 {
            h.hover_at(at + egui::vec2(4.0 * i as f32, 0.0));
            h.step();
        }
        h.event(egui::Event::PointerButton {
            pos: at + egui::vec2(20.0, 0.0),
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        });
        h.run_steps(3);
        let actions = &h.state().1;
        let begins = actions
            .iter()
            .filter(|a| {
                matches!(
                    a,
                    Action::Plugin(PluginAction::BeginParamGesture { id: 4, .. })
                )
            })
            .count();
        let ends = actions
            .iter()
            .filter(|a| matches!(a, Action::Edit(EditAction::EndGesture)))
            .count();
        assert_eq!((begins, ends), (1, 1), "{actions:?}");
        let moved = set_params(&h)
            .into_iter()
            .rfind(|(id, _)| *id == 4)
            .map(|(_, value)| value);
        assert!(moved.is_some_and(|value| value > 0.5), "{actions:?}");

        // Under the upright the part selector names the strings and Felt shows.
        h.state_mut().0.params[0].value = 1.0;
        h.run();
        h.get_by_role_and_label(Role::RadioButton, strings);
        h.get_by_role_and_label(Role::Slider, "Felt");
        let toggle = h.get_by_role_and_label(Role::CheckBox, upright);
        assert_eq!(
            toggle.accesskit_node().toggled(),
            Some(egui::accesskit::Toggled::True)
        );
        toggle.focus();
        h.get_by_role_and_label(Role::Button, strike).hover();
        h.run();
        h.state_mut().1.clear();
        h.key_press(egui::Key::Space);
        h.run();
        assert_eq!(set_params(&h), [(1, 0.0)]);
        assert!(matches!(
            h.state().1.as_slice(),
            [
                Action::Plugin(PluginAction::BeginParamGesture { id: 1, .. }),
                Action::Edit(EditAction::TagGesture(start)),
                Action::Plugin(PluginAction::SetParam { id: 1, value: 0.0, .. }),
                Action::Edit(EditAction::EndTaggedGesture(end)),
                Action::Ui(UiAction::TouchParam { .. }),
            ] if start == end
        ));

        // A click on the bar selects its part: the slider list shows the pickup section.
        h.state_mut().1.clear();
        h.get_by_role_and_label(Role::RadioButton, bar).click();
        h.run();
        h.get_by_role_and_label(Role::Slider, "Position");
        assert!(h.query_by_role_and_label(Role::Slider, hardness).is_none());
        assert!(set_params(&h).is_empty());
        h.snapshot_options(
            format!("device-canvas-bar-1x{suffix}"),
            &egui_kittest::SnapshotOptions::new(),
        );
        results.extend_harness(&mut h);
    }
    results.unwrap();
}

#[test]
fn a_vertical_drag_reports_the_vertical_parameter_and_clipped_targets_stay_hidden() {
    let mut h = instrument_harness(Lang::En);
    // The clipped target is neither on screen nor in the AccessKit tree.
    assert!(
        h.query_by_role_and_label(Role::RadioButton, "Hammer")
            .is_none()
    );
    let at = h
        .get_by_role_and_label(Role::Slider, "Pickup position")
        .rect()
        .center();
    h.hover_at(at);
    h.run();
    let press = |h: &mut egui_kittest::Harness<'_, (Card, Vec<Action>)>, pos, pressed| {
        h.event(egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        });
        h.step();
    };
    press(&mut h, at, true);
    for i in 1..=5 {
        h.hover_at(at + egui::vec2(0.0, 4.0 * i as f32));
        h.step();
    }
    press(&mut h, at + egui::vec2(0.0, 20.0), false);
    h.run_steps(3);
    let ids: std::collections::BTreeSet<u32> =
        set_params(&h).into_iter().map(|(id, _)| id).collect();
    assert_eq!(ids, [2].into(), "only the vertical axis moved");
    let touched: Vec<String> = h
        .state()
        .1
        .iter()
        .filter_map(|action| match action {
            Action::Ui(UiAction::TouchParam { param, .. }) => Some(param.as_str().to_owned()),
            _ => None,
        })
        .collect();
    assert!(!touched.is_empty());
    assert!(touched.iter().all(|param| param == "p2"), "{touched:?}");
    // The undo step is named after what moved: it opens for the vertical parameter.
    let begun: Vec<u32> = h
        .state()
        .1
        .iter()
        .filter_map(|action| match action {
            Action::Plugin(PluginAction::BeginParamGesture { id, .. }) => Some(*id),
            _ => None,
        })
        .collect();
    assert_eq!(begun, [2]);
}

#[test]
fn a_target_that_disappears_mid_drag_ends_its_gesture() {
    let mut h = instrument_harness(Lang::En);
    let at = h
        .get_by_role_and_label(Role::Slider, "Pickup position")
        .rect()
        .center();
    h.hover_at(at);
    h.run();
    h.event(egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: egui::Modifiers::NONE,
    });
    h.step();
    for i in 1..=3 {
        h.hover_at(at + egui::vec2(4.0 * i as f32, 0.0));
        h.step();
    }
    let count = |h: &egui_kittest::Harness<'_, (Card, Vec<Action>)>| {
        let actions = &h.state().1;
        (
            actions
                .iter()
                .filter(|a| matches!(a, Action::Plugin(PluginAction::BeginParamGesture { .. })))
                .count(),
            actions
                .iter()
                .filter(|a| matches!(a, Action::Edit(EditAction::EndTaggedGesture(_))))
                .count(),
        )
    };
    assert_eq!(count(&h), (1, 0), "the drag's gesture is open");
    // A new list without the target arrives while the button is still down.
    h.state_mut().0.display = None;
    for _ in 0..3 {
        h.step();
    }
    assert_eq!(count(&h), (1, 1), "the canvas ended the gesture");
    // Its touch ends with it: the end names the drag's gesture, the one its touches carried.
    let (touched, ended) = h
        .state()
        .1
        .iter()
        .fold((None, None), |(t, e), action| match action {
            Action::Ui(UiAction::TouchParam {
                gesture: Some(g), ..
            }) => (Some(*g), e),
            Action::Ui(UiAction::EndParamTouch(g)) => (t, Some(*g)),
            _ => (t, e),
        });
    assert!(touched.is_some() && touched == ended);
    h.event(egui::Event::PointerButton {
        pos: at + egui::vec2(12.0, 0.0),
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers: egui::Modifiers::NONE,
    });
    h.run();
    assert_eq!(count(&h), (1, 1), "nothing more to end");
}

#[test]
fn arrow_keys_step_a_focused_slider_or_target_and_keep_the_focus() {
    let mut h = instrument_harness(Lang::En);
    let focused = |h: &egui_kittest::Harness<'_, (Card, Vec<Action>)>, role, name: &str| {
        h.get_by_role_and_label(role, name)
            .accesskit_node()
            .is_focused()
    };
    for (role, name, keys, id) in [
        (Role::Slider, "Hardness", [egui::Key::ArrowRight; 3], 2),
        (Role::Slider, "Pickup position", [egui::Key::ArrowUp; 3], 2),
        (
            Role::Slider,
            "Pickup position",
            [egui::Key::ArrowLeft; 3],
            4,
        ),
    ] {
        h.state_mut().1.clear();
        h.get_by_role_and_label(role, name).focus();
        h.run();
        assert!(focused(&h, role, name), "{name} takes the focus");
        for key in keys {
            h.key_press(key);
            h.run();
            assert!(focused(&h, role, name), "{key:?} keeps the focus on {name}");
        }
        let steps = set_params(&h)
            .iter()
            .filter(|(wire, _)| *wire == id)
            .count();
        assert_eq!(steps, 3, "{name}: one step per {:?}", keys[0]);
    }
    // Tab still leaves the target.
    h.key_press(egui::Key::Tab);
    h.run();
    assert!(!focused(&h, Role::Slider, "Pickup position"));
}

#[test]
fn a_drag_whose_card_folds_ends_its_gesture_once() {
    let mut h = instrument_harness(Lang::En);
    let at = h
        .get_by_role_and_label(Role::Slider, "Pickup position")
        .rect()
        .center();
    h.hover_at(at);
    h.run();
    h.event(egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: egui::Modifiers::NONE,
    });
    h.step();
    for i in 1..=3 {
        h.hover_at(at + egui::vec2(4.0 * i as f32, 0.0));
        h.step();
    }
    let ends = |h: &egui_kittest::Harness<'_, (Card, Vec<Action>)>| {
        h.state()
            .1
            .iter()
            .filter(|a| matches!(a, Action::Edit(EditAction::EndTaggedGesture(_))))
            .count()
    };
    assert_eq!(ends(&h), 0, "the drag is open");
    // The card folds under the held pointer (a shortcut, another track): no canvas is drawn.
    h.state_mut().0.collapsed = true;
    for _ in 0..30 {
        h.step();
    }
    assert_eq!(ends(&h), 1, "the gesture ended without its canvas");
    // Unfolded again, the canvas finds no drag of its own to end.
    h.state_mut().0.collapsed = false;
    h.event(egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers: egui::Modifiers::NONE,
    });
    h.run();
    assert_eq!(ends(&h), 1);
}

#[test]
fn a_slider_resets_on_a_double_click_and_takes_a_typed_value() {
    let mut h = instrument_harness(Lang::De);
    h.state_mut().0.params[1].value = 0.9;
    h.run();
    let slider = h.get_by_role_and_label(Role::Slider, "Härte").rect();
    let spot = egui::pos2(slider.left() + 6.0, slider.center().y);
    for _ in 0..30 {
        h.step();
    }
    h.event(egui::Event::PointerMoved(spot));
    for pressed in [true, false, true, false] {
        h.event(egui::Event::PointerButton {
            pos: spot,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        });
        h.step();
    }
    h.run();
    assert_eq!(
        set_params(&h).last(),
        Some(&(2, 0.5)),
        "back to the default"
    );

    // "Wert eingeben" from the context menu opens a field over the value.
    h.state_mut().1.clear();
    h.event(egui::Event::PointerButton {
        pos: spot,
        button: egui::PointerButton::Secondary,
        pressed: true,
        modifiers: egui::Modifiers::NONE,
    });
    h.event(egui::Event::PointerButton {
        pos: spot,
        button: egui::PointerButton::Secondary,
        pressed: false,
        modifiers: egui::Modifiers::NONE,
    });
    h.run();
    h.get_by_role_and_label(Role::MenuItem, Lang::De.devices_enter_value())
        .click();
    h.run();
    let field = h.get_by_label("Härte Eingabe");
    field.type_text("0,25");
    h.run();
    h.key_press(egui::Key::Enter);
    h.run();
    let typed: Vec<String> = h
        .state()
        .1
        .iter()
        .filter_map(|action| match action {
            Action::Plugin(PluginAction::SetParamText { id: 2, text, .. }) => Some(text.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(typed, ["0,25"]);
}

#[test]
fn a_slider_list_draws_its_own_selector_as_tabs() {
    // The documented page with the part selector moved into the slider list.
    let mut value: serde_json::Value = serde_json::from_slice(include_bytes!(
        "../../../../../docs/device-extensions/canvas-example.json"
    ))
    .unwrap();
    let cells = value["pages"][0]["cells"].as_array_mut().unwrap();
    let selector = cells.remove(0)["selector"].take();
    cells[1]["selector"] = selector;
    cells[1].as_object_mut().unwrap().remove("follows");
    let mut h = instrument_harness_with(Lang::En, &serde_json::to_vec(&value).unwrap());
    assert!(
        h.query_by_role_and_label(Role::RadioButton, "Part: Bar")
            .is_none()
    );
    let tab = h.get_by_role_and_label(Role::Tab, "Bar");
    assert_eq!(tab.accesskit_node().is_selected(), Some(false));
    h.get_by_role_and_label(Role::Slider, "Hardness");
    tab.click();
    h.run();
    h.get_by_role_and_label(Role::Slider, "Position");
    assert!(
        h.query_by_role_and_label(Role::Slider, "Hardness")
            .is_none()
    );
    // The canvas's conditions follow the same selection: the bar shows selected.
    assert_eq!(
        h.get_by_role_and_label(Role::RadioButton, "Show the bar")
            .accesskit_node()
            .toggled(),
        Some(egui::accesskit::Toggled::True)
    );
    // The model's labels follow it as in a selector cell.
    h.state_mut().0.params[0].value = 1.0;
    h.run();
    h.get_by_role_and_label(Role::Tab, "Strings");
    assert!(set_params(&h).is_empty());
}

#[test]
fn clap_values_and_displayed_values_convert_both_ways() {
    use komponist_plugin_contract::native_layout::{CAP_PARAMETER_DISPLAY, NativeLayout};
    use komponist_plugin_contract::params::ParamInfo as WireInfo;
    use serde_json::json;
    use std::sync::Arc;

    // A level shown from −60 to +6 dB, a frequency on a log scale and a stepped count, each
    // with CLAP values from 0 to 1 or step indices.
    let native = json!({
        "default_locale": "de", "locales": ["de"],
        "required_capabilities": [CAP_PARAMETER_DISPLAY],
        "parameter_display": {
            "1": {"min": -60, "max": 6, "default": 0, "scale": "linear", "unit": "decibels"},
            "2": {"min": 20, "max": 20000, "default": 1000, "scale": "logarithmic",
                  "unit": "hertz"},
            "3": {"min": 1, "max": 9, "default": 1, "scale": "logarithmic", "unit": "none",
                  "steps": 4}
        },
        "pages": [{"key": "main", "labels": {"de": "Main"}, "columns": 4, "cells": [
            {"widget": "knob", "row": 0, "col": 0, "rows": 1, "cols": 1, "param_id": 1},
            {"widget": "knob", "row": 0, "col": 1, "rows": 1, "cols": 1, "param_id": 2},
            {"widget": "number", "row": 0, "col": 2, "rows": 1, "cols": 1, "half": "top",
             "param_id": 3}
        ]}]
    });
    let layout = Arc::new(NativeLayout::parse(&serde_json::to_vec(&native).unwrap()).unwrap());
    let mut card = card();
    card.params = [(1, 0, 0.0), (2, 0, 0.0), (3, 4, 0.0)]
        .map(|(id, step_count, flags)| {
            model::native_param(
                Lang::De,
                &layout,
                &WireInfo {
                    id,
                    name: format!("p{id}"),
                    module: String::new(),
                    min: 0.0,
                    max: if step_count > 0 { 4.0 } else { 1.0 },
                    default: 0.0,
                    step_count,
                    flags: if step_count > 0 {
                        komponist_plugin_contract::params::param_flags::STEPPED
                    } else {
                        flags as u32
                    },
                },
                None,
            )
        })
        .to_vec();
    card.native_layout = Some(layout);
    for (index, wires) in [
        (0, [0.0, 0.5, 1.0]),
        (1, [0.0, 0.25, 1.0]),
        (2, [0.0, 2.0, 4.0]),
    ] {
        let p = &card.params[index];
        for wire in wires {
            let shown = card.value_at_wire(p, wire);
            assert!(
                (card.wire_value(p, shown) - wire).abs() < 1e-9,
                "{}: {wire} → {shown}",
                p.info.id
            );
        }
    }
    assert!(card.accepts_set(1, 0.));
    assert!(!card.accepts_set(1, 2.));
    assert!(card.accepts_set(3, 4.));
    assert!(!card.accepts_set(3, 5.));
    card.params[2].value = 5.;
    let stepped = &card.params[2];
    let position = card.slider_position(stepped);
    assert_eq!(position, 0.5);
    assert_eq!(card.value_at_normalized(stepped, position + 0.25), 7.);
    // The canvas's CLAP value 0.5 is −27 dB on the card, not 0.5 dB.
    assert!((card.value_at_wire(&card.params[0], 0.5) + 27.0).abs() < 1e-9);
    assert_eq!(card.value_at_wire(&card.params[2], 2.0), 5.0);
}

#[test]
fn a_slider_that_a_model_change_hides_mid_drag_ends_its_gesture() {
    let mut h = instrument_harness(Lang::En);
    // The felt slider shows on the Upright only.
    h.state_mut().0.params[0].value = 1.0;
    h.run();
    let at = h
        .get_by_role_and_label(Role::Slider, "Felt")
        .rect()
        .center();
    h.hover_at(at);
    h.run();
    h.event(egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: egui::Modifiers::NONE,
    });
    h.step();
    for i in 1..=3 {
        h.hover_at(at + egui::vec2(6.0 * i as f32, 0.0));
        h.step();
    }
    let tag = h.state().1.iter().find_map(|action| match action {
        Action::Edit(EditAction::TagGesture(token)) => Some(*token),
        _ => None,
    });
    assert!(tag.is_some(), "the drag opened a tagged gesture");
    let ends = |h: &egui_kittest::Harness<'_, (Card, Vec<Action>)>| {
        let actions = &h.state().1;
        (
            actions
                .iter()
                .filter(|a| matches!(a, Action::Edit(EditAction::EndTaggedGesture(t)) if Some(*t) == tag))
                .count(),
            actions
                .iter()
                .filter(|a| matches!(a, Action::Edit(EditAction::EndGesture)))
                .count(),
        )
    };
    assert_eq!(ends(&h), (0, 0), "the drag is open");
    // Automation switches the model under the held pointer: the felt slider is gone.
    h.state_mut().0.params[0].value = 0.0;
    for _ in 0..30 {
        h.step();
    }
    assert!(h.query_by_role_and_label(Role::Slider, "Felt").is_none());
    assert_eq!(ends(&h), (1, 0), "its gesture ended without it");
    assert!(
        h.state()
            .1
            .iter()
            .any(|a| matches!(a, Action::Ui(UiAction::EndParamTouch(t)) if Some(*t) == tag)),
        "and its touch"
    );
    // The release sends no end of its own, which would close another control's gesture.
    h.event(egui::Event::PointerButton {
        pos: at + egui::vec2(18.0, 0.0),
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers: egui::Modifiers::NONE,
    });
    h.run();
    assert_eq!(ends(&h), (1, 0));
}

#[test]
fn of_two_targets_with_one_bounding_box_the_one_under_the_pointer_takes_it() {
    use komponist_plugin_contract::device_canvas::{
        Action as TargetAction, DisplayList, Frame, Shape,
    };
    use std::sync::Arc;

    // Two triangles that halve one square: their bounding boxes are the same.
    let triangle = |id: &str, points: Vec<[f32; 2]>, key| Shape::Target {
        id: id.into(),
        points,
        label: id.into(),
        action: TargetAction::Audition { key },
    };
    let list = DisplayList {
        frames: vec![Frame {
            key: "mechanism".into(),
            shapes: vec![
                triangle(
                    "upper",
                    vec![[20.0, 20.0], [120.0, 20.0], [20.0, 120.0]],
                    60,
                ),
                triangle(
                    "lower",
                    vec![[120.0, 20.0], [120.0, 120.0], [20.0, 120.0]],
                    62,
                ),
            ],
        }],
        fm_topologies: Vec::new(),
    };
    let mut h = instrument_harness(Lang::En);
    h.state_mut().0.display = Some(Arc::new(
        DisplayList::decode(&list.encode().unwrap()).unwrap(),
    ));
    h.run();
    // Both still reach screen readers.
    let upper = h.get_by_role_and_label(Role::Button, "upper").rect();
    assert_eq!(h.get_by_role_and_label(Role::Button, "lower").rect(), upper);
    let auditioned = |h: &egui_kittest::Harness<'_, (Card, Vec<Action>)>| {
        h.state()
            .1
            .iter()
            .filter_map(|a| match a {
                Action::Plugin(PluginAction::AuditionNote { key, .. }) => Some(*key),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    for (at, key) in [(0.15, 60), (0.85, 62), (0.2, 60)] {
        let pos = upper.lerp_inside(egui::vec2(at, at));
        h.hover_at(pos);
        h.run();
        h.state_mut().1.clear();
        h.event(egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        });
        h.event(egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        });
        h.run();
        assert_eq!(auditioned(&h), [key], "a click at {at} of the square");
    }

    // The pointer is over the upper triangle while the lower one has keyboard focus.
    h.get_by_role_and_label(Role::Button, "lower").focus();
    h.run();
    h.state_mut().1.clear();
    h.key_press(egui::Key::Enter);
    h.run();
    assert_eq!(auditioned(&h), [62]);
}

#[test]
fn a_part_menu_anchor_needs_room_for_the_button() {
    use komponist_plugin_contract::device_canvas::{Action as TargetAction, Shape};
    use std::sync::Arc;

    let mut h = instrument_harness(Lang::En);
    let mut card = h.state_mut().0.clone();
    card.part = Some(super::parts::PartHead {
        group: "part".into(),
        name: "Part".into(),
        factory: vec![],
        saved: vec![],
        current: Default::default(),
        matched: None,
        source: "Studio".into(),
        naming: false,
    });
    let display = Arc::make_mut(card.display.as_mut().unwrap());
    display.frames[0].shapes.push(Shape::Target {
        id: "part-menu".into(),
        points: vec![[20.0, 20.0], [205.0, 20.0], [205.0, 60.0], [20.0, 60.0]],
        label: "part-menu".into(),
        action: TargetAction::PartMenu,
    });
    let mut h = komponist_ui::snapshot::builder(1.0)
        .with_size(egui::vec2(520.0, 260.0))
        .build_ui_state(
            |ui, card| {
                let canvas = card
                    .current_page()
                    .unwrap()
                    .cells
                    .iter()
                    .find(|cell| {
                        card.native_cell(cell)
                            .is_some_and(|native| native.canvas.is_some())
                    })
                    .unwrap();
                let rect = cell_rect(canvas).translate(ui.min_rect().min.to_vec2());
                assert!(super::canvas::part_menu_anchor(ui, card, canvas, rect).is_some());
                ui.set_clip_rect(egui::Rect::from_min_max(
                    egui::pos2(rect.right() - 15.0, rect.top()),
                    rect.max,
                ));
                assert!(super::canvas::part_menu_anchor(ui, card, canvas, rect).is_none());
            },
            card,
        );
    h.run();
}

/// Sixth review: a canvas without a view box maps one unit onto the whole panel, so a group that
/// zoomed in on a detail went past the fixed scale limit and vanished with its targets.
#[test]
fn a_zoomed_group_on_a_canvas_without_a_view_box_still_shows() {
    use komponist_plugin_contract::device_canvas::{
        Action as TargetAction, DisplayList, Frame, Scale, Shape, Transform, Value,
    };
    use std::sync::Arc;

    let source = std::str::from_utf8(include_bytes!(
        "../../../../../docs/device-extensions/canvas-example.json"
    ))
    .unwrap()
    .replace("\"view_box\": [476, 200],", "");
    let list = DisplayList {
        frames: vec![Frame {
            key: "mechanism".into(),
            shapes: vec![Shape::Group {
                transform: Transform {
                    scale: Some(Scale {
                        pivot: [0.5, 0.5],
                        x: Value::Fixed(4.0),
                        y: Value::Fixed(4.0),
                    }),
                    ..Transform::default()
                },
                clip: None,
                opacity: Value::Fixed(1.0),
                when: None,
                children: vec![Shape::Target {
                    id: "detail".into(),
                    points: vec![[0.45, 0.45], [0.55, 0.45], [0.55, 0.55], [0.45, 0.55]],
                    label: "detail".into(),
                    action: TargetAction::Audition { key: 60 },
                }],
            }],
        }],
        fm_topologies: Vec::new(),
    };
    let mut h = instrument_harness_with(Lang::En, source.as_bytes());
    h.state_mut().0.display = Some(Arc::new(
        DisplayList::decode(&list.encode().unwrap()).unwrap(),
    ));
    h.run();
    let detail = h.get_by_role_and_label(Role::Button, "detail").rect();
    // Four times its tenth of the canvas: 0.4 of the panel's width.
    assert!(detail.width() > 100.0, "{detail:?}");
}

/// Sixth review: an arrow key moved a target's parameter by a hundredth, which a parameter with
/// a few steps snapped back to where it was: the key did nothing.
#[test]
fn arrow_keys_step_a_stepped_parameter_of_a_target_by_a_step() {
    let mut h = instrument_harness(Lang::En);
    // The pickup's horizontal axis drives a choice of three.
    let position = &mut h.state_mut().0.params[3];
    position.info.kind = ParamKind::Enum(vec!["Near".into(), "Middle".into(), "Far".into()]);
    position.value = 0.0;
    h.run();
    h.get_by_role_and_label(Role::Slider, "Pickup position")
        .focus();
    h.run();
    h.state_mut().1.clear();
    h.key_press(egui::Key::ArrowRight);
    h.run();
    assert_eq!(set_params(&h), [(4, 1.0)], "one choice further");
    // Eighth review: with more than a hundred steps a hundredth skipped values.
    let position = &mut h.state_mut().0.params[3];
    position.info.kind = ParamKind::Int { min: 0, max: 255 };
    position.value = 100.0;
    h.run();
    h.state_mut().1.clear();
    h.key_press(egui::Key::ArrowRight);
    h.run();
    assert_eq!(set_params(&h), [(4, 101.0)], "one value further");
}

/// Sixth review: a drag along one axis of a two-axis target kept setting the other axis's
/// parameter to its value at the press, so automation of that parameter was overwritten.
#[test]
fn a_drag_along_one_axis_leaves_the_other_parameter_alone() {
    let mut h = instrument_harness(Lang::En);
    let at = h
        .get_by_role_and_label(Role::Slider, "Pickup position")
        .rect()
        .center();
    h.hover_at(at);
    h.run();
    let press = |h: &mut egui_kittest::Harness<'_, (Card, Vec<Action>)>, pos, pressed| {
        h.event(egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        });
        h.step();
    };
    press(&mut h, at, true);
    for i in 1..=6 {
        if i == 3 {
            // Automation moves the horizontal axis's parameter mid-drag.
            h.state_mut().0.params[3].value = 0.9;
        }
        h.hover_at(at + egui::vec2(0.0, 4.0 * i as f32));
        h.step();
    }
    press(&mut h, at + egui::vec2(0.0, 24.0), false);
    h.run_steps(3);
    let ids: std::collections::BTreeSet<u32> =
        set_params(&h).into_iter().map(|(id, _)| id).collect();
    assert_eq!(
        ids,
        [2].into(),
        "the horizontal parameter keeps its automation"
    );
}

/// Eighth review: an axis the drag took up late moved its parameter from its value at the press,
/// so a value automation had set since then jumped back.
#[test]
fn an_axis_a_drag_takes_up_late_moves_on_from_the_value_it_has_then() {
    let mut h = instrument_harness(Lang::En);
    let at = h
        .get_by_role_and_label(Role::Slider, "Pickup position")
        .rect()
        .center();
    h.hover_at(at);
    h.run();
    let press = |h: &mut egui_kittest::Harness<'_, (Card, Vec<Action>)>, pos, pressed| {
        h.event(egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        });
        h.step();
    };
    press(&mut h, at, true);
    // Only sideways first; the vertical parameter (2) stays where it was, at 0.5.
    for i in 1..=3 {
        h.hover_at(at + egui::vec2(4.0 * i as f32, 0.0));
        h.step();
    }
    // Automation moves it.
    h.state_mut().0.params[1].value = 0.9;
    h.state_mut().1.clear();
    // Now the pointer moves down a little.
    h.hover_at(at + egui::vec2(12.0, 4.0));
    h.step();
    press(&mut h, at + egui::vec2(12.0, 4.0), false);
    h.run_steps(3);
    let vertical: Vec<f64> = set_params(&h)
        .into_iter()
        .filter_map(|(id, value)| (id == 2).then_some(value))
        .collect();
    assert!(!vertical.is_empty(), "the vertical parameter moves");
    assert!(
        vertical.iter().all(|value| (value - 0.9).abs() < 0.1),
        "it moves on from 0.9: {vertical:?}"
    );
}

#[test]
fn a_clipped_dropdown_accepts_clicks_only_inside_the_visible_strip() {
    use komponist_plugin_contract::device_canvas::{
        Action as TargetAction, Shape, Transform, Value,
    };
    let mut h = instrument_harness(Lang::En);
    let mut list = mechanism();
    list.frames[0].shapes = vec![Shape::Group {
        transform: Transform::default(),
        clip: Some([[60., 40.], [180., 46.]]),
        opacity: Value::Fixed(1.),
        when: None,
        children: vec![Shape::Target {
            id: "model".into(),
            points: vec![[60., 40.], [180., 40.], [180., 60.], [60., 60.]],
            label: "hammer".into(),
            action: TargetAction::Dropdown {
                param_id: 1,
                options: vec!["strike".into(), "upright".into()],
            },
        }],
    }];
    h.state_mut().0.display = Some(list.into());
    h.run();
    let field = h.get_by_role_and_label(Role::ComboBox, "Hammer").rect();
    for (offset, opens) in [(12., false), (3., true)] {
        let pos = field.center_top() + egui::vec2(0., offset);
        h.hover_at(pos);
        h.run();
        for pressed in [true, false] {
            h.event(egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            });
        }
        h.run_steps(5);
        assert_eq!(
            h.query_by_role_and_label(Role::ListBoxOption, "Upright")
                .is_some(),
            opens
        );
    }
}
