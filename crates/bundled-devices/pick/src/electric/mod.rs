//! Magnetic string sensing, amplifier and loudspeaker. The DI branch has
//! no insert latency. Delay it only when summing with the oversampled path.
mod amp;
mod cabinet;
mod filter;
mod oversample;
mod pickup;
use crate::{
    device::{Params, Wire as W},
    string::StringVoice,
};
use amp::{Amp, AmpKind};
use cabinet::{CabKind, Cabinet};
use pickup::Pickup;

pub struct Chain {
    pickup: Pickup,
    amp: Amp,
    cab: Cabinet,
    bass: bool,
    history: [f32; oversample::DELAY],
    index: usize,
}
impl Chain {
    fn amp(p: &Params, bass: bool) -> Amp {
        let kind = if bass {
            AmpKind::Bass
        } else {
            [AmpKind::Clean, AmpKind::Crunch, AmpKind::Lead][p[W::Amp] as usize]
        };
        Amp::new(
            kind,
            if bass { p[W::Drive] } else { p[W::Gain] },
            p[W::Bass],
            p[W::Mid],
            p[W::Treble],
        )
    }
    fn cabinet(p: &Params, bass: bool) -> Cabinet {
        let kind = if bass {
            CabKind::BassFourTen
        } else {
            [CabKind::OneTwelve, CabKind::TwoTwelve, CabKind::FourTwelve][p[W::Cabinet] as usize]
        };
        Cabinet::new(kind, p[W::MicAxis])
    }
    pub fn new(p: &Params, bass: bool) -> Self {
        Self {
            bass,
            pickup: Pickup::new(p, bass),
            amp: Self::amp(p, bass),
            cab: Self::cabinet(p, bass),
            history: [0.; oversample::DELAY],
            index: 0,
        }
    }
    pub fn configure(&mut self, p: &Params, w: W) {
        match w {
            W::Tone | W::PickupSelect | W::BassPickup | W::PickupType => {
                self.pickup.configure(p, self.bass)
            }
            W::Amp | W::Gain | W::Bass | W::Mid | W::Treble | W::Drive => {
                self.amp.update(Self::amp(p, self.bass))
            }
            W::Cabinet | W::MicAxis => self.cab.update(Self::cabinet(p, self.bass)),
            _ => (),
        }
    }
    pub fn tick(&mut self, strings: &[StringVoice], p: &Params) -> f32 {
        let di = self.pickup.read(strings);
        // Match the acoustic engine's output calibration before master volume.
        if !self.bass {
            if p[W::AmpOff] > 0. {
                return di * 0.085;
            }
            let gain = [0.024, 0.007, 0.006][p[W::Amp] as usize];
            return self.cab.tick(self.amp.tick(di)) * gain;
        }
        let aligned = std::mem::replace(&mut self.history[self.index], di);
        self.index = (self.index + 1) % self.history.len();
        if p[W::Output] == 0. {
            return di * 0.068;
        }
        let amp = self.cab.tick(self.amp.tick(di));
        if p[W::Output] == 2. {
            0.034 * (aligned + amp)
        } else {
            0.068 * amp
        }
    }
}
