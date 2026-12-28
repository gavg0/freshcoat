use freshcoat_kit::{Base, EffectKind, Fill, Layer, Palette, Picture, PosterLayout, RGB, Recipe, ShapeKind, Tray, Values};
use freshcoat_studio::{
    colors::Target,
    editor::{Saved, Selection, StudioEditor},
    options::{Role, StudioOption, options},
};
use uuid::Uuid;

crate::tests! { [] [
    starts_on_the_top_layer, undo_and_redo_bring_back_picture_name_and_selection, a_drag_is_one_step,
    undo_in_the_middle_of_a_drag_takes_the_whole_drag_back, another_setting_starts_another_step,
    a_drag_back_to_the_start_leaves_no_step, keeps_a_limited_number_of_steps, rows_count_from_the_top,
    reordering_is_one_step_and_keeps_the_selection, deleting_selects_what_was_under_it, duplicating_selects_the_copy_above,
    hiding_a_layer_is_a_step, pointing_shows_but_changes_nothing, another_tile_of_the_same_tray_takes_the_place,
    pointing_at_what_is_there_shows_no_ghost, the_ghost_goes_with_the_tiles, knows_what_is_not_kept,
    words_shrink_to_fit_and_grow_back, trying_on_knows_the_saved_picture,
    a_drag_that_is_let_go_never_was, what_was_typed_before_the_press_stays,
    a_hidden_text_is_not_on_the_picture, an_open_colour_follows_the_fill, a_band_has_a_colour_of_its_own,
] }

pub fn colors(id: &str) -> [RGB; 5] {
    Palette::ALL.iter().find(|palette| palette.id == id).expect("a palette").colors
}

pub fn recipe(layers: &[Layer]) -> Recipe {
    Recipe { layers: layers.to_vec(), ..Recipe::new(Base::Shape(ShapeKind::Halo, Values::new()), colors("cobalt")) }
}

fn parts() -> (Layer, Layer, Layer) {
    (Layer::text(PosterLayout::Stacked.block(None, None)), Layer::new(EffectKind::Reeded), Layer::new(EffectKind::Swirl))
}

fn editor(layers: &[Layer]) -> StudioEditor {
    StudioEditor::new(recipe(layers), "Halo", None, None)
}

fn ids(layers: &[Layer]) -> Vec<Uuid> {
    layers.iter().map(|layer| layer.id).collect()
}

fn kinds(recipe: &Recipe) -> Vec<EffectKind> {
    recipe.layers.iter().map(|layer| layer.kind).collect()
}

fn option(id: &str, tray: Tray, editor: &StudioEditor, adds: bool) -> StudioOption {
    options(tray, editor.recipe(), editor.selection(), adds).into_iter().find(|option| option.id == id).expect("a tile")
}

fn starts_on_the_top_layer() {
    let (words, glass, _) = parts();
    assert_eq!(editor(&[words.clone(), glass.clone()]).selection(), Selection::Layer(glass.id));
    assert_eq!(editor(&[]).selection(), Selection::Base);
    assert!(editor(&[glass, words]).is_text());
}

fn undo_and_redo_bring_back_picture_name_and_selection() {
    let (words, glass, _) = parts();
    let mut editor = editor(&[words.clone(), glass.clone()]);
    editor.change(|recipe| recipe.grain = 0.5);
    editor.rename("  Slow light ");
    editor.delete(glass.id);
    assert_eq!(editor.selection(), Selection::Layer(words.id));

    editor.undo();
    assert!(editor.recipe().layers.len() == 2 && editor.selection() == Selection::Layer(glass.id));
    editor.undo();
    assert_eq!(editor.name(), "Halo");
    editor.undo();
    assert!(*editor.recipe() == recipe(&[words, glass]) && !editor.can_undo());

    editor.redo();
    editor.redo();
    assert!(editor.name() == "Slow light" && editor.recipe().grain == 0.5 && editor.can_redo());
    editor.change(|recipe| recipe.vignette = 0.0);
    assert!(!editor.can_redo());
}

