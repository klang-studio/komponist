use crate::{Controls, device::Wire::*};
use std::f32::consts::TAU;
pub fn attack(p: &Controls, t: f32, v: f32) -> f32 {
    (t / (0.060 - 0.045 * p[Tongue] * (0.5 + 0.5 * v))).min(1.)
}
pub fn flutter(p: &Controls, t: f32) -> f32 {
    1. - 0.45 * p[Flutter] * (1. + (17. * TAU * t).sin())
}
pub fn growl(depth: f32, t: f32) -> f32 {
    depth * (TAU * 88. * t + 0.12 * (23. * t).sin()).sin()
}
