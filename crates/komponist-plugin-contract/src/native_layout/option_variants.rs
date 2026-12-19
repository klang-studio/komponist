//! Validation of a selector's option variants (#585): option names that follow the value of a
//! stepped parameter, one list of names per value.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use super::{LayoutError, MAX_SELECTION_OPTIONS, NativeLayout, Selector, array_of, check};
use crate::params::{ParamInfo, param_flags};

/// Whether a selector's `option_variants` object has the documented shape; it needs the
/// option-variants capability (`supported`).
pub(super) fn option_variants_object(variants: &Value, supported: bool) -> bool {
    supported
        && variants.is_object()
        && variants.get("param_id").is_some_and(Value::is_u64)
        && variants
            .get("variants")
            .is_some_and(|lists| array_of(lists, |labels| array_of(labels, Value::is_object)))
}

impl NativeLayout {
    /// The selector's option variants, if it has some: one name per option in every list.
    pub(super) fn validate_option_variants(
        &self,
        selector: &Selector,
        locales: &BTreeSet<String>,
    ) -> Result<(), LayoutError> {
        let Some(variants) = &selector.option_variants else {
            return Ok(());
        };
        check(
            (1..=MAX_SELECTION_OPTIONS).contains(&variants.variants.len())
                && variants
                    .variants
                    .iter()
                    .all(|labels| labels.len() == selector.options.len()),
            "option variants",
        )?;
        for labels in variants.variants.iter().flatten() {
            self.validate_labels(labels, locales, true)?;
        }
        Ok(())
    }
}

/// The parameter a selector's option variants follow (in `ids`, which holds every ID the cell
/// names): a stepped parameter with one list per value.
pub(super) fn validate_option_variant_params(
    selector: Option<&Selector>,
    ids: &BTreeMap<u32, &ParamInfo>,
) -> Result<(), LayoutError> {
    if let Some(variants) = selector.and_then(|selector| selector.option_variants.as_ref()) {
        let p = ids[&variants.param_id];
        check(
            p.flags & param_flags::STEPPED != 0
                && p.step_count as usize + 1 == variants.variants.len(),
            "option variants require one list per value of a stepped parameter",
        )?;
    }
    Ok(())
}
