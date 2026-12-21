//! Analog circuits and FM operators, following the Anatomie signal paths.

use super::*;
use metrics::circuit::*;

#[derive(Clone, Copy)]
enum Curve {
    Impulse,
    Resonance,
    Saturation,
    LowPass,
    BandPass,
    Oscillators,
    Noise,
    Pitch,
    Envelope,
    Modulator,
    Carrier,
    Bell,
    Bursts,
    Output,
}
use Curve::*;

#[derive(Clone, Copy)]
struct Block {
    label: &'static str,
    curve: Curve,
    control: Option<&'static str>,
    slot: Option<u8>,
}

fn adjustable(label: &'static str, curve: Curve, control: &'static str, slot: u8) -> Block {
    Block {
        label,
        curve,
        control: Some(control),
        slot: Some(slot),
    }
}

fn passive(label: &'static str, curve: Curve) -> Block {
    Block {
        label,
        curve,
        control: None,
        slot: None,
    }
}

// Read the shared values once per voice, outside the per-block drawing loop.
#[derive(Clone, Copy)]
struct Response {
    decay: f32,
    pitch: f32,
    level: f32,
    index: f32,
    ratio: f32,
    feedback: f32,
    spread: f32,
}

struct Circuit<'a, 'b> {
    p: &'a mut Painter,
    values: &'a Values<'b>,
    voice: Voice,
    decay: &'static str,
    fm: bool,
    response: Response,
}

pub(super) fn part(p: &mut Painter, values: &Values<'_>, voice: Voice, fm: bool) {
    let decay = match (voice.drum, fm, voice.key) {
        (_, _, 39) => "clap_analog_decay",
        (Drum::Hats, true, 46) => "fm_open",
        (Drum::Hats, true, _) => "fm_closed",
        (Drum::Hats, false, 46) => "analog_open",
        (Drum::Hats, false, _) => "analog_closed",
        (_, true, _) => "fm_decay",
        (_, false, _) => "analog_decay",
    };
    let uses_fm = fm && !voice.clap();
    let metal = matches!(voice.drum, Drum::Hats | Drum::Ride | Drum::Crash);
    let read = |id| values.norm(&parameter(voice.prefix, id));
    let response = Response {
        decay: read(decay),
        pitch: read("tune"),
        level: read("level"),
        index: if uses_fm { read("fm_index") } else { 0.0 },
        ratio: if uses_fm { read("fm_ratio") } else { 0.0 },
        feedback: if uses_fm && metal {
            read("fm_feedback")
        } else {
            0.0
        },
        spread: if voice.clap() {
            read("clap_analog_spread")
        } else {
            0.0
        },
    };
    let mut c = Circuit {
        response,
        p,
        values,
        voice,
        decay,
        fm,
    };
    if voice.clap() {
        c.clap();
    } else if metal {
        c.metal();
    } else if fm {
        c.operators();
    } else {
        c.analog();
    }
}

fn parameter(prefix: &str, id: &str) -> String {
    if id.starts_with("clap_") {
        id.into()
    } else {
        format!("{prefix}_{id}")
    }
}

const MID: f32 = TOP + HEIGHT * 0.5;
const AUX: f32 = LOWER + HEIGHT * 0.5;
const BOTTOM: f32 = TOP + HEIGHT;

impl Circuit<'_, '_> {
    fn analog(&mut self) {
        let [a, b, c, d] = COLUMNS;
        let kick = self.voice.drum == Drum::Kick;
        self.connect(a, b);
        self.node(
            a,
            TOP,
            if kick {
                adjustable("trigger", Impulse, "analog_click", 0)
            } else {
                passive("trigger", Impulse)
            },
        );
        self.node(b, TOP, adjustable("resonator", Resonance, self.decay, 1));
        if self.voice.drum == Drum::Snare {
            // The trigger excites both the resonator and the filtered noise branch.
            self.wire(&[[a + WIDTH * 0.5, BOTTOM], [a + WIDTH * 0.5, AUX], [b, AUX]]);
            self.wire(&[[b + WIDTH, AUX], [c, AUX]]);
            self.node(b, LOWER, adjustable("noise", Noise, "analog_noise", 0));
            self.node(c, LOWER, adjustable("filter", BandPass, "analog_bright", 2));
            self.mix();
        } else {
            self.pitch("analog_depth", if kick { 1 } else { 2 });
            if kick {
                self.connect(b, c);
                self.connect(c, d);
                self.node(
                    c,
                    TOP,
                    adjustable("saturation", Saturation, "analog_drive", 2),
                );
                self.node(d, TOP, adjustable("tone", LowPass, "analog_tone", 2));
                self.output_below(d, c);
            } else {
                self.node(c, LOWER, adjustable("noise", Noise, "analog_noise", 0));
                self.mix();
            }
        }
    }