fn a_drag_is_one_step() {
    let mut editor = editor(&[]);
    for step in 1..=50 {
        editor.drag("grain", |recipe| recipe.grain = 0.1 + step as f32 / 100.0);
    }
    assert!(editor.is_moving() && editor.can_undo());
    editor.rest();
    editor.drag("grain", |recipe| recipe.grain = 0.9);
    editor.rest();
    editor.undo();
    assert!((editor.recipe().grain - 0.6).abs() < 0.001);
    editor.undo();
    assert!(editor.recipe().grain == 0.1 && !editor.can_undo());
}

fn undo_in_the_middle_of_a_drag_takes_the_whole_drag_back() {
    let mut editor = editor(&[]);
    editor.drag("grain", |recipe| recipe.grain = 0.3);
    editor.drag("grain", |recipe| recipe.grain = 0.4);
    editor.undo();
    assert!(editor.recipe().grain == 0.1 && !editor.is_moving());
    editor.redo();
    assert_eq!(editor.recipe().grain, 0.4);
}

fn a_drag_that_is_let_go_never_was() {
    let mut editor = editor(&[]);
    editor.change(|recipe| recipe.grain = 0.2);
    editor.change(|recipe| recipe.grain = 0.3);
    editor.undo();
    let (changed, since) = (editor.changed_at(), editor.runs());
    for step in 1..=5 {
        editor.drag("grain", |recipe| recipe.grain = 0.3 + step as f32 / 20.0);
    }
    assert!(!editor.can_redo());
    assert!(editor.let_go(since) && !editor.is_moving());
    // The hand pulls on for a moment, and then lets go.
    editor.drag("grain", |recipe| recipe.grain = 0.8);
    editor.rest();
    assert!(editor.recipe().grain == 0.2 && editor.settled().grain == 0.2 && editor.changed_at() == changed);
    editor.redo();
    assert_eq!(editor.recipe().grain, 0.3);
    editor.hear();
    editor.drag("grain", |recipe| recipe.grain = 0.8);
    editor.rest();
    editor.undo();
    assert_eq!(editor.recipe().grain, 0.3);
}

fn what_was_typed_before_the_press_stays() {
    let mut editor = editor(&[]);
    editor.drag("nudge", |recipe| recipe.grain = 0.3);
    let since = editor.runs();
    assert!(!editor.let_go(since) && editor.recipe().grain == 0.3 && editor.can_undo());
}

fn another_setting_starts_another_step() {
    let mut editor = editor(&[]);
    editor.drag("grain", |recipe| recipe.grain = 0.3);
    editor.drag("vignette", |recipe| recipe.vignette = 0.6);
    editor.undo();
    assert!(editor.recipe().grain == 0.3 && editor.recipe().vignette == 0.25);
}

fn a_drag_back_to_the_start_leaves_no_step() {
    let mut editor = editor(&[]);
    editor.drag("grain", |recipe| recipe.grain = 0.3);
    editor.drag("grain", |recipe| recipe.grain = 0.1);
    editor.rest();
    assert!(!editor.can_undo());
    editor.change(|recipe| recipe.grain = 0.1);
    assert!(!editor.can_undo());
}

fn keeps_a_limited_number_of_steps() {
    let mut editor = editor(&[]);
    for step in 0..StudioEditor::LIMIT + 20 {
        editor.change(|recipe| recipe.seed = step as f32 + 2.0);
    }
    let mut steps = 0;
    while editor.can_undo() {
        editor.undo();
        steps += 1;
    }
    assert_eq!(steps, StudioEditor::LIMIT);
}

fn rows_count_from_the_top() {
    let (words, glass, bend) = parts();
    let layers = [words.clone(), glass.clone(), bend.clone()];
    let moved = |layer: &Layer, row| ids(&StudioEditor::moved(&layers, layer.id, row));
    assert_eq!(moved(&words, 0), [glass.id, bend.id, words.id]);
    assert_eq!(moved(&bend, 1), [words.id, bend.id, glass.id]);
    assert_eq!(moved(&bend, 9), [bend.id, words.id, glass.id]);
    assert_eq!(moved(&bend, 0), ids(&layers));
    assert_eq!(moved(&Layer::new(EffectKind::Dots), 0), ids(&layers));
}

