//! Audio parity of a bundled CLAP effect with its built-in DSP: the same input through the CLAP
//! callbacks (parameters flushed through the CLAP params extension before activation, the tempo in
//! the transport of every block) and through the device's `Dsp` with the same parameter values.
//! Included with `#[path]` next to `layout_contract`.
//!
//! The CLAP side carries a continuous parameter as an `f32` normalized value; the reference gets the
//! plain value that a host can express that way, so the outputs agree to rounding. That pins the
//! routing of every parameter id to its wire, the value mapping, the tempo, the latency switch at
//! activation and the block handling.

use std::ffi::c_void;
use std::ptr;

use clap_sys::audio_buffer::clap_audio_buffer;
use clap_sys::events::{
    CLAP_CORE_EVENT_SPACE_ID, CLAP_EVENT_PARAM_VALUE, CLAP_EVENT_TRANSPORT,
    CLAP_TRANSPORT_HAS_TEMPO, CLAP_TRANSPORT_IS_PLAYING, clap_event_header, clap_event_param_value,
    clap_event_transport, clap_input_events,
};
use clap_sys::ext::params::{CLAP_EXT_PARAMS, clap_plugin_params};
use clap_sys::process::{CLAP_PROCESS_ERROR, clap_process};
use komponist_device_core::testing::{Stereo, features, silence};
use komponist_device_core::{Dsp, Spec};
use komponist_model::params::{ParamInfo, ParamKind};
use nice_plug::prelude::ClapPlugin;
use nice_plug::wrapper::clap::Wrapper;

use crate::layout_contract::Instance;

const RATE: f32 = 48_000.0;
const BLOCK: usize = 512;
const BLOCKS: usize = 64;
/// A tempo that is not the 120 BPM the devices start with, so a synced time has to follow it.
const BPM: f64 = 100.0;

/// The value a CLAP host sends for plain value `plain`: the wrapper publishes continuous
/// parameters as `[0, 1]` and stepped ones as their step index.
fn clap_value(info: &ParamInfo, plain: f64) -> f64 {
    match info.kind {
        ParamKind::Float { steps: 0, .. } => info.to_normalized(plain),
        ParamKind::Float {
            min, max, steps, ..
        } => ((plain - min) / ((max - min) / f64::from(steps))).round(),
        ParamKind::Int { min, .. } => plain - f64::from(min),
        ParamKind::Bool => f64::from(u8::from(plain >= 0.5)),
        ParamKind::Enum(_) => plain,
    }
}

/// The plain value the device receives when a host sends [`clap_value`]: continuous values pass
/// through an `f32`, the default stays exact.
fn received(info: &ParamInfo, plain: f64) -> f64 {
    let ParamKind::Float { steps: 0, .. } = info.kind else {
        return plain;
    };
    let normalized = f64::from(info.to_normalized(plain) as f32);
    if normalized == f64::from(info.default_normalized() as f32) {
        info.default
    } else {
        info.to_plain(normalized)
    }
}

unsafe extern "C" fn param_count(list: *const clap_input_events) -> u32 {
    // SAFETY: `ctx` points to the live vector of `flush`.
    let events = unsafe { &*(*list).ctx.cast::<Vec<clap_event_param_value>>() };
    events.len() as u32
}

unsafe extern "C" fn param_at(
    list: *const clap_input_events,
    index: u32,
) -> *const clap_event_header {
    // SAFETY: `ctx` points to the live vector of `flush`, and `index` is below its length.
    let events = unsafe { &*(*list).ctx.cast::<Vec<clap_event_param_value>>() };
    &events[index as usize].header
}

/// Sets every parameter of the inactive plugin to `values` (plain, by wire id) with one flush.
fn flush<P: ClapPlugin>(instance: &Instance, spec: &'static Spec, values: &[f64]) {
    let plugin = instance.0;
    let mut events: Vec<clap_event_param_value> = spec
        .params()
        .iter()
        .zip(values)
        .map(|(info, plain)| clap_event_param_value {
            header: clap_event_header {
                size: size_of::<clap_event_param_value>() as u32,
                time: 0,
                space_id: CLAP_CORE_EVENT_SPACE_ID,
                type_: CLAP_EVENT_PARAM_VALUE,
                flags: 0,
            },
            // SAFETY: The plugin is a live instance of `P`.
            param_id: unsafe { Wrapper::<P>::custom_extension_param_id(plugin, info.id.as_str()) }
                .unwrap_or_else(|| panic!("no CLAP parameter {}", info.id)),
            cookie: ptr::null_mut(),
            note_id: -1,
            port_index: -1,
            channel: -1,
            key: -1,
            value: clap_value(info, *plain),
        })
        .collect();
    let list = clap_input_events {
        ctx: (&mut events as *mut Vec<clap_event_param_value>).cast::<c_void>(),
        size: Some(param_count),
        get: Some(param_at),
    };
    // SAFETY: The plugin is initialized and inactive; the list and its events outlive the call.
    unsafe {
        let params = ((*plugin).get_extension.unwrap())(plugin, CLAP_EXT_PARAMS.as_ptr())
            .cast::<clap_plugin_params>();
        assert!(!params.is_null());
        ((*params).flush.unwrap())(plugin, &list, ptr::null());
    }
}

