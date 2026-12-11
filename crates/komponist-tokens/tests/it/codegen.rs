//! Tests of the build-time generator (`build/codegen.rs`): the real token file generates, and a
//! token the generator does not know fails instead of being dropped.

#[allow(dead_code)]
#[path = "../../build/codegen.rs"]
mod generator;

use serde_json::{Value, json};

fn tokens() -> Value {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../design/tokens.json");
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

/// Applies `edit` to the real tokens and returns the generator's error.
fn error_after(edit: impl FnOnce(&mut Value)) -> String {
    let mut t = tokens();
    edit(&mut t);
    generator::generate(&t).expect_err("generator accepted a broken token file")
}

#[test]
fn real_tokens_generate() {
    let generated = generator::generate(&tokens()).unwrap();
    assert_eq!(generated.icon_size, 16.0);
    let names: Vec<_> = generated.files.keys().copied().collect();
    assert_eq!(
        names,
        [
            "color.rs",
            "focus.rs",
            "font.rs",
            "line.rs",
            "radius.rs",
            "select.rs",
            "shadow.rs",
            "size.rs",
            "space.rs",
            "track.rs",
            "typography.rs"
        ]
    );
}

#[test]
fn secondary_text_contrasts_with_the_panel_surface() {
    use komponist_tokens::color::{SURFACE_1, TEXT_3};

    let luminance = |gray: u8| ((f64::from(gray) / 255.0 + 0.055) / 1.055).powf(2.4);
    let [panel, panel_green, panel_blue, 255] = SURFACE_1 else {
        panic!("expected an opaque panel token");
    };
    let [text, text_green, text_blue, 255] = TEXT_3 else {
        panic!("expected an opaque text token");
    };
    assert_eq!([panel_green, panel_blue], [panel; 2]);
    assert_eq!([text_green, text_blue], [text; 2]);
    let contrast = (luminance(text) + 0.05) / (luminance(panel) + 0.05);
    assert!(
        contrast >= 4.5,
        "expected at least 4.5:1, got {contrast:.2}:1"
    );
}

#[test]
fn unknown_group_fails() {
    let e = error_after(|t| t["opacity"] = json!({ "disabled": 0.4 }));
    assert!(e.contains("unknown token group `opacity`"), "{e}");
}

#[test]
fn missing_group_fails() {
    let e = error_after(|t| {
        t.as_object_mut().unwrap().remove("radius");
    });
    assert!(e.contains("`radius` is missing"), "{e}");
}

#[test]
fn unknown_size_value_fails() {
    let e = error_after(|t| t["size"]["panel-header"] = json!("28pt"));
    assert!(e.contains("size.panel-header"), "{e}");
    let e = error_after(|t| t["size"]["toggle"] = json!([18, 16, 2]));
    assert!(e.contains("size.toggle"), "{e}");
    let e = error_after(|t| t["size"]["dock"]["max"] = json!("70%"));
    assert!(e.contains("size.dock.max"), "{e}");
}

#[test]
fn bad_colour_fails() {
    let e = error_after(|t| t["color"]["text"]["1"] = json!("rgb(1,2,3)"));
    assert!(e.contains("color.text.1"), "{e}");
    let e = error_after(|t| t["color"]["surface"]["0"] = json!("#11121"));
    assert!(e.contains("color.surface.0"), "{e}");
}

#[test]
fn unknown_colour_reference_fails() {
    let e = error_after(|t| t["type"]["small"]["color"] = json!("text.9"));
    assert!(e.contains("unknown colour token `text.9`"), "{e}");
    let e = error_after(|t| t["focus"]["outline"] = json!("1px accnt"));
    assert!(e.contains("accnt"), "{e}");
}

#[test]
fn unknown_type_field_fails() {
    let e = error_after(|t| t["type"]["ui"]["italic"] = json!(true));
    assert!(e.contains("unknown key `type.ui.italic`"), "{e}");
    let e = error_after(|t| t["type"]["ui"]["family"] = json!("serif"));
    assert!(e.contains("unknown family `serif`"), "{e}");
    let e = error_after(|t| t["type"]["label"]["case"] = json!("lower"));
    assert!(e.contains("unknown case"), "{e}");
}

#[test]
fn unknown_or_changed_formula_fails() {
    let e = error_after(|t| t["track"]["$formula"]["key"] = json!("oklch(0.82 0.1 h)"));
    assert!(e.contains("unknown formula `track.$formula.key`"), "{e}");
    let e = error_after(|t| t["track"]["$formula"]["base"] = json!("oklch(0.70 0.12 h / 0.5)"));
    assert!(e.contains("track.$formula.base"), "{e}");
    let e = error_after(|t| {
        t["track"]["$formula"]
            .as_object_mut()
            .unwrap()
            .remove("note-hover");
    });
    assert!(e.contains("note-hover` is missing"), "{e}");
}

#[test]
fn komponist_additions_generate() {
    let generated = generator::generate(&tokens()).unwrap();
    let track = &generated.files["track.rs"];
    for line in [
        "pub const KEY_PLAYING: LightnessChroma = LightnessChroma { l: 0.82, c: 0.1 };",
        "pub const NOTE_MUTED: LightnessChroma = LightnessChroma { l: 0.55, c: 0.08 };",
        "pub const CLIP_HANDLE: LightnessChroma = LightnessChroma { l: 0.4, c: 0.07 };",
    ] {
        assert!(track.contains(line), "{line} missing in {track}");
    }
    let color = &generated.files["color.rs"];
    for line in [
        "pub const LINE_0: Srgba = [0x26, 0x26, 0x26, 0xff];",
        "pub const LINE: [Srgba; 3] = [LINE_0, LINE_1, LINE_2];",
        "pub const STATE_RECORD_INK: Srgba = [0xf2, 0xa6, 0xa8, 0xff];",
        "pub const CANVAS_LANE_SELECTED: Srgba = [0x22, 0x22, 0x22, 0xff];",
        "pub const CANVAS_BLACK_KEY_ROW: Srgba = [0x1b, 0x1b, 0x1b, 0xff];",
        // rgba(18,18,18,0.6): alpha 0.6 × 255 = 153.
        "pub const CANVAS_OUTSIDE_CLIP: Srgba = [0x12, 0x12, 0x12, 0x99];",
        // rgba(47,140,245,0.10): alpha 0.10 × 255 = 25.5 → 26.
        "pub const CANVAS_BOX_SELECT: Srgba = [0x2f, 0x8c, 0xf5, 0x1a];",
        // rgba(245,245,245,0.16): alpha 0.16 × 255 = 40.8 → 41.
        "pub const CANVAS_CLIP_EDGE_SELECTED: Srgba = [0xf5, 0xf5, 0xf5, 0x29];",
        "pub const CANVAS_STEP_GROUP_ALT: Srgba = [0x23, 0x23, 0x23, 0xff];",
        "pub const CANVAS_STRIP_SELECTED: Srgba = [0x1f, 0x1f, 0x1f, 0xff];",
        "pub const STATE_ERROR_SURFACE: Srgba = [0x2c, 0x1c, 0x1e, 0xff];",
        // rgba(8,9,10,0.62): alpha 0.62 × 255 = 158.1 → 158.
        "pub const OVERLAY_SCRIM: Srgba = [0x08, 0x09, 0x0a, 0x9e];",
    ] {
        assert!(color.contains(line), "{line} missing in {color}");
    }
}

#[test]
fn komponist_formulas_are_required() {
    for key in [
        "key-playing",
        "note-muted",
        "clip-handle",
        "wave-peak",
        "wave-rms",
        "wave-dim",
    ] {
        let e = error_after(|t| {
            t["track"]["$formula"].as_object_mut().unwrap().remove(key);
        });
        assert!(
            e.contains(&format!("`track.$formula.{key}` is missing")),
            "{e}"
        );
        let e = error_after(|t| t["track"]["$formula"][key] = json!("oklch(0.5 0.1 250)"));
        assert!(e.contains(&format!("track.$formula.{key}")), "{e}");
    }
}

#[test]
fn auto_assign_hue_must_exist() {
    let e = error_after(|t| t["track"]["auto-assign-hue-order"][0] = json!(151));
    assert!(e.contains("hue 151 is not in `track.colors`"), "{e}");
}

#[test]
fn font_numbers_rule_is_checked() {
    let e = error_after(|t| t["font"]["numbers"] = json!("proportional"));
    assert!(e.contains("font.numbers"), "{e}");
}

#[test]
fn meta_units_are_checked() {
    let e = error_after(|t| t["$meta"]["units"] = json!("px @2x"));
    assert!(e.contains("$meta.units"), "{e}");
}

#[test]
fn shadow_parsing() {
    let mut t = tokens();
    t["shadow"]["test"] = json!("1px -2px 3px 4px #102030");
    let generated = generator::generate(&t).unwrap();
    let shadow = &generated.files["shadow.rs"];
    assert!(
        shadow.contains(
            "TEST: BoxShadow = BoxShadow { offset: [1.0, -2.0], blur: 3.0, spread: 4.0, \
             color: [0x10, 0x20, 0x30, 0xff] }"
        ),
        "{shadow}"
    );
    assert!(
        shadow.contains("color: [0x00, 0x00, 0x00, 0x73]"),
        "rgba alpha 0.45 → 115: {shadow}"
    );
    let e = error_after(|t| t["shadow"]["float"] = json!("inset 0 1px #000000"));
    assert!(e.contains("shadow.float"), "{e}");
}

#[test]
fn prepare_icon_rewrites_the_root_attributes() {
    let svg = "<!-- c -->\n<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"24\" height=\"24\" \
               viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"2\">\
               <path d=\"M1 1h2\" /></svg>";
    let out = generator::prepare_icon(svg, 16.0, 1.5, false).unwrap();
    assert_eq!(
        out,
        "<!-- c -->\n<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"16\" height=\"16\" \
         viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"#ffffff\" stroke-width=\"2.25\">\
         <path d=\"M1 1h2\" /></svg>"
    );
    let filled = generator::prepare_icon(svg, 16.0, 1.5, true).unwrap();
    assert!(filled.contains("fill=\"#ffffff\""), "{filled}");
}

#[test]
fn prepare_icon_preserves_native_geometry_and_opacity() {
    let svg = "<svg width=\"14\" height=\"14\" viewBox=\"0 0 14 14\" fill=\"none\">\
               <path d=\"M1 1h2\" stroke=\"currentColor\" stroke-width=\"1.3\" opacity=\".5\" />\
               <circle cx=\"4\" cy=\"4\" r=\"2\" fill=\"currentColor\" /></svg>";
    let out = generator::prepare_icon(svg, 16.0, 1.5, false).unwrap();
    assert_eq!(
        out,
        "<svg width=\"16\" height=\"16\" viewBox=\"0 0 14 14\" fill=\"none\">\
         <path d=\"M1 1h2\" stroke=\"#ffffff\" stroke-width=\"1.3\" opacity=\".5\" />\
         <circle cx=\"4\" cy=\"4\" r=\"2\" fill=\"#ffffff\" /></svg>"
    );
}

#[test]
fn prepare_icon_rejects_unexpected_files() {
    let base = "<svg width=\"24\" height=\"24\" viewBox=\"0 0 24 24\" fill=\"none\" \
                stroke=\"currentColor\" stroke-width=\"2\"><path d=\"M1 1\" /></svg>";
    assert!(generator::prepare_icon(base, 16.0, 1.5, false).is_ok());
    for broken in [
        base.replace("viewBox=\"0 0 24 24\"", "viewBox=\"0 0 16 16\""),
        base.replace("stroke-width=\"2\"", "stroke-width=\"1.5\""),
        base.replace(" stroke=\"currentColor\"", ""),
        base.replace("<path", "<path style=\"stroke:currentColor\""),
        "<g />".to_string(),
    ] {
        assert!(
            generator::prepare_icon(&broken, 16.0, 1.5, false).is_err(),
            "{broken}"
        );
    }
}

// ---------------------------------------------------------------------------------------------
// Device tokens (`design/device-tokens.json`)

fn device_tokens() -> Value {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../design/device-tokens.json"
    );
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

/// Paths of all leaves (numbers, strings, arrays) below `value`.
fn leaves(value: &Value, path: &str, out: &mut Vec<String>) {
    match value {
        Value::Object(map) => {
            for (key, v) in map {
                leaves(v, &format!("{path}.{key}"), out);
            }
        }
        _ => out.push(path.to_string()),
    }
}

#[test]
fn every_device_token_is_generated() {
    let t = device_tokens();
    let files = generator::generate_devices(&t).unwrap();
    assert_eq!(
        files.keys().copied().collect::<Vec<_>>(),
        ["device.rs", "widget.rs"]
    );
    let mut total = 0;
    for (group, file) in [("device", "device.rs"), ("widget", "widget.rs")] {
        let mut paths = Vec::new();
        leaves(&t[group], group, &mut paths);
        let source = &files[file];
        for path in &paths {
            assert!(
                source.contains(&format!("/// `{path}` ")),
                "{path} is not in {file}"
            );
        }
        let consts = source.matches("pub const ").count();
        assert_eq!(consts, paths.len(), "{file}: one constant per token");
        total += paths.len();
    }
    assert!(total > 100, "suspiciously few device tokens: {total}");
}

#[test]
fn device_tokens_values_are_written_as_is() {
    let files = generator::generate_devices(&device_tokens()).unwrap();
    let device = &files["device.rs"];
    assert!(device.contains("pub const CELL: [f32; 2] = [56.0, 64.0];"));
    assert!(device.contains("pub const TOTAL_H: f32 = 244.0;"));
    assert!(device.contains("pub const COL_X: &str = \"8 + col * 60\";"));
    let widget = &files["widget.rs"];
    assert!(widget.contains("pub mod mod_ring {"));
    assert!(widget.contains("pub const CELL: [&str; 2] = [\"n\", \"0.5\"];"));
}

#[test]
fn bad_device_tokens_fail() {
    let error = |edit: fn(&mut Value)| {
        let mut t = device_tokens();
        edit(&mut t);
        generator::generate_devices(&t).expect_err("generator accepted a broken file")
    };
    let e = error(|t| t["colours"] = json!({}));
    assert!(e.contains("unknown device token group `colours`"), "{e}");
    let e = error(|t| {
        t.as_object_mut().unwrap().remove("widget");
    });
    assert!(e.contains("`widget` is missing"), "{e}");
    let e = error(|t| t["device"]["frame"]["head_h"] = json!(true));
    assert!(e.contains("device.frame.head_h"), "{e}");
    let e = error(|t| t["device"]["frame"]["head h"] = json!(1));
    assert!(e.contains("head h"), "{e}");
    let e = error(|t| t["$meta"]["units"] = json!("rem"));
    assert!(e.contains("$meta.units"), "{e}");
}

#[test]
fn track_chroma_factor() {
    let generated = generator::generate(&tokens()).unwrap();
    let track = &generated.files["track.rs"];
    for line in [
        r#"Hue { name: "red", degrees: 25, chroma: 1.3 },"#,
        r#"Hue { name: "vermilion", degrees: 45, chroma: 1.0 },"#,
    ] {
        assert!(track.contains(line), "{line} missing in {track}");
    }
    let e = error_after(|t| t["track"]["colors"]["red"]["chroma"] = json!(0));
    assert!(
        e.contains("`track.colors.red.chroma`: 0 is not in (0, 2]"),
        "{e}"
    );
    let e = error_after(|t| t["track"]["colors"]["red"]["chroma"] = json!("1.3"));
    assert!(e.contains("track.colors.red.chroma"), "{e}");
}