    fn operators(&mut self) {
        let [a, b, c, _] = COLUMNS;
        self.connect(a, b);
        self.node(a, TOP, adjustable("modulator", Modulator, "fm_index", 0));
        self.node(b, TOP, adjustable("carrier", Carrier, self.decay, 1));
        if self.voice.drum == Drum::Snare {
            self.node(c, LOWER, adjustable("noise", Noise, "fm_noise", 2));
            self.mix();
        } else {
            self.pitch("fm_depth", 2);
            self.connect(b, c);
            self.output(c, TOP);
        }
    }

    fn pitch(&mut self, depth: &'static str, slot: u8) {
        let x = COLUMNS[1];
        // Enter at the left of the decay dot's full travel.
        self.up(x + INSET);
        self.node(x, LOWER, adjustable("pitch", Pitch, depth, slot));
    }

    fn metal(&mut self) {
        let [a, b, c, d] = COLUMNS;
        let drum = self.voice.drum;
        self.connect(a, b);
        self.connect(b, c);
        if self.fm {
            let turn = a + WIDTH + ARROW * 1.5;
            let back = a + WIDTH * 0.5;
            let y = TOP - 2.0 * ARROW;
            self.wire(&[
                [a + WIDTH, TOP + TITLE_Y],
                [turn, TOP + TITLE_Y],
                [turn, y],
                [back, y],
                [back, TOP],
            ]);
            self.node(a, TOP, adjustable("modulator", Modulator, "fm_index", 0));
            self.node(b, TOP, passive("carrier", Carrier));
        } else {
            self.node(
                a,
                TOP,
                adjustable("oscillators", Oscillators, "analog_spread", 0),
            );
            self.node(b, TOP, adjustable("filter", BandPass, "analog_bright", 1));
        }
        let (end, slot) = if drum == Drum::Hats && self.fm {
            self.connect(c, d);
            self.node(c, TOP, adjustable("filter", LowPass, "fm_bright", 1));
            (d, 2)
        } else {
            (c, if self.fm { 1 } else { 2 })
        };
        self.node(end, TOP, adjustable("envelope", Envelope, self.decay, slot));
        if drum == Drum::Hats {
            self.output_below(end, metrics::MENU[0] + metrics::MENU[2] + INSET);
        } else {
            let source = match (drum, self.fm) {
                (Drum::Ride, true) => adjustable("bell", Bell, "fm_bell", 2),
                (Drum::Ride, false) => adjustable("bell", Bell, "analog_bell", 2),
                (_, true) => adjustable("noise", Noise, "fm_noise", 2),
                (_, false) => adjustable("noise", Noise, "analog_noise", 2),
            };
            self.node(b, LOWER, source);
            self.up(b + WIDTH * 0.5);
            self.output_below(end, c);
        }
    }

    fn clap(&mut self) {
        let [a, b, c, d] = COLUMNS;
        self.connect(a, b);
        self.connect(b, c);
        self.connect(c, d);
        self.node(a, TOP, passive("noise", Noise));
        self.node(
            b,
            TOP,
            adjustable("filter", BandPass, "clap_analog_bright", 3),
        );
        self.node(c, TOP, passive("vca", Bursts));
        self.node(c, LOWER, adjustable("envelope", Bursts, self.decay, 3));
        self.up(c + WIDTH * 0.5);
        self.output(d, TOP);
        let [x, y] = metrics::CLAP_HANDLE;
        label(self.p, metrics::CLAP_CAPTION, "spread", role("text.2"));
        self.p
            .line([x, y], [x + metrics::POINT_TRAVEL, y], role("text.3"), 1.0);
        handle(
            self.p,
            self.values,
            "clap_analog_spread",
            [x, y],
            self.voice.key,
        );
    }

    fn mix(&mut self) {
        let r = MIX_RADIUS;
        let x = MIX_X;
        let out = x + WIDTH * 0.4;
        self.wire(&[[COLUMNS[1] + WIDTH, MID], [x - r, MID]]);
        self.wire(&[[x, LOWER], [x, MID + r]]);
        self.wire(&[[x + r, MID], [out, MID]]);
        self.p.circle(
            [x, MID],
            r,
            outlined(role("surface.1"), role("text.3"), 1.0),
        );
        for [dx, dy] in [[r * 0.5, 0.0], [0.0, r * 0.5]] {
            self.p
                .line([x - dx, MID - dy], [x + dx, MID + dy], role("text.2"), 1.0);
        }
        self.output(out, TOP);
    }

    fn output_below(&mut self, from: f32, x: f32) {
        // Keep the outlet to the right of the decay point at every setting.
        let outlet = if self.voice.drum == Drum::Kick {
            from + WIDTH * 0.5
        } else {
            from + WIDTH - INSET
        };
        self.wire(&[[outlet, BOTTOM], [outlet, LOWER]]);
        self.output(x, LOWER);
    }

