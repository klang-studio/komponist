//! The bundled devices as komponist hosts them (D11): the verified CLAP bundles of the headless
//! fixture inventory (`scripts/build-test-plugins.sh`), loaded in-process by the session's
//! `PluginHost`, so engine tests run the real Arpeggiator, Tonleiter, Hexa, Delay, Hall, EQ,
//! Presse and Limiter instead of test processors (#406).
//!
//! Parameter values are given in the device's plain units by author id (`("mix", 0.5)`) and
//! converted to the CLAP values the host sends with the device's published parameter display:
//! continuous parameters are normalized, stepped ones are step indices, switches and choices
//! their plain value.

use std::collections::HashMap;

use komponist_model::params::{Scale, to_normalized};
use komponist_model::{Device, DeviceId};
use komponist_plugin_manager::bundled_initial_state::InitialDevice;
use komponist_plugin_manager::{DeviceStatus, ProcessorSetup};
use komponist_processor::Processor;
use komponist_session::device_host::{
    DevicePresentationHost, PluginCatalogHost, PluginHost, PluginWindowHost, ProcessorHost,
};
use komponist_testkit::{PATIENCE, POLL, wait_until};

/// The CLAP id of a bundled device's slug (`arpeggiator`, `hall`, …).
fn clap_id(slug: &str) -> String {
    format!("org.klang-studio.komponist.{slug}")
}

/// A control of a bundled device: its CLAP parameter and how a plain value maps onto it.
#[derive(Debug, Clone, Copy)]
struct Control {
    id: u32,
    /// Range, scale and step count of a numeric parameter; `None` for a switch or a choice,
    /// whose CLAP value is the plain value.
    display: Option<(f64, f64, Scale, Option<u32>)>,
}

impl Control {
    fn value(self, plain: f64) -> f64 {
        match self.display {
            None => plain,
            Some((min, max, _, Some(steps))) => {
                ((plain - min) / (max - min) * f64::from(steps)).round()
            }
            Some((min, max, scale, None)) => to_normalized(scale, min, max, plain),
        }
    }
}

/// The fixture host and the controls of the bundles used so far.
pub struct Bundled {
    pub host: PluginHost,
    setup: ProcessorSetup,
    controls: HashMap<&'static str, HashMap<String, Control>>,
    /// Device ids of the instances that read a bundle's controls.
    next_probe: u64,
}

impl Bundled {
    /// The fixture host for engines at `sample_rate` and `max_block`; `None`, with a note, when
    /// the fixture inventory has not been built (`KOMPONIST_REQUIRE_FIXTURES=1` makes that fail
    /// inside the host instead).
    pub fn open(sample_rate: f32, max_block: usize) -> Option<Bundled> {
        let host = PluginHost::headless_fixture();
        if host.catalog().entries().is_empty() {
            eprintln!(
                "skipping: build the verified CLAP fixtures with scripts/build-test-plugins.sh"
            );
            return None;
        }
        Some(Bundled {
            host,
            setup: ProcessorSetup {
                sample_rate,
                max_block,
            },
            controls: HashMap::new(),
            next_probe: 9_000_000,
        })
    }

    /// The controls of `slug`, read once from a default instance's native layout.
    fn controls(&mut self, slug: &'static str) -> &HashMap<String, Control> {
        if !self.controls.contains_key(slug) {
            let id = DeviceId(self.next_probe);
            self.next_probe += 1;
            let processor = self.create(id, slug);
            self.wait_ready(&[id]);
            let layout = self.host.native_layout(id).expect("a native layout");
            let controls = layout
                .author_ids()
                .expect("author ids")
                .iter()
                .map(|(author, &id)| {
                    let display = layout.parameter_display(id).map(|display| {
                        let (min, max) = display.range();
                        (min, max, display.scale.model_scale(), display.steps)
                    });
                    (author.clone(), Control { id, display })
                })
                .collect();
            self.controls.insert(slug, controls);
            drop(processor);
            self.release(id);
        }
        &self.controls[slug]
    }

    /// The CLAP parameter id of `slug`'s control `key` and the CLAP value of plain `value`, for
    /// `Command::SetParam`.
    pub fn param(&mut self, slug: &'static str, key: &str, value: f64) -> (u32, f64) {
        let control = *self
            .controls(slug)
            .get(key)
            .unwrap_or_else(|| panic!("{slug} has no control {key}"));
        (control.id, control.value(value))
    }

    /// The reference, role and state of a new device of bundle `slug` with factory `preset` and
    /// then the plain `values` by author id, as the app prepares one.
    pub fn initial(
        &mut self,
        slug: &'static str,
        preset: Option<&str>,
        values: &[(&str, f64)],
    ) -> InitialDevice {
        let edits: Vec<(&str, f64)> = values
            .iter()
            .map(|&(key, plain)| (key, self.param(slug, key, plain).1))
            .collect();
        self.prepare(slug, preset, &edits)
    }

    fn prepare(&self, slug: &str, preset: Option<&str>, edits: &[(&str, f64)]) -> InitialDevice {
        self.host
            .manager()
            .prepare_bundled_device(&clap_id(slug), preset, edits, &[])
            .unwrap_or_else(|error| panic!("{slug}: {error}"))
    }

    /// [`Bundled::initial`] as device `id` and its processor, activated for the setup. Insert the
    /// processor, then [`Bundled::wait_ready`].
    pub fn device(
        &mut self,
        id: DeviceId,
        slug: &'static str,
        preset: Option<&str>,
        values: &[(&str, f64)],
    ) -> (Device, Box<dyn Processor>) {
        let device = self.initial(slug, preset, values).into_device(id);
        let processor = self.processor(&device);
        (device, processor)
    }

    fn create(&mut self, id: DeviceId, slug: &str) -> Box<dyn Processor> {
        let device = self.prepare(slug, None, &[]).into_device(id);
        self.processor(&device)
    }

    /// The processor of `device` (also a project's), activated for the setup.
    pub fn processor(&mut self, device: &Device) -> Box<dyn Processor> {
        self.host
            .create_processor(device, self.setup)
            .unwrap_or_else(|| panic!("{}: no processor", device.plugin.id))
    }

    /// Polls the host until every device of `ids` runs in-process from its verified bundle.
    pub fn wait_ready(&mut self, ids: &[DeviceId]) {
        let host = &mut self.host;
        wait_until("the bundled devices running", PATIENCE, POLL, || {
            host.poll();
            ids.iter()
                .all(|&id| host.status(id) == DeviceStatus::Ok && host.native_layout(id).is_some())
        });
        for &id in ids {
            assert!(host.bridge_pid(id).is_none(), "{id:?} runs in-process");
            assert!(host.verified_bundle(id).is_some(), "{id:?} is verified");
        }
    }

    /// Tells the host that `id` left the program, as the app does when it removes a device.
    pub fn release(&mut self, id: DeviceId) {
        self.host.release(id);
        self.host.poll();
    }
}
