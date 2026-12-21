use super::*;

fn rectangle() -> Shape {
    Shape::Rectangle {
        min: [10.0, 20.0],
        max: [40.0, 30.0],
        radius: 2.0,
        style: Style {
            fill: Some(Paint::role("surface.3").mix(0.5)),
            stroke: Some(Paint::role(INK)),
            width: 1.0,
            dash: None,
        },
    }
}

fn list(shapes: Vec<Shape>) -> DisplayList {
    DisplayList {
        frames: vec![Frame {
            key: "mechanism".to_owned(),
            shapes,
        }],
        fm_topologies: vec![],
    }
}

fn rejects(shape: Shape) {
    let list = list(vec![shape]);
    assert!(list.encode().is_none(), "{list:?}");
    let wire = serde_json::to_vec(&list).unwrap();
    assert!(DisplayList::decode(&wire).is_none(), "{list:?}");
}

fn group(when: Option<Condition>, children: Vec<Shape>) -> Shape {
    Shape::Group {
        transform: Transform::default(),
        clip: None,
        opacity: 1.0.into(),
        when,
        children,
    }
}

#[test]
fn every_shape_round_trips() {
    let hammer = Shape::Group {
        transform: Transform {
            scale: Some(Scale {
                pivot: [133.0, 171.0],
                x: 1.0.into(),
                y: Value::Live(Live {
                    live: "lift".to_owned(),
                    since: vec![],
                    map: Some([1.0, 0.6]),
                }),
            }),
            rotate: Some(Rotate {
                pivot: [248.0, 101.0],
                degrees: Value::Live(Live {
                    live: "attack".to_owned(),
                    since: vec![[0.0, 0.0], [12.0, 1.0], [90.0, 0.0]],
                    map: Some([-23.0, 0.0]),
                }),
            }),
            translate: Some([Value::Fixed(0.0), 2.0.into()]),
        },
        clip: Some([[0.0, 0.0], [476.0, 200.0]]),
        opacity: 0.75.into(),
        when: Some(Condition::Not(Box::new(Condition::All(vec![
            Condition::Selected {
                selector: "part".to_owned(),
                option: 1,
            },
            Condition::Any(vec![
                Condition::Hovered {
                    target: "pickup".to_owned(),
                },
                Condition::Dragged {
                    target: "pickup".to_owned(),
                },
                Condition::Editing { param_id: 7 },
            ]),
        ])))),
        children: vec![
            rectangle(),
            Shape::Path {
                points: vec![[0.0, 0.0], [10.0, 0.0], [5.0, 8.0]],
                closed: true,
                style: Style::fill(
                    Paint::role("canvas.white-key")
                        .blend("meter.loud", 0.3)
                        .opacity(Value::Live(Live {
                            live: "energy".to_owned(),
                            since: vec![],
                            map: None,
                        })),
                ),
            },
            Shape::Ellipse {
                center: [5.0, 5.0],
                radius: [3.0, 2.0],
                style: Style {
                    dash: Some([2.0, 2.0]),
                    ..Style::stroke(Paint::role("line.2"), 0.0)
                },
            },
            Shape::Text {
                at: [1.0, 1.0],
                text: Text::Label("hammer".to_owned()),
                alignment: Alignment::Left,
                style: TextStyle::Ui,
                paint: Paint::role("text.2"),
            },
            Shape::Text {
                at: [1.0, 9.0],
                text: Text::Value("−6.0 dB".to_owned()),
                alignment: Alignment::Right,
                style: TextStyle::ValueXs,
                paint: Paint::role(INK),
            },
            Shape::Target {
                id: "pickup".to_owned(),
                points: vec![[300.0, 88.0], [404.0, 88.0], [404.0, 96.0]],
                label: "pickup_handle".to_owned(),
                action: Action::Drag {
                    x: Some(Axis {
                        param_id: 3,
                        per_unit: 0.0357,
                    }),
                    y: Some(Axis {
                        param_id: 4,
                        per_unit: -0.0556,
                    }),
                },
            },
            Shape::Target {
                id: "bar".to_owned(),
                points: vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0]],
                label: "bar".to_owned(),
                action: Action::Select {
                    selector: "part".to_owned(),
                    option: 1,
                },
            },
            Shape::Target {
                id: "reed".to_owned(),
                points: vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0]],
                label: "reed".to_owned(),
                action: Action::Set {
                    param_id: 0,
                    value: 1.0,
                },
            },
            Shape::Target {
                id: "strike".to_owned(),
                points: vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0]],
                label: "strike".to_owned(),
                action: Action::Audition { key: 60 },
            },
        ],
    };
    let list = list(vec![hammer]);
    assert_eq!(
        DisplayList::decode(&list.encode().unwrap()),
        Some(list.clone())
    );
    assert_eq!(list.frames[0].walk().count(), 10);
    let wire = String::from_utf8(list.encode().unwrap()).unwrap();
    assert!(
        wire.contains(r#""fill":{"role":"surface.3","mix":0.5}"#),
        "{wire}"
    );
}

