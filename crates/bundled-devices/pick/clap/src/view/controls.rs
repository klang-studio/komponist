use super::*;
// Two rows below the neck, clear of the sound hole and mic. Keep each
// part's four primary rows at the standard slider-list height.
// Keep the third control clear of the lower horn.
const WIDTH: f32 = 68.;
impl Scene<'_> {
    pub(super) fn controls(&self, p: &mut Painter) {
        for (option, ids) in [
            (
                0,
                &[
                    "grid",
                    "window",
                    "let_ring",
                    "bend_range",
                    "slide_time",
                    "vibrato_rate",
                ][..],
            ),
            (1, &["tuning", "buzz"]),
            (
                2,
                if self.model == 1 {
                    &["noises", "mute", "profile"][..]
                } else {
                    &["noises", "mute"]
                },
            ),
            (6, &["bass", "amp_off"]),
            (8, &["treble", "mic_axis"]),
        ] {
            if (option == 6 && self.model != 1) || (option == 8 && self.model != 2) {
                continue;
            }
            p.group(
                Group::default().when(Condition::Selected {
                    selector: "part".into(),
                    option,
                }),
                |p| {
                    for (i, &id) in ids.iter().enumerate() {
                        let x = 6. + (WIDTH + 3.) * (i % 3) as f32;
                        let y = 138. + 30. * (i / 3) as f32;
                        let area = rect(x, y, WIDTH, 27.);
                        let v = self.get(id);
                        let param_id = self.wire(id);
                        let wire = komponist_pick::SPEC
                            .params()
                            .iter()
                            .find(|p| p.id.as_str() == id)
                            .unwrap();
                        let f = wire.to_normalized(v as f64) as f32;
                        let center = x + WIDTH / 2.;
                        let name = format!("control{option}_{id}");
                        let action = match id {
                            "let_ring" | "amp_off" => {
                                label(p, center, y + 13., id, if v > 0. { ink() } else { dim() });
                                Action::Toggle { param_id }
                            }
                            "grid" | "profile" => {
                                label(p, center, y + 13., &self.choice(id), dim());
                                Action::Set {
                                    param_id,
                                    value: if v as f64 >= wire.range().1 {
                                        0.
                                    } else {
                                        v as f64 + 1.
                                    },
                                }
                            }
                            _ => {
                                p.label(
                                    [center, y + 6.],
                                    id,
                                    Alignment::Center,
                                    TextStyle::ValueXxs,
                                    dim(),
                                );
                                let number = match id {
                                    "window" | "slide_time" => format!("{v:.0} ms"),
                                    "vibrato_rate" | "tuning" => format!("{v:.1} Hz"),
                                    "bend_range" => format!("+{v:.0}"),
                                    _ => format!("{:.0} %", 100. * v),
                                };
                                p.value(
                                    [center, y + 18.],
                                    number,
                                    Alignment::Center,
                                    TextStyle::ValueXxs,
                                    Paint::role("text.1"),
                                );
                                Action::Drag {
                                    x: Some(Axis {
                                        param_id,
                                        per_unit: 1. / WIDTH,
                                    }),
                                    y: None,
                                }
                            }
                        };
                        p.line([x, y + 26.], [x + WIDTH, y + 26.], edge(), HAIR);
                        if f > 0. {
                            p.line([x, y + 26.], [x + WIDTH * f, y + 26.], ink(), HAIR);
                        }
                        target(p, &name, area, id, action);
                    }
                },
            );
        }
    }
}
