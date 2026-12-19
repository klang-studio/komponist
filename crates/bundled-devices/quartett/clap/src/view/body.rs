//! The front plate and a log-frequency illustration of the physical modes.
//! The plot uses the model's mode table and hill, not an FFT of the output.
use super::*;

fn hz_x(f: f32) -> f32 {
    LEFT + (RIGHT - LEFT) * (f / 40.).ln() / 200f32.ln()
}
fn height(a: &Patch, f: f32, mute: bool) -> f32 {
    let (hill, q, gain) = a.model.hill;
    let peak = |center: f32, width: f32| 1. / (1. + ((f / center).ln() * width).powi(2));
    let mut level = 17.
        + 12. * (f / 300.).log2().clamp(-1., 1.)
        + a.tilt * 11. * (f / 1000.).log2().clamp(-1., 1.);
    for (i, m) in a.model.sig_modes.iter().enumerate() {
        let wolf = if i == a.model.wolf_mode && a.index >= 2 {
            12. * a.wolf
        } else {
            0.
        };
        level += (10. + 34. * m.rad + wolf)
            * (0.55 + 0.45 * a.resonance)
            * peak(m.f, m.q * (0.13 + 0.24 * a.resonance));
    }
    let center = if mute { hill * 0.78 } else { hill };
    level += gain * peak(center, q * 1.35) * if mute { 1.4 } else { 3. };
    if mute {
        level -= 16. * (f / 3000.).min(1.);
    }
    (level - 12. * (f / 4000.).min(2.)).clamp(4., 92.)
}
fn response(p: &mut Painter, a: &Patch) {
    let curve = |mute| {
        (0..=250)
            .map(|i| {
                let f = 40. * 200f32.powf(i as f32 / 250.);
                [hz_x(f), FLOOR - height(a, f, mute)]
            })
            .collect()
    };
    p.rectangle(
        [LEFT, 50.],
        [RIGHT, FLOOR],
        0.,
        Style::stroke(role("line.2"), 1.),
    );
    label(p, [LEFT, 40.], "modes", Alignment::Left, dim());
    for (f, n) in [
        (50., "50"),
        (100., "100"),
        (200., "200"),
        (500., "500"),
        (1000., "1k"),
        (2000., "2k"),
        (5000., "5k"),
    ] {
        let x = hz_x(f);
        p.line([x, 50.], [x, FLOOR], role("line.1"), 1.);
        p.value([x, 175.], n, Alignment::Center, TextStyle::ValueXxs, dim());
    }
    p.value(
        [RIGHT, 188.],
        "Hz",
        Alignment::Right,
        TextStyle::ValueXxs,
        dim(),
    );
    if a.mute {
        dashed(p, curve(false), edge());
    }
    p.path(curve(a.mute), ink(), 1.5);
    for (i, n, dx) in [(0, "A0", 0.), (3, "B1−", -9.), (4, "B1+", 10.)] {
        let f = a.model.sig_modes[i].f;
        p.value(
            [hz_x(f) + dx, (FLOOR - height(a, f, a.mute) - 10.).max(60.)],
            n,
            Alignment::Center,
            TextStyle::ValueXxs,
            dim(),
        );
    }
    let h = a.model.hill.0 * if a.mute { 0.78 } else { 1. };
    label(
        p,
        [hz_x(h), FLOOR - height(a, h, a.mute) - 12.],
        "hill",
        Alignment::Center,
        dim(),
    );
    if a.index >= 2 {
        let f = a.model.sig_modes[a.model.wolf_mode].f;
        let x = hz_x(f);
        let y = FLOOR - height(a, f, a.mute);
        p.polygon(
            vec![[x - 5., y], [x, y - 5.], [x + 5., y], [x, y + 5.]],
            Style::stroke(ink(), 1.),
        );
        label(
            p,
            [RIGHT, 40.],
            &format!("wolf{}", a.index),
            Alignment::Right,
            ink(),
        );
    }
}
fn partials(p: &mut Painter, a: &Patch, i: usize) {
    let base = a.tuning * 2f32.powf((a.model.open[i] as f32 - 69.) / 12.);
    let pitch = format!("pitch{i}");
    let step = hz_x(80.) - hz_x(40.);
    let shift = curve(&pitch, vec![[-36., step * 3.], [0., 0.], [36., step * 3.]]);
    let group = Group::default()
        .clip([LEFT, 50.], [RIGHT, FLOOR])
        .translate(shift, 0.)
        .opacity(brightness(i))
        .when(range(&format!("level{i}"), 0.01, 2.));
    p.group(group, |p| {
        for k in 1..=28 {
            let f = base * k as f32;
            if f > 8000. {
                break;
            }
            let x = hz_x(f);
            let scale = curve(
                &pitch,
                (-6..=6)
                    .map(|n| {
                        let interval = n as f32 * 6.;
                        [
                            interval,
                            height(a, f * 2f32.powf(interval.abs() / 12.), a.mute)
                                / (k as f32).sqrt(),
                        ]
                    })
                    .collect(),
            );
            p.group(Group::default().scale([x, FLOOR], 1., scale), |p| {
                p.line([x, FLOOR], [x, FLOOR - 1.], role("text.1").mix(0.35), 1.);
            });
        }
    });
}
pub(super) fn paint(p: &mut Painter, a: &Patch) {
    plate(p, a, true);
    dashed(p, vec![[53., 47.], [51., 146.]], edge());
    p.circle([74., 118.], 3., Style::stroke(dim(), 1.));
    p.polygon(
        vec![[57., 0.], [73., 0.], [77., 80.], [53., 80.]],
        Style::fill(well()),
    );
    p.polygon(
        vec![[52., 126.], [78., 126.], [70., 173.], [60., 173.]],
        Style::fill(well()),
    );
    for i in 0..4 {
        let d = i as f32 - 1.5;
        let path = vec![
            [65. + d * 3., 0.],
            [65. + d * 8., 112.],
            [65. + d * 3., 171.],
        ];
        p.path(path.clone(), edge(), 1.);
        p.path(path, ink().opacity(brightness(i)), 1.6);
    }
    p.line([47., 112.], [83., 112.], role("text.1"), 3.);
    if a.mute {
        p.rectangle(
            [53., 108.],
            [77., 116.],
            radius::S,
            Style {
                fill: Some(well()),
                ..Style::stroke(ink(), 1.5)
            },
        );
        label(p, [86., 104.], "mute", Alignment::Left, ink());
    }
    p.rectangle(
        [129., 151.],
        [137., 166.],
        radius::M,
        Style::stroke(dim(), 1.),
    );
    p.line([133., 166.], [133., 178.], dim(), 1.);
    for n in 0..=a.perspective {
        let r = 9. + 5. * n as f32;
        p.path(arc([133., 158.], [r, r], -36., 36., 8), dim(), 1.);
    }
    label(
        p,
        [139., 188.],
        &format!("mic{}", a.perspective),
        Alignment::Center,
        dim(),
    );
    response(p, a);
    for i in 0..4 {
        partials(p, a, i);
    }
    for (i, area) in [
        (1, box_at(16., 28., 98., 155.)),
        (2, box_at(118., 144., 46., 53.)),
        (0, box_at(54., 0., 22., 171.)),
    ] {
        let key = format!("part{i}");
        visible(
            p,
            Condition::Hovered {
                target: key.clone(),
            },
            |p| p.polygon(area.clone(), Style::stroke(ink(), 1.)),
        );
        p.target(
            &key,
            area,
            &key,
            Action::Select {
                selector: "part".into(),
                option: i,
            },
        );
    }
}
