//! Forte Upright: side section of an upright piano action (Forte Upright
//! proposal, corrected side view in the hammer review; internal notes). The
//! key lifts the wippen, the jack throws the hammer and lets off, the
//! backcheck holds the hammer while the key stays down, and the damper lifts
//! in the second half of the key travel or with the pedal.
use super::{Button, button};
use crate::views::devices::metrics::upright as u;
use egui::{Color32, Id, Pos2, Rect, Role, Sense, Shape, Stroke, Ui, WidgetInfo, pos2};
use komponist_plugin_api::signal_taps::PianoActivity;
use komponist_tokens::{color, egui_support::color32};
use komponist_ui::px;

/// Materials, mixed from the palette the way the Tine drawing mixes its wood.
struct Materials {
    wood: Color32,
    molding: Color32,
    felt: Color32,
    underfelt: Color32,
    grain: Color32,
    board: Color32,
    bridge: Color32,
    red_felt: Color32,
    green_felt: Color32,
    damper_felt: Color32,
}

impl Materials {
    fn new() -> Self {
        let warm = color32(color::METER_LOUD);
        let dark = color32(color::SURFACE_3);
        let light = color32(color::SURFACE_4);
        Self {
            wood: light.lerp_to_gamma(warm, 0.45),
            molding: dark.lerp_to_gamma(warm, 0.3),
            felt: dark.lerp_to_gamma(warm, 0.45),
            underfelt: light.lerp_to_gamma(warm, 0.6),
            grain: color32(color::TEXT_2).lerp_to_gamma(warm, 0.5),
            board: dark.lerp_to_gamma(warm, 0.12),
            bridge: dark.lerp_to_gamma(warm, 0.25),
            red_felt: color32(color::STATE_RECORD).lerp_to_gamma(dark, 0.3),
            green_felt: color32(color::METER_OK).lerp_to_gamma(dark, 0.55),
            damper_felt: color32(color::CANVAS_WHITE_KEY),
        }
    }
}

/// Rotation about a pivot in drawing coordinates, positive towards the
/// strings (clockwise on screen).
#[derive(Clone, Copy)]
struct Turn {
    pivot: [f32; 2],
    degrees: f32,
}

impl Turn {
    fn apply(self, [x, y]: [f32; 2]) -> [f32; 2] {
        let (s, c) = self.degrees.to_radians().sin_cos();
        let [cx, cy] = self.pivot;
        [
            cx + (x - cx) * c - (y - cy) * s,
            cy + (x - cx) * s + (y - cy) * c,
        ]
    }
    fn then(self, outer: Turn) -> impl Fn([f32; 2]) -> [f32; 2] {
        move |p| outer.apply(self.apply(p))
    }
}

fn smooth(x: f32) -> f32 {
    let x = x.clamp(0., 1.);
    x * x * (3. - 2. * x)
}

fn quad(a: [f32; 2], b: [f32; 2], c: [f32; 2], steps: usize) -> impl Iterator<Item = [f32; 2]> {
    (1..=steps).map(move |i| {
        let t = i as f32 / steps as f32;
        let m =
            |p: f32, q: f32, r: f32| (1. - t) * (1. - t) * p + 2. * t * (1. - t) * q + t * t * r;
        [m(a[0], b[0], c[0]), m(a[1], b[1], c[1])]
    })
}

fn arc(center: [f32; 2], radius: [f32; 2], from: f32, to: f32, steps: usize) -> Vec<[f32; 2]> {
    (0..=steps)
        .map(|i| {
            let a = from + (to - from) * i as f32 / steps as f32;
            [
                center[0] + radius[0] * a.cos(),
                center[1] + radius[1] * a.sin(),
            ]
        })
        .collect()
}

/// What the drawing reads from the card.
pub(super) struct Inputs<'a> {
    pub id: Id,
    pub rect: Rect,
    pub ink: Color32,
    pub part: usize,
    pub parts: [&'a str; 4],
    pub frame: PianoActivity,
    /// Seconds since the last strike, large when idle.
    pub age: f32,
    pub live: bool,
    pub value: &'a dyn Fn(&str) -> f32,
}

