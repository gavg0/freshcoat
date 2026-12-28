//! The Studio on a fixture library.
//!
//! Commands besides the usual ones: `use <option>` takes a tile of a tray (`shape.halo`, `colours.moss`, with the raw value of a
//! shape or the id of a palette), `set <param> <value>` moves a slider of the selected layer, or of the shape, to a value or to
//! its `low` or `high` end, `state <name>` (see `state`), `point <option>` and `leave`, `mark <text>` (half typed letters, as an input method sends them) and `confirm <text>`, `over 0|1` (a photo carried over the window),
//! `file <starter>` (drops one of the starters as a photo), `delays` (how long the slider steps since the last time took
//! until they were painted), `cover 0|1` (another page over the Studio), `displays <count> [own]` (how many there are, and whether each has its own), `tell` (what is on the desk).

use std::{cell::Cell, path::PathBuf, rc::Rc, time::Duration};

use freshcoat_kit::{Base, CharacterRamp, EffectKind, Layer, Palette, PhotoBase, PosterLayout, Recipe, ShapeKind, Tray, Values, values};
use freshcoat_model::{Draft, Navigator, Route, WallpaperModel, fixtures, fixtures::Fixture};
use freshcoat_studio::{
    StudioPage, desk,
    editor::{Hand, Selection, StudioEditor},
    options::{StudioOption, options},
};
use freshcoat_ui::lab;
use gpui::{App, AppContext, Context, Entity, EntityInputHandler, IntoElement, ParentElement, Render, Styled, Window, div};

struct Lab {
    model: Entity<WallpaperModel>,
    navigator: Entity<Navigator>,
    /// None for a moment between two states, so the old one has left before the next one opens.
    page: Option<Entity<StudioPage>>,
    displays: Rc<Cell<usize>>,
}

fn halo() -> Recipe {
    let shape = [("x", 0.55), ("y", -0.05), ("size", 0.95), ("wobble", 0.16)];
    Recipe::shaped(ShapeKind::Halo, shape, Palette::RING.colors).with_seed(2.4).with_grain(0.12)
}

fn pour() -> Recipe {
    let layers = [Layer::with(EffectKind::Reeded, [("count", 11.0)])];
    Recipe::shaped(ShapeKind::Pour, [("scale", 0.58)], Palette::RING.colors).with_seed(54.4258).with_layers(layers).with_grain(0.06)
}

fn tree() -> PhotoBase {
    PhotoBase { focus_y: 0.6, ..PhotoBase::mac("Tree") }
}

fn ascii(characters: &str) -> Recipe {
    let layer = Layer {
        values: values([("rows", 60.0), ("outlines", 0.7), ("behind", 0.28)]),
        characters: Some(characters.to_owned()),
        ..Layer::new(EffectKind::Ascii)
    };
    Recipe::new(Base::Photo(tree()), Palette::BONE.colors).with_layers([layer]).with_grain(0.04).with_vignette(0.12)
}

fn poster(layout: PosterLayout) -> Recipe {
    let (text, reeds) = (Layer::text(layout.block(None, None)), Layer::with(EffectKind::Reeded, [("count", 15.0)]));
    halo().with_layers(if layout == PosterLayout::Stacked { [text, reeds] } else { [reeds, text] })
}

fn shape(kind: ShapeKind, seed: f32, palette: &Palette, layers: Vec<Layer>) -> Recipe {
    Recipe::new(Base::Shape(kind, Values::new()), palette.colors).with_seed(seed).with_layers(layers).with_grain(0.05)
}

fn recipe(name: &str) -> (Recipe, &'static str) {
    if let Some(layout) = PosterLayout::ALL.into_iter().find(|layout| name.strip_prefix("text-") == Some(&layout.title().to_lowercase())) {
        return (poster(layout), "Slow Halo");
    }
    match name {
        "ascii" => (ascii(CharacterRamp::ALL[1].characters), "Lone Tree"),
        "ascii-own" => (ascii(" .dusk"), "Lone Tree"),
        "photo" => (Recipe::plain(tree()), "Tree"),
        "missing" => (Recipe::plain(PhotoBase::file("gone.heic")), "Harbour"),
        "base" => (pour().with_layers([]), "Ember Pour"),
        "light" => {
            let frost = vec![Layer::with(EffectKind::Frost, [("amount", 0.1)])];
            (shape(ShapeKind::Bubbles, 5.0, &Palette::ICE, frost).with_vignette(0.0), "Ice Arch")
        }
        "dark" => (shape(ShapeKind::Terrain, 2.2, &Palette::BONE, Vec::new()), "A dark picture with a very long name"),
        "many" => {
            use EffectKind::{Bloom, Dots, Paper, Reeded, Split, Streaks};
            let layers = [Reeded, Bloom, Split, Dots, Streaks, Paper].map(Layer::new).into();
            (shape(ShapeKind::Drops, 6.0, &Palette::COBALT, layers), "Cobalt Drops")
        }
        _ => (pour(), "Ember Pour"),
    }
}