    fn output(&mut self, x: f32, y: f32) {
        self.block(x, y, RIGHT - x, passive("output", Output));
    }

    fn connect(&mut self, from: f32, to: f32) {
        self.wire(&[[from + WIDTH, MID], [to, MID]]);
    }

    fn up(&mut self, x: f32) {
        self.wire(&[[x, LOWER], [x, BOTTOM]]);
    }

    fn wire(&mut self, points: &[Point]) {
        let [x, y] = points[points.len() - 1];
        let [u, v] = points[points.len() - 2];
        let dx = (x - u).clamp(-1.0, 1.0) * ARROW;
        let dy = (y - v).clamp(-1.0, 1.0) * ARROW;
        let draw = |p: &mut Painter, color: Paint| {
            p.path(points.to_vec(), color.clone(), 1.0);
            p.polygon(
                vec![
                    [x, y],
                    [x - dx + dy * 0.65, y - dy - dx * 0.65],
                    [x - dx - dy * 0.65, y - dy + dx * 0.65],
                ],
                Style::fill(color),
            );
        };
        draw(self.p, role("text.3"));
        glow(self.p, self.voice.energy, |p| draw(p, ink()));
    }

    fn node(&mut self, x: f32, y: f32, block: Block) {
        self.block(x, y, WIDTH, block);
    }

    fn norm(&self, id: &str) -> f32 {
        self.values.norm(&parameter(self.voice.prefix, id))
    }

    fn block(&mut self, x: f32, y: f32, w: f32, block: Block) {
        let rect = [x, y, w, HEIGHT];
        let points = self.curve(x, y, w, block);
        let output = matches!(block.curve, Output);
        let draw = |p: &mut Painter, active: bool| {
            let color = if active { ink() } else { role("text.2") };
            let border = if active { ink() } else { role("text.3") };
            let mut style = outlined(role("surface.1"), border, 1.0);
            if block.slot.is_none() {
                style.dash = Some(DASH);
            }
            box_at(p, rect, style);
            if active {
                box_at(p, rect, Style::fill(ink().opacity(TINT)));
            }
            p.label(
                [x + INSET, y + TITLE_Y],
                block.label,
                Alignment::Left,
                TextStyle::Ui,
                color.clone(),
            );
            p.path(
                points.clone(),
                if output { ink().opacity(0.55) } else { color },
                1.0,
            );
        };
        if let Some(slot) = block.slot {
            let selector = self.voice.drum.detail();
            let active = selected(selector, usize::from(slot));
            self.p
                .group(Group::default().when(active.clone()), |p| draw(p, true));
            self.p.group(
                Group::default().when(Condition::Not(Box::new(active))),
                |p| draw(p, false),
            );
            let decay = block.control == Some(self.decay) && !self.voice.clap();
            let mut hit = rect;
            if decay {
                hit[3] -= metrics::POINT_HIT;
            }
            self.p.target(
                format!("block-{}-{}", self.voice.key, block.label),
                corners(hit),
                block.label,
                Action::Select {
                    selector: selector.into(),
                    option: slot,
                },
            );
            if decay {
                let id = parameter(self.voice.prefix, self.decay);
                let start = [x + INSET + metrics::POINT_HIT, y + HEIGHT];
                drag_point(
                    self.p,
                    self.values,
                    &id,
                    start,
                    w - 2.0 * (INSET + metrics::POINT_HIT),
                    self.voice.key,
                );
            }
        } else {
            draw(self.p, false);
            if output {
                glow(self.p, self.voice.energy, |p| p.path(points, ink(), 2.0));
            }
        }
    }

