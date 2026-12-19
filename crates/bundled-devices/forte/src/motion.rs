//! The pose of Forte's drawings, followed on the audio thread (#585): how far the hammer is
//! thrown, the damper lifted, the tine bent, the key pressed and each speaker driven. The
//! `action` signal tap publishes it every block as live values, and the canvas, drawn once per
//! parameter change in the CLAP crate, moves with them. Every channel rests at 0, so a canvas
//! whose animation the user switched off shows the action at rest.

use std::f32::consts::TAU;

/// The size of a live-values frame (the signal-tap extension's `LIVE_VALUES_FRAME`).
pub const FRAME: usize = 16;

/// The live channels of the `action` tap, in frame order.
pub const CHANNELS: [&str; 14] = [
    "lift", "damper", "flex", "glow", "key", "hammer", "letoff", "off", "swing", "bass", "level-l",
    "level-r", "phase", "energy",
];

/// Channel indices into a frame.
pub mod channel {
    pub const LIFT: usize = 0;
    pub const DAMPER: usize = 1;
    pub const FLEX: usize = 2;
    pub const GLOW: usize = 3;
    pub const KEY: usize = 4;
    pub const HAMMER: usize = 5;
    pub const LETOFF: usize = 6;
    pub const OFF: usize = 7;
    pub const SWING: usize = 8;
    pub const BASS: usize = 9;
    pub const LEVEL_LEFT: usize = 10;
    pub const LEVEL_RIGHT: usize = 11;
    pub const PHASE: usize = 12;
    pub const ENERGY: usize = 13;
}

/// Timing of the electric action (Forte mechanism proposal).
pub mod electric {
    /// Seconds from the strike until the hammer tip meets the tine or reed.
    pub const CONTACT: f32 = 0.056;
    /// Exponent of the throw and rate of the fall back afterwards (1/s).
    pub const THROW: f32 = 1.7;
    pub const FALL: f32 = 23.0;
    /// Seconds the damper takes to open and to close.
    pub const OPEN: f32 = 0.045;
    pub const CLOSE: f32 = 0.078;
    /// Angular frequency (rad/s) of the drawn tine and reed swing.
    pub const TINE_SWING: f32 = 37.0;
    pub const REED_SWING: f32 = 49.0;
}

/// The Upright side section (corrected side view in the Forte Upright hammer review, internal
/// notes): hammer angles in degrees, positive towards the strings.
pub mod upright {
    /// On the rail, at the strings and caught by the backcheck.
    pub const REST: f32 = -23.0;
    pub const STRIKE: f32 = 0.0;
    pub const CHECK: f32 = -10.0;
    /// Seconds from the key's first movement to the hammer meeting the strings.
    pub const STRIKE_TIME: f32 = 0.105;
    /// Seconds after the strike at which the jack lets off.
    pub const LETOFF: f32 = 0.09;
    /// Seconds the key takes to go down and to come back up, the backcheck to catch, and the
    /// pedal to lift the dampers.
    pub const KEY_DOWN: f32 = 0.06;
    pub const KEY_UP: f32 = 0.08;
    pub const CATCH: f32 = 0.04;
    pub const PEDAL: f32 = 0.05;
    /// Rate (1/s) at which the rebounding hammer settles and angular frequency of the string.
    pub const SETTLE: f32 = 0.025;
    pub const STRING_SWING: f32 = 38.0;
}

/// The tremolo phase the amplifier shows while nothing sounds.
pub const REST_PHASE: f32 = 0.09;
/// How long after a strike the drawing still counts as sounding.
pub const SOUNDING: f32 = 0.3;
/// Age of an action that has not been struck (seconds).
const IDLE: f32 = 10.0;

/// The patch values the pose depends on.
#[derive(Clone, Copy, Debug, Default)]
pub struct Patch {
    /// 0 Tine, 1 Reed, 2 Upright.
    pub model: u8,
    pub dynamics: f32,
    pub curve: f32,
    pub decay: f32,
    pub depth: f32,
    pub stereo: f32,
    /// Output level in dB.
    pub volume: f32,
}

/// What the instrument did in the block.
#[derive(Clone, Copy, Debug, Default)]
pub struct Block {
    /// Seconds the block lasted.
    pub seconds: f32,
    /// Counts the struck notes.
    pub serial: u64,
    /// Velocity of the last strike, 0…1.
    pub velocity: f32,
    /// A string or tine sounds undamped.
    pub open: bool,
    /// A key is held down.
    pub held: bool,
    /// A sustain pedal is down.
    pub pedal: bool,
    /// The output's decaying peak, 0…1.
    pub energy: f32,
    /// The tremolo phase, 0…1.
    pub phase: f32,
    /// The last struck MIDI key.
    pub key: u8,
}