#[test]
fn short_forms_decode_with_their_defaults() {
    let wire = br#"{"frames":[{"key":"scope","shapes":[
        {"kind":"path","points":[[0,0],[1,1]],"stroke":{"role":"ink"}},
        {"kind":"text","at":[0.5,0.5],"text":{"label":"title"},"paint":{"role":"text.1"}}
    ]}]}"#;
    let list = DisplayList::decode(wire).unwrap();
    let Shape::Path { closed, style, .. } = &list.frames[0].shapes[0] else {
        panic!("{list:?}")
    };
    assert!(!closed);
    assert_eq!(style.width, 0.0);
    assert_eq!(style.stroke.as_ref().unwrap().opacity, Value::Fixed(1.0));
    let Shape::Text {
        alignment, style, ..
    } = &list.frames[0].shapes[1]
    else {
        panic!("{list:?}")
    };
    assert_eq!(*alignment, Alignment::Center);
    assert_eq!(*style, TextStyle::Label);
}

#[test]
fn malformed_shapes_are_rejected() {
    let path = |points: Vec<Point>, closed, style| Shape::Path {
        points,
        closed,
        style,
    };
    let line = vec![[0.0, 0.0], [1.0, 1.0]];
    let stroke = |role: &str| Style::stroke(Paint::role(role), 0.0);
    rejects(path(vec![[0.0, f32::NAN], [1.0, 1.0]], false, stroke(INK)));
    rejects(path(vec![[0.0, 1e6], [1.0, 1.0]], false, stroke(INK)));
    rejects(path(vec![[0.0, 0.0]], false, stroke(INK)));
    rejects(path(line.clone(), true, stroke(INK)));
    rejects(path(line.clone(), false, Style::default()));
    let dashed = |dash| Style {
        dash: Some(dash),
        ..stroke(INK)
    };
    rejects(path(line.clone(), false, dashed([0.0, 2.0])));
    rejects(path(line.clone(), false, dashed([2.0, f32::INFINITY])));
    rejects(path(
        line.clone(),
        true,
        Style {
            dash: Some([2.0, 2.0]),
            ..Style::fill(Paint::role(INK))
        },
    ));
    rejects(path(line.clone(), false, stroke("purple")));
    rejects(path(line.clone(), false, stroke("color.text.1")));
    rejects(path(
        line.clone(),
        false,
        Style::stroke(Paint::role("text.1").blend("purple", 0.5), 0.0),
    ));
    let mut filled = stroke("text.1");
    filled.fill = Some(Paint::role(INK));
    rejects(path(line.clone(), false, filled));
    rejects(path(
        line.clone(),
        false,
        Style::stroke(Paint::role(INK), 17.0),
    ));
    let paint = |paint: Paint| Style::stroke(paint, 0.0);
    rejects(path(
        line.clone(),
        false,
        paint(Paint::role("text.1").mix(1.5)),
    ));
    rejects(path(
        line.clone(),
        false,
        paint(Paint::role("text.1").opacity(-0.25)),
    ));
    let backwards = Live {
        live: "attack".to_owned(),
        since: vec![[10.0, 0.0], [5.0, 1.0]],
        map: None,
    };
    rejects(path(
        line.clone(),
        false,
        paint(Paint::role("text.1").opacity(Value::Live(backwards))),
    ));
    rejects(Shape::Rectangle {
        min: [2.0, 0.0],
        max: [1.0, 1.0],
        radius: 0.0,
        style: stroke(INK),
    });
    for text in [
        Text::Value("Hammer".to_owned()),
        Text::Label("Hammer".to_owned()),
    ] {
        rejects(Shape::Text {
            at: [0.0, 0.0],
            text,
            alignment: Alignment::Left,
            style: TextStyle::Label,
            paint: Paint::role(INK),
        });
    }
    let target = |id: &str, action| Shape::Target {
        id: id.to_owned(),
        points: vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0]],
        label: "handle".to_owned(),
        action,
    };
    rejects(target("pickup", Action::Drag { x: None, y: None }));
    rejects(target(
        "pickup",
        Action::Drag {
            x: Some(Axis {
                param_id: 1,
                per_unit: 0.0,
            }),
            y: None,
        },
    ));
    // Sixth review: one parameter on both axes would take two values in one move.
    let axis = |per_unit| {
        Some(Axis {
            param_id: 3,
            per_unit,
        })
    };
    rejects(target(
        "pickup",
        Action::Drag {
            x: axis(0.01),
            y: axis(-0.01),
        },
    ));
    rejects(target("strike", Action::Audition { key: 128 }));
    for options in [
        vec!["one".into()],
        vec!["one".into(), "not a label key".into()],
    ] {
        rejects(target(
            "choice",
            Action::Dropdown {
                param_id: 7,
                options,
            },
        ));
    }
    rejects(target(
        "model",
        Action::Set {
            param_id: 0,
            value: f64::NAN,
        },
    ));
    let mut clipped = group(None, vec![rectangle()]);
    if let Shape::Group { clip, .. } = &mut clipped {
        *clip = Some([[10.0, 0.0], [0.0, 10.0]]);
    }
    rejects(clipped);
    // A clip inside a rotating group would be its bounding box: rejected, at any depth. A
    // group's own rotation is fine, its clip is in the parent's coordinates.
    let clip_in = |rotate_outer: bool, rotate_own: bool| {
        let mut inner = group(None, vec![rectangle()]);
        if let Shape::Group {
            clip, transform, ..
        } = &mut inner
        {
            *clip = Some([[0.0, 0.0], [10.0, 10.0]]);
            transform.rotate = rotate_own.then_some(Rotate {
                pivot: [0.0, 0.0],
                degrees: Value::Fixed(30.0),
            });
        }
        let mut outer = group(None, vec![group(None, vec![inner])]);
        if let Shape::Group { transform, .. } = &mut outer {
            transform.rotate = rotate_outer.then_some(Rotate {
                pivot: [0.0, 0.0],
                degrees: Value::Fixed(30.0),
            });
        }
        outer
    };
    rejects(clip_in(true, false));
    assert!(list(vec![clip_in(false, true)]).encode().is_some());
    let mut stretched = group(None, vec![rectangle()]);
    if let Shape::Group { transform, .. } = &mut stretched {
        transform.scale = Some(Scale {
            pivot: [0.0, 0.0],
            x: f32::INFINITY.into(),
            y: 1.0.into(),
        });
    }
    rejects(stretched);
    let select = Action::Select {
        selector: "part".to_owned(),
        option: 0,
    };
    rejects(group(
        None,
        vec![target("pickup", select.clone()), target("pickup", select)],
    ));
    let mut deep = rectangle();
    for _ in 0..MAX_DEPTH {
        deep = group(None, vec![deep]);
    }
    rejects(deep);
    let mut condition = Condition::Editing { param_id: 1 };
    for _ in 0..MAX_DEPTH {
        condition = Condition::Not(Box::new(condition));
    }
    rejects(group(Some(condition), vec![rectangle()]));
    let short = path(line, false, stroke(INK));
    // The shape limit holds whatever the bytes; encoding adds the byte limit.
    assert!(list(vec![short.clone(); MAX_SHAPES]).valid());
    assert!(!list(vec![short; MAX_SHAPES + 1]).valid());
    let shapeless = br#"{"frames":[{"key":"scope"}]}"#;
    assert!(DisplayList::decode(shapeless).is_none());
    assert!(DisplayList::decode(&vec![b' '; MAX_BYTES + 1]).is_none());
    let mut twice = list(vec![rectangle()]);
    twice.frames.push(twice.frames[0].clone());
    assert!(twice.encode().is_none());
}

