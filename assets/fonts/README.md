# Fonts

Komponist Sans is derived from the static TrueType faces in the [Inter 4.1 release](https://github.com/rsms/inter/releases/tag/v4.1).
The bundled files retain Inter's [SIL Open Font License 1.1](OFL-Inter.txt). The upstream project
reserves the Inter name, so the modified faces use the family name Komponist Sans.

The Regular, Medium and SemiBold faces come from `extras/ttf/` in `Inter-4.1.zip`.
With FontTools 4.61.0, read the `tnum` single substitution from `GSUB` for each face.
Map Unicode digits U+0030–U+0039 directly to their tabular glyphs in each Unicode `cmap`.
Update the family, full, unique and PostScript names, and remove the upstream trademark record.
This makes equal-width digits the default when egui renders without applying OpenType features.
`font_faces_have_tabular_digits` measures the result through egui.

IBM Plex Mono Medium is shipped unmodified from [IBM Plex Mono 2.5.0](https://github.com/IBM/plex/releases/tag/%40ibm%2Fplex-mono%402.5.0)
and used for the large transport position. It has tabular digits by default. See [IBM's OFL](OFL.txt).

## Keyboard symbols (`KomponistKeys.ttf`, macOS shortcut labels)

The main fonts may lack ⌘ (U+2318), ⇧ (U+21E7), ⌥ (U+2325) or ⌃ (U+2303), and egui panics on a glyph no font
has. The macOS shortcut labels (`⌘S`, `⇧⌘Z`, issue #47) need them, so a four-glyph subset of
DejaVu Sans 2.37 (`DejaVuSans.ttf` of the nixpkgs `dejavu_fonts` 2.37 package) is bundled as a
fallback after the main fonts (`komponist_ui::fonts::definitions`). Made with fontTools 4.63 (`fontTools.subset`,
no layout features, no hinting, name table reduced), family renamed to "Komponist Keys" because the
Bitstream Vera licence forbids a modified version under the original names. Licence: Bitstream Vera
Fonts Copyright plus public-domain DejaVu changes, `LICENSE-DejaVu.txt`, GPL-compatible.
