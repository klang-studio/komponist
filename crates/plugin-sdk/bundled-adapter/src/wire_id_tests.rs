//! `Parameters::wire_id` rebuilds nice-plug's private parameter ID hash so a device's display
//! list can name its parameters (#585). This contract test runs an instrument through the real
//! nice-plug CLAP wrapper and checks every computed ID against the one the wrapper exports.

use std::ffi::{c_char, c_void};
use std::ptr;
use std::sync::Arc;

use komponist_device_core::{CatalogSpec, Dsp, Spec, SpecCache, no_presets};
use komponist_device_sdk::clap_abi::host::clap_host;
use komponist_device_sdk::clap_abi::version::CLAP_VERSION;
use komponist_model::DeviceRole;
use komponist_model::params::layout::DeviceLayout;
use komponist_model::params::{ParamInfo, ParamKind};
use nice_plug::prelude::ClapFeature;
use nice_plug::wrapper::clap::Wrapper;

use crate::{AudioDefinition, DeviceDefinition, Instrument, Parameters};

/// IDs of the shapes bundled devices use: short, long, with digits and underscores.
const IDS: [&str; 6] = [
    "model",
    "a",
    "fx5_pos",
    "mod4_amt",
    "op6_ratio",
    "upright_felt_spread",
];

static SPEC: Spec = Spec {
    catalog: CatalogSpec {
        id: "wire-id-probe",
        name: "Probe",
        name_in: |_| "Probe",
        description_in: None,
        role: DeviceRole::Instrument,
        features: &[],
        vendor: "komponist",
        sidechain: false,
    },
    params: |_| {
        IDS.iter()
            .map(|&id| ParamInfo::new(id, id, ParamKind::lin(0.0, 1.0), 0.5))
            .collect()
    },
    layout: |_| DeviceLayout::knob_grid([], 1),
    presets: no_presets,
    cache: SpecCache::new(),
};

struct Silent;

impl Dsp for Silent {
    fn activate(&mut self, _: f32) {}
    fn set_param(&mut self, _: usize, _: f64) {}
    fn process(&mut self, _: [&[f32]; 2], _: [&mut [f32]; 2]) {}
    fn reset(&mut self) {}
    fn is_instrument(&self) -> bool {
        true
    }
}

struct Probe;

impl DeviceDefinition for Probe {
    const SPEC: &'static Spec = &SPEC;
    const ID: &'static str = "org.klang-studio.komponist.wire-id-probe";
    const NAME: &'static str = "Probe";
    const VERSION: &'static str = "0.1.0";
    const FEATURES: &'static [ClapFeature] = &[ClapFeature::Instrument];
}

impl AudioDefinition for Probe {
    fn dsp() -> Box<dyn Dsp> {
        Box::new(Silent)
    }
}

unsafe extern "C" fn no_extension(_: *const clap_host, _: *const c_char) -> *const c_void {
    ptr::null()
}

unsafe extern "C" fn ignore(_: *const clap_host) {}

static HOST: clap_host = clap_host {
    clap_version: CLAP_VERSION,
    host_data: ptr::null_mut(),
    name: c"Wire ID test host".as_ptr(),
    vendor: c"klang-studio".as_ptr(),
    url: c"https://github.com/klang-studio/komponist".as_ptr(),
    version: c"1".as_ptr(),
    get_extension: Some(no_extension),
    request_restart: Some(ignore),
    request_process: Some(ignore),
    request_callback: Some(ignore),
};

#[test]
fn computed_parameter_ids_match_the_ones_the_wrapper_exports() {
    let params = Parameters::new(&SPEC, Probe::choice);
    // SAFETY: The static host outlives the instance; destroy consumes the transferred Arc.
    unsafe {
        let wrapper = Arc::into_raw(Wrapper::<Instrument<Probe>>::new(&HOST).unwrap());
        let plugin = (*wrapper).clap_plugin.as_ptr();
        assert!(((*plugin).init.unwrap())(plugin));
        for id in IDS {
            let exported = Wrapper::<Instrument<Probe>>::custom_extension_param_id(plugin, id);
            assert_eq!(params.wire_id(id), exported, "parameter {id}");
            assert!(exported.is_some(), "the wrapper exports {id}");
        }
        assert_eq!(params.wire_id("not-a-parameter"), None);
        ((*plugin).destroy.unwrap())(plugin);
    }
}