pub(super) fn paint(ui: &mut Ui, painter: &egui::Painter, i: Inputs<'_>) {
    let Inputs {
        id,
        rect,
        ink,
        part,
        parts,
        frame,
        age,
        live,
        value,
    } = i;
    let [w, h] = super::m::ACTION_SIZE;
    let scale = rect.width() / w;
    let ppp = painter.pixels_per_point();
    let width = px::line_width(ppp);
    let at = |[x, y]: [f32; 2]| {
        pos2(
            rect.left() + rect.width() * x / w,
            rect.top() + rect.height() * (y + u::TOP) / h,
        )
    };
    let fg = color32(color::TEXT_2);
    let dim = color32(color::TEXT_4);
    let well = color32(color::WELL);
    let active = |i: usize| if part == i { ink } else { fg };
    let stroke = |c: Color32, line: f32| Stroke::new(line * scale, c);
    let mat = Materials::new();

    // Convex pieces are filled one by one, then outlined as one contour.
    let shape = |outline: &[[f32; 2]],
                 pieces: &[&[[f32; 2]]],
                 f: &dyn Fn([f32; 2]) -> [f32; 2],
                 fill: Color32,
                 line: Stroke| {
        for piece in pieces {
            let points = piece.iter().map(|&p| at(f(p))).collect();
            painter.add(Shape::convex_polygon(points, fill, Stroke::NONE));
        }
        let points: Vec<Pos2> = outline.iter().map(|&p| at(f(p))).collect();
        painter.add(Shape::closed_line(points, line));
    };
    let convex =
        |points: &[[f32; 2]], f: &dyn Fn([f32; 2]) -> [f32; 2], fill: Color32, line: Stroke| {
            shape(points, &[points], f, fill, line);
        };
    let rect_points =
        |x: f32, y: f32, w: f32, h: f32| [[x, y], [x + w, y], [x + w, y + h], [x, y + h]];
    let id_f = |p: [f32; 2]| p;
    let dot = |c: [f32; 2], r: f32, line: Color32, f: &dyn Fn([f32; 2]) -> [f32; 2]| {
        painter.circle(at(f(c)), r * scale, well, Stroke::new(width, line));
    };

    // Motion. The key goes down within 60 ms and returns within 80 ms.
    let struck = live && age < u::STRIKE_TIME;
    let down = ui.ctx().animate_bool_with_time(
        id.with("key"),
        live && (frame.held || struck),
        if frame.held || struck { 0.06 } else { 0.08 },
    );
    let kd = smooth(down);
    let lift = 101. * (3. * kd).to_radians().sin();
    // The hammer is thrown, flies free after let-off and rebounds into the
    // backcheck while the key is held, then falls back to the rail.
    let caught = ui
        .ctx()
        .animate_bool_with_time(id.with("check"), live && frame.held, 0.04);
    let rest = u::REST + (u::CHECK - u::REST) * caught;
    let hammer = if struck {
        u::REST + (u::STRIKE - u::REST) * (age / u::STRIKE_TIME).powi(2)
    } else if live {
        rest + (u::STRIKE - rest) * (-(age - u::STRIKE_TIME) / 0.025).exp()
    } else {
        u::REST
    };
    let letoff = if live && age > 0.09 && kd > 0.5 {
        8.
    } else {
        0.
    };
    let pedal = ui
        .ctx()
        .animate_bool_with_time(id.with("pedal"), live && frame.pedal, 0.05);
    let off = 10. * pedal.max(((kd - 0.45) / 0.4).clamp(0., 1.));
    let swing = if live {
        (38. * age).sin() * frame.energy
    } else {
        0.
    };
    let hard = value("hardness");

    // Soundboard with its grain, bridge and the two rails.
    let board = active(3);
    convex(
        &rect_points(331., 9., 23., 145.),
        &id_f,
        mat.board,
        stroke(board, 1.),
    );
    for g in 0..5 {
        let x = 335. + g as f32 * 3.6;
        let mut points = vec![at([x, 13.])];
        points.extend(quad([x, 13.], [x - 2., 51.], [x, 89.], 8).map(at));
        points.extend(quad([x, 89.], [x + 2., 127.], [x, 150.], 8).map(at));
        painter.add(Shape::line(
            points,
            stroke(mat.grain.gamma_multiply(0.6), 0.5 + 0.45 * value("body")),
        ));
    }
    convex(
        &[[331., 120.], [308., 120.], [294., 135.], [331., 135.]],
        &id_f,
        mat.bridge,
        stroke(board, 1.2),
    );
    for y in [4., 154.] {
        convex(
            &rect_points(325., y, 35., 6.),
            &id_f,
            color32(color::SURFACE_3),
            stroke(board, 1.),
        );
    }

    // One string in the wound bass, two in the tenor and three above.
    let key = if live { frame.key } else { 60 };
    let count = match key {
        ..33 => 1,
        33..48 => 2,
        _ => 3,
    };
    let bass = count == 1;
    let spread = value("spread");
    for s in 0..count {
        let x = 295. + s as f32 * (3. + 3. * spread);
        let mut points = vec![at([x, 12.])];
        points.extend(
            quad(
                [x, 12.],
                [x + 9. * swing * (s as f32 * 0.5).cos(), 72.],
                [x, 134.],
                16,
            )
            .map(at),
        );
        points.push(at([x + 10., 154.]));
        let c = if bass { mat.grain } else { active(1) };
        painter.add(Shape::line(
            points,
            stroke(c, if bass { 2.8 } else { 1.35 }),
        ));
        dot([x, 11.], 2.4, active(1), &id_f);
        dot([x + 10., 155.], 2., active(1), &id_f);
    }

    // Key frame, balance rail and the key with its capstan.
    painter.line_segment([at([28., 148.]), at([265., 148.])], stroke(dim, 1.3));
    convex(
        &[[113., 148.], [121., 133.], [130., 148.]],
        &id_f,
        color32(color::SURFACE_3),
        stroke(dim, 1.3),
    );
    let key_turn = Turn {
        pivot: [121., 135.],
        degrees: -3. * kd,
    };
    let k = |p| key_turn.apply(p);
    convex(
        &rect_points(27., 126., 219., 9.),
        &k,
        color32(color::SURFACE_4),
        stroke(fg, 1.1),
    );
    convex(
        &rect_points(26., 121., 82., 9.),
        &k,
        color32(color::CANVAS_WHITE_KEY),
        stroke(color32(color::CANVAS_WHITE_KEY_EDGE), 1.),
    );
    convex(
        &rect_points(217., 110., 11., 16.),
        &k,
        color32(color::SURFACE_3),
        stroke(fg, 1.),
    );
    dot([121., 135.], 3., fg, &k);

    // Wippen about its front flange, carrying the jack.
    let wippen = Turn {
        pivot: [153., 96.],
        degrees: -(lift / 69.).atan().to_degrees(),
    };
    let wp = |p| wippen.apply(p);
    shape(
        &[
            [150., 91.],
            [180., 89.],
            [209., 99.],
            [248., 99.],
            [248., 109.],
            [205., 110.],
            [179., 100.],
            [150., 100.],
        ],
        &[
            &[[150., 91.], [180., 89.], [179., 100.], [150., 100.]],
            &[[180., 89.], [209., 99.], [205., 110.], [179., 100.]],
            &[[209., 99.], [248., 99.], [248., 109.], [205., 110.]],
        ],
        &wp,
        color32(color::SURFACE_3),
        stroke(fg, 1.1),
    );
    let jack = Turn {
        pivot: [214., 100.],
        degrees: letoff,
    }
    .then(wippen);
    shape(
        &[
            [210., 99.],
            [221., 79.],
            [233., 79.],
            [234., 85.],
            [226., 86.],
            [219., 100.],
        ],
        &[
            &[[210., 99.], [221., 79.], [226., 86.], [219., 100.]],
            &[[221., 79.], [233., 79.], [234., 85.], [226., 86.]],
        ],
        &jack,
        color32(color::SURFACE_3),
        stroke(fg, 1.),
    );
    dot([153., 96.], 3., fg, &wp);
    dot([214., 100.], 2.5, fg, &wp);

    // Hammer rail with its felt.
    convex(
        &rect_points(223., 54., 8., 11.),
        &id_f,
        color32(color::SURFACE_4),
        stroke(dim, 1.),
    );

    // Damper: lever on the wippen's spoon; a narrow wooden head with a green
    // felt at the wire, a red felt and the white damper felt at the string.
    let damper = active(2);
    painter.add(Shape::line(
        [
            [245., 100. - lift * 0.9],
            [266. - off, 85.],
            [266. - off, 71.],
            [281. - off, 71.],
        ]
        .into_iter()
        .map(at)
        .collect(),
        stroke(damper, 2.),
    ));
    dot([260., 89.], 3., damper, &id_f);
    let piece = |x: f32, y: f32, w: f32, h: f32, fill: Color32, line: Stroke| {
        convex(&rect_points(x - off, y, w, h), &id_f, fill, line);
    };
    piece(280.5, 67., 2.5, 8., mat.green_felt, Stroke::NONE);
    piece(283., 59., 3., 24., mat.wood, stroke(damper, 1.));
    piece(286., 59., 1.2, 24., mat.red_felt, Stroke::NONE);
    piece(287.2, 60., 7.8, 22., mat.damper_felt, stroke(damper, 1.));
    for l in 0..3 {
        let x = 289. - off + 2. * l as f32;
        painter.line_segment(
            [at([x, 62.]), at([x, 80.])],
            stroke(color32(color::TEXT_3), 0.6),
        );
    }

    // Hammer: butt, shank and the head in section. The molding runs as a
    // tongue into a teardrop of felt whose round crown meets the strings.
    let turn = Turn {
        pivot: u::HAMMER_PIVOT,
        degrees: hammer,
    };
    let hm = |p| turn.apply(p);
    let head = active(0);
    convex(
        &[[231., 98.], [242., 82.], [252., 82.], [256., 98.]],
        &hm,
        color32(color::SURFACE_3),
        stroke(head, 1.4),
    );
    for (line, c) in [(5., head), (2.2, well)] {
        painter.line_segment([at(hm([248., 82.])), at(hm([248., 35.]))], stroke(c, line));
    }
    let crown = [282.2, 31.];
    let mut drop = vec![[257.8, 31.]];
    drop.extend(quad([257.8, 31.], [266.5, 24.2], [275.7, 20.2], 6));
    let start = (20.2f32 - 31.).atan2(275.7 - 282.2);
    drop.extend(arc(crown, [12.6; 2], start, -start, 24).into_iter().skip(1));
    drop.extend(quad([275.7, 41.8], [266.5, 37.8], [257.8, 31.], 6));
    drop.pop();
    // Hardness: a denser head is more opaque; its outline stays readable.
    let dense = u::HEAD_OPACITY[0] + (u::HEAD_OPACITY[1] - u::HEAD_OPACITY[0]) * hard;
    convex(
        &drop,
        &hm,
        mat.felt.gamma_multiply(dense),
        stroke(head, 1.3),
    );
    // Felt: the felt line around the crown grows with it.
    let [short, long] = u::FELT_ARC;
    let reach = short + (long - short) * value("felt");
    let points = arc(crown, [u::FELT_RADIUS; 2], -reach, reach, 16)
        .into_iter()
        .map(|p| at(hm(p)))
        .collect();
    painter.add(Shape::line(
        points,
        stroke(mat.grain.gamma_multiply(dense), 0.9),
    ));
    let under = arc([276.5, 31.], [9.5, 4.6], 0., std::f32::consts::TAU, 24);
    painter.add(Shape::convex_polygon(
        under[..24].iter().map(|&p| at(hm(p))).collect(),
        mat.underfelt.gamma_multiply(dense),
        Stroke::NONE,
    ));
    let mut tongue = vec![[254.5, 28.6], [281.5, 28.6]];
    tongue.extend(quad([281.5, 28.6], [284., 28.6], [284., 31.], 3));
    tongue.extend(quad([284., 31.], [284., 33.4], [281.5, 33.4], 3));
    tongue.push([254.5, 33.4]);
    let mut molding = vec![[238., 27.], [251.4, 27.]];
    molding.extend(tongue[..tongue.len() - 1].iter().copied());
    molding.extend([[254.5, 33.4], [251.4, 35.], [238., 35.]]);
    shape(
        &molding,
        &[
            &rect_points(238., 27., 13.4, 8.),
            &[[251.4, 27.], [254.5, 28.6], [254.5, 33.4], [251.4, 35.]],
            &tongue,
        ],
        &hm,
        mat.molding.gamma_multiply(dense),
        stroke(head, 1.1),
    );
    dot(u::HAMMER_PIVOT, 5., head, &hm);

    // Part targets: the drawing and its labels select the tab.
    let labels: [([f32; 2], [f32; 2], f32, Rect); 4] = [
        (
            hm([240., 31.]),
            [146., 28.],
            u::LABEL_WIDTH[0],
            Rect::from_min_max(at([226., 14.]), at([262., 104.])),
        ),
        (
            [303., 26.],
            [404., 24.],
            u::LABEL_WIDTH[1],
            Rect::from_min_max(at([293., 8.]), at([316., 158.])),
        ),
        (
            [291. - off, 71.],
            [404., 75.],
            u::LABEL_WIDTH[2],
            Rect::from_min_max(at([262. - off, 56.]), at([296. - off, 92.])),
        ),
        (
            [354., 123.],
            [414., 130.],
            u::LABEL_WIDTH[3],
            Rect::from_min_max(at([318., 2.]), at([362., 162.])),
        ),
    ];
    let order = [3, 1, 0, 2];
    for &i in &order {
        let (from, to, label_width, hit) = labels[i];
        painter.extend(Shape::dashed_line(
            &[at(from), at(to)],
            Stroke::new(scale, if i == part { ink } else { dim }),
            2. * scale,
            2. * scale,
        ));
        let drawing = ui.interact(hit, id.with(("part", i)), Sense::click());
        drawing.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, part == i, parts[i]));
        let label = Rect::from_center_size(
            at(to),
            egui::vec2(label_width, super::m::ACTION_LABEL) * scale,
        );
        let selected = button(
            ui,
            label,
            id.with(("label", i)),
            parts[i],
            Button::Part(part == i, ink),
        );
        if drawing.clicked() || selected {
            ui.ctx().data_mut(|d| d.insert_temp(id, i));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hammer_turns_towards_the_strings_and_the_jack_follows_the_wippen() {
        let strike = Turn {
            pivot: u::HAMMER_PIVOT,
            degrees: u::STRIKE,
        };
        let rest = Turn {
            pivot: u::HAMMER_PIVOT,
            degrees: u::REST,
        };
        // The crown reaches the strings at the strike and rests well away.
        let crown = [294.8, 31.];
        assert!((strike.apply(crown)[0] - 294.8).abs() < 1e-3);
        assert!(rest.apply(crown)[0] < 260.);
        let wippen = Turn {
            pivot: [153., 96.],
            degrees: -10.,
        };
        let jack = Turn {
            pivot: [214., 100.],
            degrees: 0.,
        }
        .then(wippen);
        assert_eq!(jack([214., 100.]), wippen.apply([214., 100.]));
        assert_eq!(smooth(-1.), 0.);
        assert_eq!(smooth(2.), 1.);
    }
}