/// Opens a library picture, with a change nobody kept.
fn library(id: &str, is_changed: bool, model: &Entity<WallpaperModel>, cx: &mut App) {
    let Some(picture) = model.read(cx).picture(id).cloned() else { return println!("there is no {id}") };
    let draft = Draft { picture: Some(picture.id), ..Draft::new(picture.recipe, picture.name) };
    model.update(cx, |model, _| model.draft = Some(draft));
    if is_changed {
        let work = desk::open(model, cx);
        work.editor.act(cx, |editor| editor.change(|recipe| recipe.colors = Palette::COBALT.colors));
        let draft = work.editor.read(cx).draft();
        model.update(cx, |model, _| model.draft = Some(draft));
    }
}

impl Lab {
    fn new(name: &str, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let displays = Rc::new(Cell::new(3));
        let shown = displays.clone();
        let there = move || fixtures::displays().into_iter().take(shown.get()).collect();
        let model = Fixture { displays: Rc::new(there), ..Fixture::default() }.model(cx);
        let navigator = cx.new(Navigator::new);
        navigator.update(cx, |navigator, cx| navigator.open(Route::Studio, cx));
        let page = Some(Self::state(name, &model, &navigator, window, cx));
        Self { model, navigator, page, displays }
    }

    /// `kept`, `changed`, `changed-light` (now near white), `replaced` (another picture over a change), `returned` (the same one again), `text-<layout>`, or
    /// one of `recipe`.
    fn state(
        name: &str,
        model: &Entity<WallpaperModel>,
        navigator: &Entity<Navigator>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<StudioPage> {
        desk::clear(cx);
        model.update(cx, |model, cx| model.dismiss_notice(cx));
        match name {
            "kept" => library("starter-ember-pour", false, model, cx),
            "changed" => library("starter-ember-pour", true, model, cx),
            "changed-light" => {
                library("starter-ember-pour", true, model, cx);
                let work = desk::open(model, cx);
                work.editor.act(cx, |editor| editor.change(|own| *own = recipe("light").0));
                let draft = work.editor.read(cx).draft();
                model.update(cx, |model, _| model.draft = Some(draft));
            }
            "replaced" => {
                library("starter-ember-pour", true, model, cx);
                library("starter-sky-arch", false, model, cx);
            }
            "returned" => {
                library("starter-ember-pour", true, model, cx);
                library("starter-ember-pour", false, model, cx);
            }
            _ => {
                let (recipe, title) = recipe(name);
                let text = recipe.layers.iter().find(|layer| layer.kind == EffectKind::Text).map(|layer| layer.id);
                model.update(cx, |model, _| model.draft = Some(Draft::new(recipe, title)));
                // Words under the glass aren't the top layer.
                if let Some(id) = text {
                    desk::open(model, cx).editor.act(cx, |editor| editor.select(Selection::Layer(id)));
                }
            }
        }
        cx.new(|cx| StudioPage::new(model.clone(), navigator.clone(), window, cx))
    }

    fn option(id: &str, act: fn(&mut StudioEditor, &StudioOption), cx: &mut App) {
        let Some(work) = desk::work(cx) else { return };
        let editor = work.editor.read(cx);
        let all: Vec<_> = Tray::ALL.into_iter().flat_map(|tray| options(tray, editor.recipe(), editor.selection(), false)).collect();
        match all.iter().find(|one| one.id == id) {
            Some(option) => work.editor.act(cx, |editor| act(editor, option)),
            None => println!("there is no option {id}, only {}", all.iter().map(|one| one.id.as_str()).collect::<Vec<_>>().join(" ")),
        }
    }

    fn set(words: &str, cx: &mut App) {
        let Some(work) = desk::work(cx) else { return };
        let editor = work.editor.read(cx);
        let layer = editor.recipe().layers.iter().find(|layer| editor.selection() == Selection::Layer(layer.id));
        let (layer, params) = match (layer, editor.recipe().shape()) {
            (Some(layer), _) => (Some(layer.id), layer.kind.params()),
            (None, Some(shape)) => (None, shape.params()),
            (None, None) => (None, &[] as _),
        };
        let (id, value) = words.split_once(' ').unwrap_or((words, ""));
        let param = params.iter().find(|param| param.id == id);
        let value = param.and_then(|param| match value {
            "low" => Some(*param.range.start()),
            "high" => Some(*param.range.end()),
            _ => value.parse::<f32>().ok().map(|value| value.clamp(*param.range.start(), *param.range.end())),
        });
        let Some(value) = value else {
            let known: Vec<_> = params.iter().map(|param| format!("{} {:?}", param.id, param.range)).collect();
            return println!("set <param> <value, low or high>, here: {}", known.join(", "));
        };
        work.editor.act(cx, |editor| match layer {
            Some(layer) => editor.change_layer(layer, None, |layer| _ = layer.values.insert(id.to_owned(), value)),
            None => editor.change(|recipe| {
                if let Base::Shape(_, values) = &mut recipe.base {
                    values.insert(id.to_owned(), value);
                }
            }),
        });
    }

    fn drop_file(&mut self, starter: &str, cx: &mut Context<Self>) {
        let folder = std::env::var_os("FRESHCOAT_SUPPORT_DIR").map_or_else(std::env::temp_dir, PathBuf::from);
        let file = folder.join(format!("camera/{starter}.heic"));
        let Some(page) = &self.page else { return };
        match fixtures::photo_file(self.model.read(cx), &format!("starter-{starter}"), &file) {
            Ok(()) => page.update(cx, |page, cx| page.use_files(vec![file], cx)),
            Err(problem) => println!("no photo: {problem}"),
        }
    }
}

impl Render for Lab {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().children(self.page.clone())
    }
}

