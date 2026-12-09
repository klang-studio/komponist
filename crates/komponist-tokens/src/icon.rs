//! The komponist and Lucide icon set (`assets/icons/`, ISC licence).

macro_rules! icons {
    ($( $(#[$doc:meta])* $variant:ident => $name:literal, )*) => {
        /// An icon of the UI, prepared as an SVG for egui.
        ///
        /// [`svg_bytes`](Self::svg_bytes) returns the SVG with a 16 × 16 px intrinsic size
        /// (`size.icon`) and **white** artwork. Draw it with egui's
        /// image tint to give it a colour, e.g.
        /// `egui::Image::from_bytes(icon.uri(), icon.svg_bytes()).tint(text_colour)` (needs the
        /// egui_extras SVG loader). `assets/icons/README.md` maps every icon to the screens.
        ///
        /// Play, Stop and Record are drawn as shapes.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub enum Icon {
            $( $(#[$doc])* $variant, )*
        }

        impl Icon {
            /// Every icon, in declaration order.
            pub const ALL: &'static [Icon] = &[ $( Icon::$variant, )* ];

            /// Stable asset name, such as `"chevron-down"`.
            pub const fn name(self) -> &'static str {
                match self {
                    $( Icon::$variant => $name, )*
                }
            }

            /// The prepared SVG (see the type docs).
            pub const fn svg_bytes(self) -> &'static [u8] {
                match self {
                    $( Icon::$variant => include_bytes!(concat!(env!("OUT_DIR"), "/icons/", $name, ".svg")), )*
                }
            }

            /// A stable URI for egui's image cache: `bytes://komponist/icons/<name>.svg`. The
            /// `.svg` suffix lets the egui_extras SVG loader pick it up.
            pub const fn uri(self) -> &'static str {
                match self {
                    $( Icon::$variant => concat!("bytes://komponist/icons/", $name, ".svg"), )*
                }
            }
        }
    };
}

icons! {
    /// `search`: browser search field.
    Search => "search",
    /// `plus`: add tab, zoom in, add insert/effect/device/folder, icon buttons.
    Plus => "plus",
    /// `minus`: zoom out.
    Minus => "minus",
    /// `ellipsis` (`⋯`): transport menu, panel-header actions.
    Ellipsis => "ellipsis",
    /// `chevron-down` (`▾`): expanded panel header, dropdowns, "Maximieren".
    ChevronDown => "chevron-down",
    /// `chevron-right` (`▸`, `›`): collapsed panel header, browser folders, submenus, next preset.
    ChevronRight => "chevron-right",
    /// `chevron-left` (`‹`): previous preset.
    ChevronLeft => "chevron-left",
    /// `x` (`×`): close a dialog or the plugin window, remove a device.
    X => "x",
    /// `check` (`✓`): current dropdown value, checked menu item.
    Check => "check",
    /// `star` (`☆`): browser item that is not a favourite.
    Star => "star",
    /// `star`, filled (`★`): browser favourite.
    StarFilled => "star-filled",
    /// `triangle-exclamation-point` (`⚠`): "Plugin fehlt" in the track header.
    TriangleExclamationPoint => "triangle-exclamation-point",
    /// `settings`: settings dialog.
    Settings => "settings",
    /// `folder`: plugin folders, export folder.
    Folder => "folder",
    /// `folder-open`: open a project, show in folder.
    FolderOpen => "folder-open",
    /// Geometric waveform: audio-file rows, audio inputs and the waveform editor.
    AudioWaveform => "audio-waveform",
    /// `maximize-2`: maximise the dock.
    Maximize2 => "maximize-2",
    /// `minimize-2`: restore the maximised dock.
    Minimize2 => "minimize-2",
    /// `power`: device bypass.
    Power => "power",
    /// `sliders-horizontal`: generic plugin parameters.
    SlidersHorizontal => "sliders-horizontal",
    /// `piano`: Piano Roll editor.
    Piano => "piano",
    /// `grid-3x3`: Step Sequencer editor.
    Grid3x3 => "grid-3x3",
    /// `mouse-pointer`: piano-roll tool "Zeiger".
    MousePointer => "mouse-pointer",
    /// `pencil`: piano-roll tool "Stift".
    Pencil => "pencil",
    /// `eraser`: piano-roll tool "Radierer".
    Eraser => "eraser",
    /// `magnet`: the Snap toggle in the arrangement header and the piano roll toolbar.
    Magnet => "magnet",
    /// `metronome`: metronome toggle in the transport bar.
    Metronome => "metronome",
    /// `repeat`: loop toggle in the transport bar.
    Repeat => "repeat",
    /// `timer`: count-in toggle in the transport bar (with the bar count beside it).
    Timer => "timer",
    /// `volume-2`: the track toggle "Monitoring" (I).
    Volume2 => "volume-2",
    /// `spline`: arrangement and clip automation.
    Spline => "spline",
    /// Quantize.
    AlignStartVertical => "align-start-vertical",
    /// Step probability, with enlarged solid pips.
    Dice3 => "dice-3",
    /// Audio playback mode.
    Gauge => "gauge",
    /// Keyboard for a piano roll clip.
    PianoRollTab => "piano-roll-tab",
    /// Step grid for a step sequencer clip.
    StepGrid => "step-grid",
    /// Waveform for an audio clip.
    WaveformTab => "waveform-tab",
    /// Editor tab with no clip selected.
    ClipOutline => "clip-outline",
    /// Opens or closes a third-party plugin window.
    PluginWindow => "plugin-window",
    /// Devices tab.
    DeviceCards => "device-cards",
    /// Arrangement view.
    ArrangementView => "arrangement-view",
    /// Go to the project start.
    TransportStart => "transport-start",
    /// Undo the last project edit.
    Undo => "undo",
    /// Reapply the last undone project edit.
    Redo => "redo",
    /// Mixer view and compact mixer tab.
    Mixer => "mixer",
    /// Inspector project level.
    ProjectLevel => "project-level",
    /// Inspector track level.
    TrackLevel => "track-level",
    /// Inspector bus level.
    BusLevel => "bus-level",
    /// Inspector master level.
    MasterLevel => "master-level",
    /// Inspector notes level.
    NotesLevel => "notes-level",
    /// Note pitch.
    Pitch => "pitch",
    /// Note or step length.
    Length => "length",
    /// Note or step velocity.
    Velocity => "velocity",
    /// Step sequencer swing.
    Swing => "swing",
    /// Step repetitions.
    Ratchet => "ratchet",
    /// Audio clip gain.
    Gain => "gain",
    /// Audio clip fade in.
    FadeIn => "fade-in",
    /// Audio clip fade out.
    FadeOut => "fade-out",
    /// Audio clip source start.
    SourceStart => "source-start",
    /// Audio clip original tempo.
    OriginalTempo => "original-tempo",
}

