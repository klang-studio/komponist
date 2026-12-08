use egui::Ui;
use komponist_tokens::egui_support::color32;
use komponist_tokens::{Icon, space, track};

use crate::widgets::button::Button;
use crate::widgets::dropdown::{Dropdown, Item};
use crate::widgets::metrics::base;
use crate::widgets::number_field::NumberField;
use crate::widgets::problem;
use crate::widgets::switch::Switch;
use crate::widgets::tabs::Segmented;
use crate::widgets::toggle::LampToggle;

/// Interactive, localized specimens of the new-look base widgets.
pub fn base_widget_examples(ui: &mut Ui) {
    let t = crate::lang(ui.ctx());
    let id = ui.scope_id().with("base-widget-example-values");
    let (
        mut pitch,
        mut length,
        mut velocity,
        mut grid,
        mut tool,
        mut loop_on,
        mut active,
        mut problem_open,
    ) = ui
        .data(|d| d.get_temp(id))
        .unwrap_or((60_u8, 4_u8, 75_u8, 0_usize, 0_usize, true, true, true));

    ui.spacing_mut().item_spacing.y = space::SPACE_3;
    ui.horizontal_wrapped(|ui| {
        let options = [Item::new("1/16"), Item::new("1/8"), Item::new("1/4")];
        ui.add(
            Dropdown::new(t.view_grid(), &mut grid, &options)
                .width(base::GRID_FIELD_WIDTH)
                .icon(Icon::Grid3x3),
        );
        ui.add(
            NumberField::new(&mut pitch, t.piano_roll_note())
                .icon(Icon::Pitch)
                .width(base::PITCH_FIELD_WIDTH),
        );
        ui.add(
            NumberField::new(&mut length, t.piano_roll_length())
                .icon(Icon::Length)
                .width(base::LENGTH_FIELD_WIDTH),
        );
        ui.add(
            NumberField::new(&mut velocity, t.piano_roll_velocity())
                .icon(Icon::Velocity)
                .width(base::VELOCITY_FIELD_WIDTH)
                .range(1.0..=127.0),
        );
        let mut tempo = 124.0;
        ui.label(t.gallery_base_locked());
        ui.add_enabled(
            false,
            NumberField::new(&mut tempo, t.gallery_base_tempo())
                .range(20.0..=300.0)
                .unit("BPM")
                .decimals(2),
        );
    });

    ui.horizontal_wrapped(|ui| {
        ui.add(Button::new(t.gallery_base_add_effect()));
        ui.add(Button::new(t.gallery_base_add_effect()).frameless(1));
        ui.add(Button::icon(Icon::Plus, t.gallery_base_add_effect()));
        let items = [
            Item::new(t.gallery_base_pointer()),
            Item::new(t.gallery_base_pencil()),
        ];
        ui.push_id("base-widget-tools", |ui| {
            ui.add(
                Segmented::new(t.gallery_base_tool(), &mut tool, &items)
                    .icons(&[Icon::MousePointer, Icon::Pencil]),
            );
        });
        ui.label(t.gallery_base_loop());
        ui.add(Switch::new(&mut loop_on, t.gallery_base_loop()));
        ui.add(LampToggle::new(
            &mut active,
            t.gallery_base_active(),
            color32(track::TrackPalette::new(track::HUES[5].degrees).base),
        ));
    });

    ui.horizontal_wrapped(|ui| {
        problem::label(ui, t.gallery_base_missing_plugin());
        if problem_open {
            let dismiss = problem::field(
                ui,
                t.gallery_base_missing_plugin(),
                t.gallery_base_dismiss(),
            );
            problem_open = !dismiss.clicked();
        }
    });
    ui.data_mut(|d| {
        d.insert_temp(
            id,
            (
                pitch,
                length,
                velocity,
                grid,
                tool,
                loop_on,
                active,
                problem_open,
            ),
        )
    });
}
