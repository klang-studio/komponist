use komponist_device_sdk::display::{Display, DisplaySource};

use super::{SampleParameters, SampledDefinition};

impl<T: SampledDefinition> DisplaySource for SampleParameters<T> {
    fn revision(&self) -> u64 {
        self.params.revision()
    }

    fn paint(&self, display: &mut Display) {
        if let Some(paint) = T::DISPLAY {
            paint(&self.params, display);
        }
    }
}