    // Illustrative responses from the current patch, independent of the audio thread.
    fn curve(&self, x: f32, y: f32, w: f32, block: Block) -> Vec<Point> {
        let value = block.control.map_or(1.0, |id| self.norm(id));
        let Response {
            decay,
            pitch,
            level,
            index,
            ratio,
            feedback,
            spread,
        } = self.response;
        let clap = self.voice.clap();
        let metal = matches!(self.voice.drum, Drum::Hats | Drum::Ride | Drum::Crash);
        let fm = self.fm && !clap;
        let contour = match block.curve {
            Pitch => self.norm(if fm { "fm_time" } else { "analog_time" }),
            Modulator if self.voice.drum == Drum::Kick => self.norm("fm_mod_decay"),
            Noise if self.voice.drum == Drum::Snare && !clap => self.norm(if fm {
                "fm_noise_decay"
            } else {
                "analog_noise_decay"
            }),
            _ => decay,
        };
        let steps = metrics::CURVE_STEPS;
        (0..=steps)
            .map(|i| {
                let t = i as f32 / steps as f32;
                let fall = |amount: f32| (-t * (1.4 + 7.0 * (1.0 - amount))).exp();
                let phase = t * std::f32::consts::TAU;
                let noise = ((i * 73 + i * i * 13) % 101) as f32 / 50.0 - 1.0;
                let wave = phase * (2.0 + 4.0 * pitch);
                let modulator =
                    || (phase * (2.0 + 5.0 * ratio) + feedback * (phase * 9.0).sin()).sin();
                let carrier = || (wave + index * 3.0 * modulator()).sin() * fall(decay);
                let bursts = || {
                    let gap = 0.07 + spread * 0.12;
                    let age = t - (t / gap).floor().min(3.0) * gap;
                    (-age * (12.0 - 9.0 * decay)).exp() * fall(decay)
                };
                let sample = match block.curve {
                    Impulse => {
                        if (10..=12).contains(&i) {
                            1.8 * value - 0.8
                        } else {
                            -0.8
                        }
                    }
                    Resonance => (wave + 2.0 * (1.0 - fall(0.0))).sin() * fall(decay),
                    Saturation => ((t - 0.5) * (3.0 + 14.0 * value)).tanh(),
                    LowPass => ((value * 0.65 + 0.18 - t) * 6.0).tanh(),
                    BandPass => 2.0 * (-((t - 0.25 - value * 0.5) * 5.0).powi(2)).exp() - 1.0,
                    Oscillators => {
                        ((phase * 4.0).sin().signum()
                            + (phase * (5.0 + value * 4.0)).sin().signum())
                            * 0.45
                    }
                    Noise => {
                        noise
                            * value.sqrt()
                            * if block.control.is_none() {
                                1.0
                            } else {
                                fall(contour)
                            }
                    }
                    Pitch => 2.0 * value.sqrt() * fall(contour) - 1.0,
                    Envelope => 2.0 * fall(value) - 1.0,
                    Modulator => modulator() * index.sqrt() * fall(contour),
                    Carrier => carrier(),
                    Bell => (phase * 6.0).sin() * value.sqrt() * fall(0.7),
                    Bursts if block.control.is_none() => noise * bursts(),
                    Bursts => 2.0 * bursts() - 1.0,
                    Output => {
                        let signal = if clap {
                            noise * bursts()
                        } else if metal {
                            (0.6 * noise + 0.4 * (phase * 11.0).sin()) * fall(decay)
                        } else if fm {
                            carrier()
                        } else if self.voice.drum == Drum::Snare {
                            (0.55 * wave.sin() + 0.45 * noise) * fall(decay)
                        } else {
                            (wave + 2.0 * (1.0 - fall(0.0))).sin() * fall(decay)
                        };
                        signal * level.sqrt()
                    }
                };
                // Quantise subpixels to bound the serialized display list across all articulations.
                let round = |v: f32| (v * 8.0).round() / 8.0;
                [
                    round(x + INSET + t * (w - 2.0 * INSET)),
                    round(y + WAVE_Y - sample * AMPLITUDE),
                ]
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use komponist_device_sdk::display::Shape;
    use komponist_model::params::ParamId;

    #[test]
    fn each_articulation_has_one_drag_point_clear_of_selectable_blocks() {
        let wire = |id: &str| SPEC.wire(&ParamId::new(id));
        for position in [0.0, 0.5, 1.0] {
            let get = |id: &str| SPEC.params()[wire(id).unwrap() as usize].to_plain(position);
            let values = Values {
                get: &get,
                wire: &wire,
            };
            for drum in Drum::ALL {
                for (i, &(_, key)) in drum.variants().1.iter().enumerate() {
                    let voice = Voice {
                        drum,
                        prefix: if drum == Drum::Toms {
                            drum.energy(i)
                        } else {
                            drum.key()
                        },
                        energy: drum.energy(i),
                        key,
                    };
                    for fm in [false, true] {
                        let mut display = Display::default();
                        display.canvas(drum.key(), |p| part(p, &values, voice, fm));
                        let list = display.finish();
                        let mut handles = Vec::new();
                        let mut blocks = Vec::new();
                        for shape in &list.frames[0].shapes {
                            if let Shape::Target { points, action, .. } = shape {
                                match action {
                                    Action::Drag { .. } => handles.push(points),
                                    Action::Select { .. } => blocks.push(points),
                                    _ => {}
                                }
                            }
                        }
                        assert_eq!(handles.len(), 1, "key {key}, FM {fm}");
                        let handle = handles[0];
                        for block in blocks {
                            assert!(
                                (0..2).any(|axis| handle[2][axis] <= block[0][axis]
                                    || block[2][axis] <= handle[0][axis]),
                                "key {key}, FM {fm}, position {position}"
                            );
                        }
                    }
                }
            }
        }
    }
}