/// `input` through a fresh CLAP instance of `P` with `values`.
fn render_clap<P: ClapPlugin>(spec: &'static Spec, values: &[f64], input: &Stereo) -> Stereo {
    let instance = Instance::new::<P>();
    flush::<P>(&instance, spec, values);
    let plugin = instance.0;
    let mut out = silence(input[0].len());
    let transport = clap_event_transport {
        header: clap_event_header {
            size: size_of::<clap_event_transport>() as u32,
            time: 0,
            space_id: CLAP_CORE_EVENT_SPACE_ID,
            type_: CLAP_EVENT_TRANSPORT,
            flags: 0,
        },
        flags: CLAP_TRANSPORT_HAS_TEMPO | CLAP_TRANSPORT_IS_PLAYING,
        song_pos_beats: 0,
        song_pos_seconds: 0,
        tempo: BPM,
        tempo_inc: 0.0,
        loop_start_beats: 0,
        loop_end_beats: 0,
        loop_start_seconds: 0,
        loop_end_seconds: 0,
        bar_start: 0,
        bar_number: 0,
        tsig_num: 4,
        tsig_denom: 4,
    };
    // SAFETY: This test exclusively owns the initialized plugin and all event and audio buffers.
    // Each block provides two initialized, distinct channels for input and output.
    unsafe {
        assert!(((*plugin).activate.unwrap())(
            plugin,
            f64::from(RATE),
            1,
            BLOCK as u32
        ));
        assert!(((*plugin).start_processing.unwrap())(plugin));
        for (index, at) in (0..input[0].len()).step_by(BLOCK).enumerate() {
            let mut block_in = [0, 1].map(|c| input[c][at..at + BLOCK].to_vec());
            let mut block_out = [vec![0.0f32; BLOCK], vec![0.0f32; BLOCK]];
            let mut in_ptrs = block_in.each_mut().map(|s| s.as_mut_ptr());
            let mut out_ptrs = block_out.each_mut().map(|s| s.as_mut_ptr());
            let port = |channels: &mut [*mut f32; 2]| clap_audio_buffer {
                data32: channels.as_mut_ptr(),
                data64: ptr::null_mut(),
                channel_count: 2,
                latency: 0,
                constant_mask: 0,
            };
            let in_port = port(&mut in_ptrs);
            let mut out_port = port(&mut out_ptrs);
            let process = clap_process {
                steady_time: (index * BLOCK) as i64,
                frames_count: BLOCK as u32,
                transport: &transport,
                audio_inputs: &in_port,
                audio_outputs: &mut out_port,
                audio_inputs_count: 1,
                audio_outputs_count: 1,
                in_events: ptr::null(),
                out_events: ptr::null(),
            };
            assert_ne!(
                ((*plugin).process.unwrap())(plugin, &process),
                CLAP_PROCESS_ERROR
            );
            for c in 0..2 {
                out[c][at..at + BLOCK].copy_from_slice(&block_out[c]);
            }
        }
        ((*plugin).stop_processing.unwrap())(plugin);
        ((*plugin).deactivate.unwrap())(plugin);
    }
    out
}

/// `input` through the built-in DSP with the values a CLAP host can send for `values`.
fn render_dsp(
    spec: &'static Spec,
    dsp: fn() -> Box<dyn Dsp>,
    values: &[f64],
    input: &Stereo,
) -> Stereo {
    let mut d = dsp();
    for (wire, (info, plain)) in spec.params().iter().zip(values).enumerate() {
        d.set_param(wire, received(info, *plain));
    }
    d.activate(RATE);
    let mut out = silence(input[0].len());
    for at in (0..input[0].len()).step_by(BLOCK) {
        d.set_tempo(BPM);
        let [l, r] = &mut out;
        d.process(
            [&input[0][at..at + BLOCK], &input[1][at..at + BLOCK]],
            [&mut l[at..at + BLOCK], &mut r[at..at + BLOCK]],
        );
    }
    out
}

/// The defaults and every factory preset sound the same through the CLAP callbacks of `P` and
/// through `dsp`, to `1e-6`; every case is audible.
pub(crate) fn assert_audio_parity<P: ClapPlugin>(spec: &'static Spec, dsp: fn() -> Box<dyn Dsp>) {
    let mut input = features::effect_input(RATE);
    for channel in &mut input {
        channel.truncate(BLOCK * BLOCKS);
    }
    let cases = std::iter::once(("defaults", spec.defaults())).chain(
        spec.presets()
            .iter()
            .enumerate()
            .map(|(i, preset)| (preset.name, spec.preset_values(i).unwrap())),
    );
    for (name, values) in cases {
        let actual = render_clap::<P>(spec, &values, &input);
        let expected = render_dsp(spec, dsp, &values, &input);
        assert!(
            expected.iter().flatten().any(|s| s.abs() > 1e-3),
            "{name}: silent"
        );
        for (frame, (a, e)) in actual
            .iter()
            .flatten()
            .zip(expected.iter().flatten())
            .enumerate()
        {
            assert!(
                (a - e).abs() < 1e-6,
                "{} {name}, sample {frame}: CLAP {a}, DSP {e}",
                spec.catalog.id
            );
        }
    }
}