/// Licence of the icons (Lucide ISC, plus MIT for the icons derived from Feather), for an about or
/// licence view.
pub const LICENSE: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../assets/icons/LICENSE"
));

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    fn text(icon: Icon) -> &'static str {
        std::str::from_utf8(icon.svg_bytes()).unwrap()
    }

    #[test]
    fn every_asset_has_a_variant_and_back() {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/icons");
        let files: BTreeSet<String> = std::fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| p.extension().is_some_and(|x| x == "svg"))
            .map(|p| p.file_stem().unwrap().to_str().unwrap().to_owned())
            .collect();
        let names: BTreeSet<String> = Icon::ALL
            .iter()
            .map(|i| {
                i.name()
                    .strip_suffix("-filled")
                    .unwrap_or(i.name())
                    .to_owned()
            })
            .collect();
        assert_eq!(files, names);
    }

    #[test]
    fn names_and_uris_are_unique() {
        let names: BTreeSet<_> = Icon::ALL.iter().map(|i| i.name()).collect();
        let uris: BTreeSet<_> = Icon::ALL.iter().map(|i| i.uri()).collect();
        assert_eq!(names.len(), Icon::ALL.len());
        assert_eq!(uris.len(), Icon::ALL.len());
        assert_eq!(
            Icon::ChevronDown.uri(),
            "bytes://komponist/icons/chevron-down.svg"
        );
    }

    #[test]
    fn icons_are_prepared() {
        for &icon in Icon::ALL {
            let svg = text(icon);
            let normalized_stroke = svg.contains("viewBox=\"0 0 24 24\"");
            let licence = if normalized_stroke && icon != Icon::AudioWaveform {
                "@license lucide-static"
            } else {
                "@license komponist-original"
            };
            assert!(svg.contains(licence), "{icon:?} lost its licence header");
            let (_, root) = svg.split_once("<svg").unwrap();
            let (root, _) = root.split_once('>').unwrap();
            assert!(
                root.contains("width=\"16\"") && root.contains("height=\"16\""),
                "{icon:?}"
            );
            assert!(svg.contains("#ffffff"), "{icon:?}");
            assert!(!svg.contains("currentColor"), "{icon:?}");
            if normalized_stroke {
                assert!(root.contains("stroke=\"#ffffff\""), "{icon:?}");
                assert!(root.contains("stroke-width=\"2.25\""), "{icon:?}");
                assert_eq!(
                    root.contains("fill=\"#ffffff\""),
                    icon == Icon::StarFilled,
                    "{icon:?}"
                );
            }
        }
        assert!(LICENSE.starts_with("ISC License"));
    }

    #[test]
    fn probability_pips_are_solid_circles() {
        let svg = text(Icon::Dice3);
        for (x, y) in [(16, 8), (12, 12), (8, 16)] {
            assert!(svg.contains(&format!(
                "<circle cx=\"{x}\" cy=\"{y}\" r=\"2\" fill=\"#ffffff\" stroke=\"none\""
            )));
        }
    }
}