/// Same velocity mapping as Forte's voice model.
pub fn response_level(velocity: f32, dynamics: f32, curve: f32) -> f32 {
    let shaped = velocity.powf((2.0 * curve - 1.0).exp2());
    (0.65 + (shaped - 0.65) * 2.0 * dynamics).clamp(0.01, 1.0)
}

/// Relative decay time of the voice model.
pub fn decay_time(decay: f32) -> f32 {
    (3.0 * (decay - 0.5)).exp2()
}

fn smooth(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// Moves `value` towards `on` (1) or off (0) over `seconds`, linearly.
fn ramp(value: &mut f32, on: bool, seconds: f32, dt: f32) {
    let step = dt / seconds.max(f32::EPSILON);
    *value = if on {
        (*value + step).min(1.0)
    } else {
        (*value - step).max(0.0)
    };
}

/// The level a speaker shows at the tremolo phase `phase` with the output `energy`.
pub fn speaker_level(patch: &Patch, phase: f32, offset: f32, energy: f32) -> f32 {
    let gain = 10_f32.powf((patch.volume + 6.0) / 20.0);
    let tremolo = 1.0 - patch.depth * 0.5 * (1.0 - ((phase + offset) * TAU).sin());
    (gain * tremolo * (0.48 + 0.52 * energy)).min(1.0)
}

/// The right speaker's phase offset.
pub fn stereo_offset(patch: &Patch) -> f32 {
    patch.stereo * 0.5
}

/// The followed pose. RT-safe: no allocation.
#[derive(Clone, Copy, Debug)]
pub struct Motion {
    serial: u64,
    /// Seconds since the last strike.
    age: f32,
    damper: f32,
    down: f32,
    caught: f32,
    pedal: f32,
    /// The last block's inputs, which the frame reads.
    block: Block,
}

impl Default for Motion {
    fn default() -> Self {
        Self {
            serial: 0,
            age: IDLE,
            damper: 0.0,
            down: 0.0,
            caught: 0.0,
            pedal: 0.0,
            block: Block::default(),
        }
    }
}

impl Motion {
    /// Advances by one block and returns the frame of [`CHANNELS`].
    pub fn step(&mut self, patch: &Patch, block: &Block) -> [f32; CHANNELS.len()] {
        self.advance(block);
        self.frame(patch)
    }

    /// Advances the state by one block: what must follow every block, watched or not, so a
    /// canvas that comes back sees the action as it is now. Cheap: a few ramps.
    pub fn advance(&mut self, block: &Block) {
        let dt = block.seconds;
        self.age = (self.age + dt).min(IDLE);
        if block.serial != self.serial {
            self.serial = block.serial;
            if block.velocity > 0.0 && (block.open || block.energy > 0.0) {
                self.age = 0.0;
            }
        }
        let ramp_time = |on: bool, rise: f32, fall: f32| if on { rise } else { fall };
        ramp(
            &mut self.damper,
            block.open,
            ramp_time(block.open, electric::OPEN, electric::CLOSE),
            dt,
        );
        let pressed = block.held || self.age < upright::STRIKE_TIME;
        ramp(
            &mut self.down,
            pressed,
            ramp_time(pressed, upright::KEY_DOWN, upright::KEY_UP),
            dt,
        );
        ramp(&mut self.caught, block.held, upright::CATCH, dt);
        ramp(&mut self.pedal, block.pedal, upright::PEDAL, dt);
        self.block = *block;
    }

    /// The frame of [`CHANNELS`] for the state [`Self::advance`] reached: only for a watcher.
    pub fn frame(&self, patch: &Patch) -> [f32; CHANNELS.len()] {
        use channel::*;
        let block = &self.block;
        let age = self.age;
        let mut frame = [0.0; CHANNELS.len()];
        let sounding = block.energy > 0.0 || age < SOUNDING;

        // Electric action.
        let contact = (age - electric::CONTACT).max(0.0);
        frame[LIFT] = if age < electric::CONTACT {
            (age / electric::CONTACT).powf(electric::THROW)
        } else {
            (-electric::FALL * contact).exp()
        };
        frame[DAMPER] = self.damper;
        let glow = if sounding {
            let speed = response_level(block.velocity, patch.dynamics, patch.curve);
            let transient = if block.open {
                speed * (-3.0 * contact / decay_time(patch.decay)).exp()
            } else {
                0.0
            };
            block.energy.max(transient)
        } else {
            0.0
        };
        frame[GLOW] = glow;
        let swing = if patch.model == 1 {
            electric::REED_SWING
        } else {
            electric::TINE_SWING
        };
        frame[FLEX] = glow * (contact * swing).sin();

        // Upright action.
        let key = smooth(self.down);
        frame[KEY] = key;
        let rest = upright::REST + (upright::CHECK - upright::REST) * self.caught;
        let hammer = if age < upright::STRIKE_TIME {
            upright::REST + (upright::STRIKE - upright::REST) * (age / upright::STRIKE_TIME).powi(2)
        } else {
            rest + (upright::STRIKE - rest)
                * (-(age - upright::STRIKE_TIME) / upright::SETTLE).exp()
        };
        frame[HAMMER] = hammer - upright::REST;
        frame[LETOFF] = f32::from(u8::from(age > upright::LETOFF && key > 0.5));
        frame[OFF] = self.pedal.max(((key - 0.45) / 0.4).clamp(0.0, 1.0));
        frame[SWING] = (upright::STRING_SWING * age).sin() * block.energy;
        frame[BASS] = match block.key {
            ..33 => 2.0,
            33..48 => 1.0,
            _ => 0.0,
        };

        // Amplifier: the speakers relative to their resting level.
        let phase = if sounding { block.phase } else { REST_PHASE };
        for (index, offset) in [(LEVEL_LEFT, 0.0), (LEVEL_RIGHT, stereo_offset(patch))] {
            frame[index] = speaker_level(patch, phase, offset, block.energy)
                - speaker_level(patch, REST_PHASE, offset, 0.0);
        }
        frame[PHASE] = (phase - REST_PHASE).rem_euclid(1.0);
        frame[ENERGY] = block.energy;
        frame
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn response_matches_the_neutral_patch_and_velocity_limits() {
        for v in [0.2, 0.5, 0.85] {
            assert!((response_level(v, 0.5, 0.5) - v).abs() < 1e-6);
            assert_eq!(response_level(v, 0.0, 0.9), 0.65);
            assert!(response_level(v, 0.5, 0.0) > response_level(v, 0.5, 1.0));
        }
        assert_eq!(response_level(0.0, 1.0, 0.5), 0.01);
        assert_eq!(response_level(1.0, 1.0, 0.5), 1.0);
        assert_eq!(decay_time(0.5), 1.0);
        assert!((decay_time(1.0) / decay_time(0.0) - 8.0).abs() < 1e-5);
    }

    #[test]
    fn an_idle_action_rests_at_zero_and_a_strike_throws_the_hammers() {
        let patch = Patch {
            dynamics: 0.5,
            curve: 0.5,
            decay: 0.5,
            volume: -6.0,
            ..Patch::default()
        };
        let mut motion = Motion::default();
        let block = Block {
            seconds: 0.005,
            key: 60,
            ..Block::default()
        };
        let rest = motion.step(&patch, &block);
        assert!(rest.iter().all(|v| v.abs() < 1e-4), "{rest:?}");
        let struck = Block {
            serial: 1,
            velocity: 0.8,
            open: true,
            held: true,
            energy: 0.6,
            ..block
        };
        // The strike starts the clock; at contact the electric hammer is fully thrown.
        let mut frame = motion.step(&patch, &struck);
        assert_eq!(frame[channel::LIFT], 0.0);
        for _ in 0..11 {
            frame = motion.step(&patch, &struck);
        }
        assert!((frame[channel::LIFT] - 1.0).abs() < 0.05, "{frame:?}");
        assert!(frame[channel::DAMPER] > 0.99);
        assert!(frame[channel::KEY] > 0.8);
        // The Upright hammer reaches the strings and is caught by the backcheck.
        for _ in 0..10 {
            frame = motion.step(&patch, &struck);
        }
        assert!(frame[channel::HAMMER] > 20.0, "{frame:?}");
        assert_eq!(frame[channel::LETOFF], 1.0);
        for _ in 0..200 {
            frame = motion.step(&patch, &struck);
        }
        let caught = upright::CHECK - upright::REST;
        assert!((frame[channel::HAMMER] - caught).abs() < 0.5, "{frame:?}");
        assert!(frame[channel::LIFT] < 1e-3);
        let low = Block { key: 30, ..struck };
        assert_eq!(motion.step(&patch, &low)[channel::BASS], 2.0);
    }
}