fn reordering_is_one_step_and_keeps_the_selection() {
    let (words, glass, bend) = parts();
    let layers = [words.clone(), glass.clone(), bend.clone()];
    let mut editor = editor(&layers);
    editor.move_to(bend.id, 1);
    editor.move_to(bend.id, 2);
    editor.rest();
    assert_eq!(ids(&editor.recipe().layers), [bend.id, words.id, glass.id]);
    assert!(editor.selection() == Selection::Layer(bend.id) && editor.row(bend.id) == 2);
    editor.undo();
    assert!(editor.recipe().layers == layers && !editor.can_undo());
}

fn deleting_selects_what_was_under_it() {
    let (words, glass, _) = parts();
    let mut editor = editor(&[words.clone(), glass.clone()]);
    editor.delete(words.id);
    assert_eq!(editor.selection(), Selection::Layer(glass.id));
    editor.delete(glass.id);
    assert!(editor.selection() == Selection::Base && editor.recipe().layers.is_empty());
}

fn duplicating_selects_the_copy_above() {
    let (words, glass, _) = parts();
    let mut editor = editor(&[words.clone(), glass]);
    editor.duplicate(words.id);
    assert_eq!(editor.recipe().layers.len(), 3);
    let copy = &editor.recipe().layers[1];
    assert!(copy.id != words.id && copy.text == words.text && editor.selection() == Selection::Layer(copy.id));
}

fn hiding_a_layer_is_a_step() {
    let (_, glass, _) = parts();
    let mut editor = editor(std::slice::from_ref(&glass));
    editor.toggle(glass.id);
    assert!(!editor.recipe().layers[0].is_on);
    editor.undo();
    assert!(editor.recipe().layers[0].is_on);
}

fn pointing_shows_but_changes_nothing() {
    let mut editor = editor(&[]);
    let lines = option("effect.lines", Tray::Print, &editor, false);
    editor.point(&lines);
    assert_eq!(kinds(editor.shown()), [EffectKind::Lines]);
    assert!(editor.recipe().layers.is_empty() && !editor.can_undo() && !editor.has_unsaved_work());

    editor.take(&lines);
    let id = editor.recipe().layers[0].id;
    assert!(editor.ghost().is_none() && id != StudioOption::PENDING && editor.selection() == Selection::Layer(id));
    editor.undo();
    assert!(editor.recipe().layers.is_empty() && editor.selection() == Selection::Base);
}

fn another_tile_of_the_same_tray_takes_the_place() {
    let (words, glass, _) = parts();
    let mut editor = editor(&[words, glass.clone()]);
    let blocks = option("effect.glassBlocks", Tray::Glass, &editor, false);
    assert_eq!(blocks.role, Role::Replace("Reeded glass".into()));
    editor.take(&blocks);
    assert_eq!(kinds(editor.recipe()), [EffectKind::Text, EffectKind::GlassBlocks]);
    assert_eq!(editor.selection(), Selection::Layer(glass.id));

    let added = option("effect.frost", Tray::Glass, &editor, true);
    editor.take(&added);
    assert_eq!(kinds(editor.recipe()), [EffectKind::Text, EffectKind::GlassBlocks, EffectKind::Frost]);
}

fn pointing_at_what_is_there_shows_no_ghost() {
    let (_, glass, _) = parts();
    let mut editor = editor(&[glass]);
    let same = option("effect.reeded", Tray::Glass, &editor, false);
    assert!(same.is_current);
    editor.point(&same);
    assert!(editor.ghost().is_none());
}