#[test]
fn live_values_follow_their_envelope_and_range() {
    let live = Live {
        live: "attack".to_owned(),
        since: vec![[0.0, 0.0], [10.0, 1.0], [30.0, 0.5]],
        map: Some([-20.0, 0.0]),
    };
    assert_eq!(live.evaluate(9.0, Some(0.0)), -20.0);
    assert_eq!(live.evaluate(9.0, Some(5.0)), -10.0);
    assert_eq!(live.evaluate(9.0, Some(20.0)), -5.0);
    assert_eq!(live.evaluate(9.0, Some(1000.0)), -10.0);
    assert_eq!(live.evaluate(9.0, None), -10.0);
    assert!(live.moving(Some(20.0)));
    assert!(!live.moving(Some(30.0)));
    assert!(!live.moving(None));
    let raw = Live {
        live: "damper".to_owned(),
        since: vec![],
        map: None,
    };
    assert_eq!(raw.evaluate(0.25, None), 0.25);
    assert!(!raw.moving(Some(0.0)));
}

#[test]
fn conditions_combine() {
    struct State;
    impl PanelState for State {
        fn selected(&self, selector: &str) -> Option<u8> {
            (selector == "part").then_some(2)
        }
        fn hovered(&self, target: &str) -> bool {
            target == "pickup"
        }
        fn dragged(&self, _: &str) -> bool {
            false
        }
        fn editing(&self, param_id: u32) -> bool {
            param_id == 9
        }
    }
    let selected = |option| Condition::Selected {
        selector: "part".to_owned(),
        option,
    };
    let interval = Condition::Range {
        value: Value::Fixed(0.),
        min: -1.,
        max: 1.,
    };
    assert!(interval.holds(&State, &|_| -1.));
    assert!(!interval.holds(&State, &|_| 1.));
    assert!(selected(2).holds(&State, &|_| 0.));
    assert!(!selected(1).holds(&State, &|_| 0.));
    let hovered = Condition::Hovered {
        target: "pickup".to_owned(),
    };
    let all = Condition::All(vec![
        selected(2),
        hovered,
        Condition::Editing { param_id: 9 },
    ]);
    assert!(all.holds(&State, &|_| 0.));
    let dragged = Condition::Dragged {
        target: "pickup".to_owned(),
    };
    let any = Condition::Any(vec![dragged, Condition::Not(Box::new(selected(2)))]);
    assert!(!any.holds(&State, &|_| 0.));
}

