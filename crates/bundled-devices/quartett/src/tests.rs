use super::*;
use assert_no_alloc::{AllocDisabler, assert_no_alloc};

#[global_allocator]
static ALLOCATOR: AllocDisabler = AllocDisabler;

#[test]
fn all_instruments_render_without_heap_activity() {
    for (model, key) in [
        (Model::Violin, 69),
        (Model::Viola, 62),
        (Model::Cello, 50),
        (Model::Bass, 38),
    ] {
        for art in Articulation::SWITCHES {
            let mut voice = Quartett::new(model, art, StringType::Synthetic, false);
            let mut buffer = [[0.; 2]; 128];
            let mut peak = 0_f32;
            assert_no_alloc(|| {
                voice.controller(11, 92);
                voice.note_on(key, 94);
                for i in 0..180 {
                    match i {
                        60 => voice.expression(32, 0.25),
                        80 => voice.controller(64, 127),
                        90 => voice.note_off(key),
                        100 => voice.note_on(key + 2, 30),
                        110 => voice.controller(64, 0),
                        130 => voice.controller(123, 0),
                        _ => {}
                    }
                    voice.process(&mut buffer);
                    for &value in buffer.iter().flatten() {
                        assert!(value.is_finite());
                        peak = peak.max(value.abs());
                    }
                }
            });
            assert!(peak > 1e-6, "{model:?} {art:?}");
        }
    }
}

#[test]
fn block_boundaries_do_not_change_a_chord() {
    let render = |size| {
        let mut voice = Quartett::new(Model::Cello, Articulation::Arco, StringType::Gut, false);
        let mut output = vec![[0.; 2]; 12000];
        assert_no_alloc(|| {
            for key in [36, 43, 50, 57] {
                voice.note_on(key, 80);
                voice.process(&mut []);
            }
            for block in output.chunks_mut(size) {
                voice.process(block);
            }
        });
        output
    };
    let expected = render(256);
    assert!(expected.iter().flatten().any(|v| v.abs() > 1e-6));
    assert_eq!(expected, render(73));
}

#[test]
fn last_dynamics_controller_wins() {
    let render = |first, second| {
        let mut voice = Quartett::new(Model::Violin, Articulation::Arco, StringType::Steel, false);
        let mut output = vec![[0.; 2]; 8000];
        voice.controller(first, 20);
        voice.controller(second, 100);
        voice.note_on(71, 82);
        voice.process(&mut output);
        output
    };
    assert_eq!(render(1, 11), render(11, 1));
}

#[test]
fn reset_replays_the_same_attack_and_silences_all_sound_immediately() {
    for model in [Model::Violin, Model::Bass] {
        let mut q = Quartett::new(model, Articulation::Arco, StringType::Steel, true);
        let mut first = vec![[0.; 2]; 6001];
        let mut next = first.clone();
        assert_no_alloc(|| {
            q.note_on(57, 95);
            q.process(&mut first);
            q.expression(90, -12.);
            q.controller(64, 127);
            q.controller(11, 45);
            q.note_off(57);
            q.process(&mut next);
            q.controller(120, 0);
            q.process(&mut next);
            assert!(next.iter().flatten().all(|&x| x == 0.));
            q.note_on(59, 90);
            q.reset();
            q.note_on(57, 95);
            q.process(&mut next);
        });
        assert!(first.iter().flatten().any(|x| x.abs() > 1e-5));
        assert_eq!(first, next);
    }
}

#[test]
fn pitch_limits_remain_finite_at_both_ends_of_each_instrument() {
    for model in [Model::Violin, Model::Viola, Model::Cello, Model::Bass] {
        let mut q = Quartett::new(model, Articulation::Arco, StringType::Synthetic, false);
        let mut frames = vec![[0.; 2]; 8000];
        let m = instruments::model(model);
        assert_no_alloc(|| {
            for key in [m.lo, m.hi] {
                q.note_on(key, 127);
                for bend in [-f32::MAX, f32::MAX, f32::NAN] {
                    q.expression(255, bend);
                    q.process(&mut frames);
                    assert!(frames.iter().flatten().all(|v| v.is_finite()));
                }
                q.note_off(key);
            }
        });
    }
}