fn the_ghost_goes_with_the_tiles() {
    let mut editor = editor(&[]);
    editor.point(&option("effect.lines", Tray::Print, &editor, false));
    editor.stop_pointing();
    assert!(editor.ghost().is_none() && editor.shown() == editor.recipe());
}

fn knows_what_is_not_kept() {
    let new = editor(&[]);
    assert!(new.is_unsaved() && !new.has_unsaved_work());

    let made = recipe(&[parts().1]);
    let saved = Saved { id: "one".into(), recipe: made.clone(), name: "Halo".into() };
    let mut editor = StudioEditor::new(made, "Halo", Some(saved), None);
    assert!(!editor.is_unsaved());
    editor.change(|recipe| recipe.grain = 0.4);
    assert!(editor.is_unsaved() && editor.has_unsaved_work());
    editor.undo();
    assert!(!editor.is_unsaved());
    editor.rename("Other");
    assert!(editor.has_unsaved_work());
    let picture = Picture { id: "one".into(), ..Picture::new("Other", editor.recipe().clone()) };
    editor.did_save(&picture);
    assert!(!editor.is_unsaved() && editor.draft().picture.as_deref() == Some("one"));
}

fn words_shrink_to_fit_and_grow_back() {
    let words = parts().0;
    let mut editor = editor(std::slice::from_ref(&words));
    let size = editor.text().expect("words").size;
    editor.write("A VERY LONG LINE OF WORDS THAT CAN'T FIT", words.id);
    assert!(editor.text().expect("words").size < size * 0.8);
    editor.write("SLOW\nHALO", words.id);
    assert_eq!(editor.text().expect("words").size, size);
    editor.undo();
    assert!(editor.recipe().layers[0] == words && !editor.can_undo());
}

fn trying_on_knows_the_saved_picture() {
    let made = recipe(&[]);
    let saved = Saved { id: "one".into(), recipe: made.clone(), name: "Halo".into() };
    let mut editor = StudioEditor::new(made, "Halo", Some(saved), None);
    let this = editor.to_try();
    assert_eq!((this.name.as_str(), this.picture.as_deref(), this.others.len()), ("Halo", Some("one"), 0));
    editor.change(|recipe| recipe.grain = 0.4);
    let this = editor.to_try();
    assert_eq!((this.recipe.grain, this.picture), (0.4, None));
}

fn a_hidden_text_is_not_on_the_picture() {
    let (words, _, _) = parts();
    let mut editor = editor(std::slice::from_ref(&words));
    assert!(editor.text_on_picture().is_some());
    editor.toggle(words.id);
    // Its settings stay, there is just nothing to take hold of.
    assert!(editor.text_on_picture().is_none() && editor.is_text());
}

fn an_open_colour_follows_the_fill() {
    let mut editor = editor(&[parts().0]);
    let (red, blue) = (RGB { r: 1.0, g: 0.0, b: 0.0 }, RGB { r: 0.0, g: 0.0, b: 1.0 });
    Target::Fill.write(red, &mut editor);
    editor.change_text(None, |text| text.fill = Fill::Window);
    assert_eq!(Target::Fill.read(&editor), Some(RGB::LIGHT), "the paper, not the ink");
    Target::Fill.write(blue, &mut editor);
    let text = editor.text().expect("words");
    assert_eq!((text.color, text.paper), (Some(red), Some(blue)));
    editor.change_text(None, |text| text.fill = Fill::Color);
    assert_eq!(Target::Fill.read(&editor), Some(red));
}

fn a_band_has_a_colour_of_its_own() {
    let mut editor = editor(&[Layer::text(PosterLayout::Band.block(None, None))]);
    let ink = editor.text().expect("words").color;
    let blue = RGB { r: 0.0, g: 0.0, b: 1.0 };
    Target::Sheet.write(blue, &mut editor);
    let text = editor.text().expect("words");
    assert_eq!((text.color, text.paper), (ink, Some(blue)));
    assert!(!Target::Sheet.shares_picker(Target::Fill) && Target::Slot(0).shares_picker(Target::Slot(3)));
}