#[test]
fn fm_routing_round_trips_and_rejects_malformed_operator_masks() {
    let mut list = DisplayList::decode(br#"{"frames":[]}"#).unwrap();
    assert!(list.fm_topologies.is_empty());
    list.fm_topologies.push(FmFrame {
        key: "routing".to_owned(),
        algorithm: None,
        modulates: vec![2, 1, 0],
        outputs: 5,
        feedback: Some(1),
    });
    assert_eq!(
        DisplayList::decode(&list.encode().unwrap()),
        Some(list.clone())
    );
    let frame = &list.fm_topologies[0];
    assert!(frame.is_carrier(0));
    assert!(!frame.is_carrier(1));
    assert!(frame.is_carrier(2));
    assert!(!frame.is_carrier(3));

    for fields in [
        r#""modulates":[],"outputs":0"#,
        r#""modulates":[0,0,0,0,0,0,0,0,0],"outputs":0"#,
        r#""modulates":[0,0],"outputs":4"#,
        r#""modulates":[4,0],"outputs":2"#,
        r#""modulates":[1,0],"outputs":2"#,
        r#""modulates":[0,0],"outputs":2,"feedback":2"#,
        r#""modulates":[0,0],"outputs":2,"algorithm":0"#,
    ] {
        let wire = format!(r#"{{"frames":[],"fm_topologies":[{{"key":"routing",{fields}}}]}}"#);
        assert!(DisplayList::decode(wire.as_bytes()).is_none(), "{wire}");
    }

    list.frames.push(Frame {
        key: "routing".into(),
        shapes: vec![],
    });
    assert!(list.encode().is_none());
}

#[test]
fn toggle_round_trips_and_requires_a_writable_boolean() {
    let list = list(vec![Shape::Target {
        id: "mute".into(),
        points: vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0]],
        label: "mute".into(),
        action: Action::Toggle { param_id: 7 },
    }]);
    assert_eq!(list.toggle_parameter_ids(), BTreeSet::from([7]));
    let bytes = list.encode().unwrap();
    let wire: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(
        wire["frames"][0]["shapes"][0]["action"],
        serde_json::json!({"toggle": {"param_id": 7}})
    );
    assert_eq!(DisplayList::decode(&bytes), Some(list.clone()));

    use crate::params::param_flags;

    let boolean = ParamInfo {
        id: 7,
        name: "Mute".into(),
        module: String::new(),
        min: 0.0,
        max: 1.0,
        default: 0.0,
        step_count: 1,
        flags: param_flags::STEPPED,
    };
    assert!(list.valid_toggle_parameters(|| vec![boolean.clone()]));
    assert!(!list.valid_toggle_parameters(Vec::new));
    for invalid in [
        ParamInfo {
            id: 8,
            ..boolean.clone()
        },
        ParamInfo {
            min: -1.0,
            ..boolean.clone()
        },
        ParamInfo {
            max: 2.0,
            ..boolean.clone()
        },
        ParamInfo {
            step_count: 2,
            ..boolean.clone()
        },
        ParamInfo {
            flags: 0,
            ..boolean.clone()
        },
        ParamInfo {
            flags: boolean.flags | param_flags::READ_ONLY,
            ..boolean.clone()
        },
    ] {
        assert!(!list.valid_toggle_parameters(|| vec![invalid]));
    }
}

