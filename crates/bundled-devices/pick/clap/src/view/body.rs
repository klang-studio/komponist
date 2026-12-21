use super::*;
use std::f32::consts::TAU;
// A single double-cutaway silhouette for both electric instruments.
// Coordinates are relative to the bridge, with the longer horn below the strings.
fn solid_body(bridge: f32, knots: &[Point]) -> Vec<Point> {
    let mut points = perimeter(knots);
    for [x, y] in &mut points {
        *x += bridge;
        *y += Y;
    }
    points
}
fn outline(bridge: f32, model: usize) -> Vec<Point> {
    let electric: &[Point] = &[
        [-102., 0.],
        [-101., 20.],
        [-106., 27.],
        [-121., 36.],
        [-128., 45.],
        [-125., 51.],
        [-111., 52.],
        [-92., 47.],
        [-68., 36.],
        [-48., 34.],
        [-23., 41.],
        [1., 47.],
        [24., 46.],
        [39., 37.],
        [46., 6.],
        [43., -23.],
        [30., -45.],
        [9., -52.],
        [-13., -49.],
        [-38., -37.],
        [-56., -34.],
        [-77., -41.],
        [-97., -50.],
        [-109., -48.],
        [-109., -42.],
        [-93., -34.],
        [-86., -26.],
        [-88., -20.],
        [-100., -17.],
    ];
    if model != 0 {
        return solid_body(bridge, electric);
    }
    let controls = [
        (-164., 0.),
        (-156., 35.),
        (-125., 47.),
        (-89., 43.),
        (-57., 33.),
        (-18., 51.),
        (20., 56.),
        (55., 42.),
        (69., 0.),
    ];
    let mut points = Vec::new();
    for i in 0..8usize {
        let [a, b, c, d] = [
            controls[i.saturating_sub(1)],
            controls[i],
            controls[i + 1],
            controls[(i + 2).min(8)],
        ];
        for k in 0..8 {
            let t = k as f32 / 8.;
            points.push([
                bridge + spline(a.0, b.0, c.0, d.0, t),
                Y - spline(a.1, b.1, c.1, d.1, t),
            ]);
        }
    }
    points.push([bridge + controls[8].0, Y]);
    for i in (1..64).rev() {
        points.push([points[i][0], 2. * Y - points[i][1]]);
    }
    points
}
fn frame(p: &mut Painter, x: f32, y: f32, w: f32, h: f32, on: bool) {
    p.rectangle(
        [x, y],
        [x + w, y + h],
        radius::S,
        Style::stroke(if on { ink() } else { edge() }, HAIR),
    );
}
impl Scene<'_> {
    pub(super) fn body(&self, p: &mut Painter) {
        let b = self.bridge;
        let acoustic = self.model == 0;
        let mut finish = Style::stroke(edge(), HAIR);
        finish.fill = Some(Paint::role("surface.2"));
        p.polygon(outline(b, self.model), finish);
        frame(p, b - 4., Y - 24., 8., 48., false);
        if acoustic {
            let hole = b - 84.;
            p.circle([hole, Y], 23., Style::fill(well()));
            for r in [19., 22., 24.] {
                p.circle([hole, Y], r, Style::stroke(edge(), HAIR));
            }
            label(
                p,
                if self.get("mic") == 2. {
                    b - 67.
                } else {
                    b + 18.
                },
                170.,
                &self.choice("build"),
                dim(),
            );
            part(
                p,
                3,
                rect(
                    if self.get("mic") == 2. {
                        b - 111.
                    } else {
                        b - 26.
                    },
                    158.,
                    88.,
                    23.,
                ),
            );
            let x = [hole, 255., b][self.get("mic") as usize];
            p.line([x, 127.], [x, 153.], edge(), HAIR);
            p.rectangle(
                [x - 4., 148.],
                [x + 4., 166.],
                radius::M,
                Style::fill(well()),
            );
            frame(p, x - 4., 148., 8., 18., false);
            label(p, x, 182., &self.choice("mic"), dim());
            part(p, 4, rect(x - 42., 144., 84., 48.));
        } else {
            self.pickguard(p);
            self.pickups(p);
            if self.model == 1 {
                self.amplifier(p);
            } else {
                self.bass(p);
            }
        }
    }
    fn pickguard(&self, p: &mut Painter) {
        let guard: &[Point] = &[
            [-92., 18.],
            [-101., 30.],
            [-117., 44.],
            [-100., 43.],
            [-67., 29.],
            [-35., 29.],
            [-13., 33.],
            [-7., 15.],
            [-8., -15.],
            [6., -35.],
            [-6., -44.],
            [-35., -32.],
            [-60., -27.],
            [-81., -31.],
            [-82., -21.],
            [-92., -15.],
        ];
        let mut style = Style::stroke(edge().opacity(0.35), HAIR);
        style.fill = Some(dim().opacity(0.07));
        p.polygon(solid_body(self.bridge, guard), style);
        for [dx, dy] in [[-35., -23.], [-25., -31.], [-11., -37.]] {
            let center = [self.bridge + dx, Y + dy];
            p.circle(center, 3., Style::fill(edge()));
            p.circle(center, 1.5, Style::fill(well()));
        }
    }
    fn pickups(&self, p: &mut Painter) {
        let bass = self.model == 2;
        let key = if bass { "bass_pickup" } else { "pickup_select" };
        let sel = self.get(key) as usize;
        let coils: &[f32] = if bass {
            &[155., 64.]
        } else {
            &[160., 98., 42.]
        };
        for (i, &mm) in coils.iter().enumerate() {
            let on = if bass {
                sel == 1 || sel == 2 * i
            } else {
                sel.abs_diff(2 * i) <= 1
            };
            let double = !bass && i != 1 && self.get("pickup_type") > 0.;
            let w = if double { 19. } else { 10. };
            // Leave room for the last fret even with a wide neck humbucker.
            let x = if !bass && i == 0 {
                self.mm(mm).max(self.fret(24.) + 2. + w / 2.)
            } else {
                self.mm(mm)
            };
            frame(p, x - w / 2., Y - 26., w, 52., on);
            if double {
                p.line([x, Y - 25.], [x, Y + 25.], edge(), HAIR);
            }
            if on {
                p.rectangle(
                    [x - w / 2., Y - 26.],
                    [x + w / 2., Y + 26.],
                    radius::S,
                    Style::fill(ink().opacity(0.13)),
                );
            }
            let id = format!("coil{i}");
            p.target(
                &id,
                rect(x - w / 2., Y - 26., w, 52.),
                format!("{key}{}", 2 * i),
                Action::Select {
                    selector: "part".into(),
                    option: 5,
                },
            );
        }
        label(p, self.bridge - 46., 165., &self.choice(key), dim());
        label(
            p,
            self.bridge - 46.,
            183.,
            &if bass {
                self.choice("winding")
            } else {
                "part5".into()
            },
            edge(),
        );
        part(p, 5, rect(self.bridge - 111., 155., 130., 39.));
    }
    fn amplifier(&self, p: &mut Painter) {
        let on = self.get("amp_off") == 0.;
        let gain = self.get("gain");
        frame(p, 402., 38., 66., 40., on);
        label(
            p,
            435.,
            49.,
            &if on { self.choice("amp") } else { "off".into() },
            if on { ink() } else { dim() },
        );
        p.path(
            (0..49)
                .map(|i| {
                    let a = i as f32 / 48.;
                    [
                        411. + 48. * a,
                        65. - 8. * ((a * TAU * 2.).sin() * (0.5 + gain * 3.)).tanh(),
                    ]
                })
                .collect(),
            if on { ink() } else { edge() },
            1.4,
        );
        part(p, 6, rect(401., 37., 68., 42.));
        frame(p, 404., 84., 62., 64., false);
        let n = [1, 2, 4][self.get("cabinet") as usize];
        for i in 0..n {
            let x = if n == 1 {
                435.
            } else {
                421. + 28. * (i % 2) as f32
            };
            let y = if n == 4 {
                102. + 28. * (i / 2) as f32
            } else {
                116.
            };
            let r = if n == 1 { 24. } else { 12. };
            for radius in [r, r * 0.36] {
                p.circle([x, y], radius, Style::stroke(edge(), HAIR));
            }
        }
        label(p, 435., 159., &self.choice("cabinet"), dim());
        let x = 442. + self.get("mic_axis") * 16.;
        p.line([x, 170.], [x - 4., 182.], dim(), 4.);
        p.line([x - 4., 182.], [x - 4., 195.], edge(), HAIR);
        part(p, 7, rect(401., 82., 68., 110.));
    }
    fn bass(&self, p: &mut Painter) {
        let out = self.get("output") as usize;
        frame(p, 417., 44., 51., 36., out != 1);
        label(p, 442., 62., "di", dim());
        frame(p, 417., 88., 51., 65., out != 0);
        label(p, 442., 100., "amp", dim());
        p.circle([442., 128.], 17., Style::stroke(edge(), HAIR));
        label(p, 442., 170., &self.choice("output"), dim());
        part(p, 8, rect(414., 40., 57., 141.));
    }
}