fn delays(cx: &mut App) {
    let Some(work) = desk::work(cx) else { return };
    let mut all: Vec<f64> = work.live.update(cx, |live, _| live.take_delays()).iter().map(Duration::as_secs_f64).collect();
    all.sort_by(f64::total_cmp);
    let at = |share: f64| all.get(((all.len().max(1) - 1) as f64 * share).round() as usize).copied().unwrap_or(0.0) * 1000.0;
    println!("delays: {} pictures, median {:.1} ms, 95 % {:.1} ms, longest {:.1} ms", all.len(), at(0.5), at(0.95), at(1.0));
}

fn main() {
    if freshcoat_render::answer_try() {
        return;
    }
    lab::run("Freshcoat Studio", (1440.0, 900.0), |window, cx| {
        freshcoat_model::init(cx);
        let lab = cx.new(|cx| Lab::new("pour", window, cx));
        type Act = fn(&mut Lab, &str, &mut Window, &mut Context<Lab>);
        let acts: [(&'static str, Act); 13] = [
            ("state", |lab, name, window, cx| {
                let name = name.to_owned();
                lab.page = None;
                cx.spawn_in(window, async move |this, cx| {
                    cx.background_executor().timer(Duration::from_millis(60)).await;
                    this.update_in(cx, |lab, window, cx| {
                        let (model, navigator) = (lab.model.clone(), lab.navigator.clone());
                        lab.page = Some(Lab::state(&name, &model, &navigator, window, cx));
                        cx.notify();
                    })
                    .ok();
                })
                .detach();
            }),
            ("point", |_, id, _, cx| Lab::option(id, StudioEditor::point, cx)),
            ("use", |_, id, _, cx| Lab::option(id, StudioEditor::take, cx)),
            ("set", |_, words, _, cx| Lab::set(words, cx)),
            ("leave", |_, _, _, cx| {
                if let Some(work) = desk::work(cx) {
                    work.editor.act(cx, |editor| editor.stop_pointing());
                }
            }),
            ("mark", |lab, text, window, cx| {
                let writer = lab.page.as_ref().and_then(|page| page.read(cx).writer().cloned());
                if let Some(writer) = writer {
                    writer.update(cx, |writer, cx| writer.replace_and_mark_text_in_range(None, text, None, window, cx));
                }
            }),
            ("confirm", |lab, text, window, cx| {
                let writer = lab.page.as_ref().and_then(|page| page.read(cx).writer().cloned());
                if let Some(writer) = writer {
                    writer.update(cx, |writer, cx| writer.replace_text_in_range(None, text, window, cx));
                }
            }),
            ("over", |lab, on, _, cx| {
                if let Some(page) = &lab.page {
                    page.update(cx, |page, cx| page.show_drop(on == "1", cx));
                }
            }),
            ("file", |lab, starter, _, cx| lab.drop_file(starter, cx)),
            ("delays", |_, _, _, cx| delays(cx)),
            ("cover", |lab, on, _, cx| {
                lab.navigator.update(cx, |navigator, cx| if on == "1" { navigator.open(Route::Settings, cx) } else { navigator.back(cx) });
            }),
            ("displays", |lab, how, _, cx| {
                lab.displays.set(how.split_whitespace().next().and_then(|count| count.parse().ok()).unwrap_or(3));
                lab.model.update(cx, |model, cx| {
                    model.refresh(cx);
                    if model.state().separate != how.ends_with("own") {
                        model.set_separate(how.ends_with("own"), cx);
                    }
                    model.dismiss_notice(cx);
                });
            }),
            ("tell", |_, _, _, cx| {
                if let Some(work) = desk::work(cx) {
                    let editor = work.editor.read(cx);
                    println!("{} {:?}\n{:#?}", editor.draft().name, editor.selection(), editor.recipe());
                }
            }),
        ];
        for (name, act) in acts {
            let lab = lab.clone();
            lab::command(name, cx, move |rest, window, cx| {
                lab.update(cx, |lab, cx| {
                    act(lab, rest, window, cx);
                    cx.notify();
                });
            });
        }
        lab
    });
}