#[test]
fn pad_navigation_and_the_native_part_menu_round_trip() {
    let target = |key: &str, action| Shape::Target {
        id: key.into(),
        label: key.into(),
        points: vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0]],
        action,
    };
    let menu = target("part-menu", Action::PartMenu);
    let pad = target(
        "pad",
        Action::SelectPad {
            pad: 0,
            selection: Some(PadSelection {
                selector: "voice".into(),
                option: 1,
            }),
        },
    );
    let display = list(vec![menu.clone(), pad]);
    assert_eq!(
        DisplayList::decode(&display.encode().unwrap()),
        Some(display)
    );
    rejects(group(None, vec![menu]));
    rejects(target(
        "pad",
        Action::SelectPad {
            pad: u8::MAX,
            selection: None,
        },
    ));
}

#[test]
fn live_curves_are_bounded_and_interpolate_relative_samples() {
    let curve = |history, points| Value::Curve {
        channel: "moving".into(),
        relative_to: Some("base".into()),
        history,
        points,
    };
    let v = curve(2, vec![[0., 0.], [1., 0.8], [3., 1.]]);
    assert!(v.valid(unit));
    for (input, expected) in [(-2., 0.), (1.5, 0.4), (3., 0.9), (5., 1.)] {
        let result = v.resolve(
            |_| unreachable!(),
            |key, age| {
                assert_eq!(age, 2);
                if key == "moving" { input } else { 1. }
            },
        );
        assert!((result - expected).abs() < 1e-6);
    }
    assert!(!curve(4, vec![[0., 0.], [1., 1.]]).valid(unit));
    assert!(!curve(0, vec![[0., 0.], [0., 1.]]).valid(unit));
    assert!(!curve(0, vec![[0., 0.], [1., 2.]]).valid(unit));
}
