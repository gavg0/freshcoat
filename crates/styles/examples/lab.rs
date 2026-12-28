//! "New collection" on the fixture library.
//!
//! Commands besides the usual ones: `open styles|styles/collection/<id>|styles/picture/<id>` (a new visit), `seed <n>` (these dice
//! from now on), `style <name> [cmd]`, `more <times>`, `all`, `tile <round> <tile>`, `like <round> <tile>`, `wish <hue|any> <wild>`,
//! `many <count>` (a collection with so many of the pictures), `empty` (a library with nothing in it), `gone` (a photo that isn't here
//! any more), `displays <count> [own]`, `tell`.

use std::{cell::Cell, rc::Rc};

use freshcoat_kit::{Hue, PhotoBase, PhotoBaseSource, Recipe};
use freshcoat_model::{Images, Navigator, Route, WallpaperModel, fixtures, fixtures::Fixture, page_frame};
use freshcoat_styles::StylesPage;
use freshcoat_ui::{lab, page, poster};
use gpui::{App, AppContext, Context, Entity, IntoElement, ParentElement, Render, Styled, Window, div};

/// Shows the page the navigator is at, as the app does.
struct Lab {
    model: Entity<WallpaperModel>,
    navigator: Entity<Navigator>,
    open: Vec<(u64, Entity<StylesPage>)>,
}

impl Render for Lab {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let pages = self.navigator.read(cx).pages().to_vec();
        self.open.retain(|(id, _)| pages.iter().any(|page| page.id == *id));
        let now = pages.last().expect("there is always a page").clone();
        if !matches!(now.route, Route::Styles(_)) {
            let title = now.route.title(self.model.read(cx));
            let title = div().absolute().inset_0().flex().items_center().justify_center().child(poster(title, 74.0, 118.0));
            return page().child(page_frame(&self.model, &self.navigator, cx).child(title));
        }
        let there = self.open.iter().find(|(id, _)| *id == now.id).map(|(_, page)| page.clone());
        let shown = there.unwrap_or_else(|| {
            let (model, navigator) = (self.model.clone(), self.navigator.clone());
            let made = cx.new(|cx| StylesPage::new(model, navigator, window, cx));
            self.open.push((now.id, made.clone()));
            made
        });
        div().size_full().child(shown)
    }
}

fn numbers(text: &str) -> Vec<f32> {
    text.split_whitespace().filter_map(|part| part.parse().ok()).collect()
}

fn main() {
    if freshcoat_render::answer_try() {
        return;
    }
    lab::run("freshcoat-styles", (1440.0, 900.0), |_, cx| {
        freshcoat_model::init(cx);
        let count = Rc::new(Cell::new(1));
        let shown = count.clone();
        let displays = move || fixtures::displays().into_iter().take(shown.get()).collect();
        let model = Fixture { displays: Rc::new(displays), ..Fixture::default() }.model(cx);
        let navigator = cx.new(Navigator::new);
        navigator.update(cx, |navigator, cx| {
            navigator.open(Route::LIBRARY, cx);
            navigator.open(Route::Styles(Default::default()), cx);
        });
        let lab = cx.new(|cx| {
            cx.observe(&navigator, |_, _, cx| cx.notify()).detach();
            Lab { model: model.clone(), navigator: navigator.clone(), open: Vec::new() }
        });

        type Change = fn(&str, &mut StylesPage, &mut Context<StylesPage>);
        let changes: [(&'static str, Change); 7] = [
            ("seed", |seed, page, _| page.seed(seed.trim().parse().unwrap_or(7))),
            ("style", |name, page, cx| {
                let with = name.strip_suffix(" cmd");
                if !page.pick_style(with.unwrap_or(name), with.is_some(), cx) {
                    eprintln!("{:?}", page.styles());
                }
            }),
            ("more", |times, page, cx| (0..times.trim().parse().unwrap_or(1)).for_each(|_| page.press_more(cx))),
            ("all", |_, page, cx| page.press_all(cx)),
            ("tile", |at, page, cx| {
                if let [round, tile] = numbers(at)[..] {
                    page.press_tile(round as usize, tile as usize, cx);
                }
            }),
            ("like", |at, page, cx| {
                if let [round, tile] = numbers(at)[..] {
                    page.more_like(round as usize, tile as usize, cx);
                }
            }),
            ("wish", |wish, page, cx| {
                let (hue, wild) = wish.split_once(' ').unwrap_or((wish, "0.35"));
                page.wish_for(Hue::named(hue), wild.trim().parse().unwrap_or(0.35), cx);
            }),
        ];
        for (name, change) in changes {
            let lab = lab.clone();
            lab::command(name, cx, move |rest, _, cx: &mut App| {
                if let Some(page) = lab.read(cx).open.last().map(|(_, page)| page.clone()) {
                    page.update(cx, |page, cx| change(rest, page, cx));
                }
            });
        }
        let to = navigator.clone();
        lab::command("open", cx, move |key, _, cx| {
            let route = Route::from_key(key).unwrap_or(Route::LIBRARY);
            to.update(cx, |navigator, cx| {
                navigator.open(Route::Home, cx);
                navigator.open(Route::LIBRARY, cx);
                navigator.open(route, cx);
            });
        });
        let own = model.clone();
        lab::command("many", cx, move |count, _, cx| {
            let count = count.trim().parse().unwrap_or(60);
            own.update(cx, |model, cx| {
                let some: Vec<Recipe> =
                    model.pictures().values().map(|own| own.recipe.clone()).filter(|own| own.shape().is_some()).collect();
                let made: Vec<_> =
                    (0..count).map(|at| (format!("One of many {at}"), some[at % some.len()].clone().with_seed(at as f32))).collect();
                let made = model.add_made(&made, None, "Everything I ever liked", cx);
                eprintln!("{:?}", made.map(|(id, _)| id));
            })
        });
        let own = model.clone();
        lab::command("empty", cx, move |_, _, cx| {
            own.update(cx, |model, cx| {
                let collections: Vec<_> = model.collections().iter().map(|own| own.id.clone()).collect();
                collections.iter().for_each(|id| model.delete_collection(id, cx));
                let pictures: Vec<_> = model.pictures().keys().cloned().collect();
                model.delete_from_library(&pictures, cx);
                model.dismiss_notice(cx);
            })
        });
        let own = model.clone();
        lab::command("gone", cx, move |_, _, cx| {
            own.update(cx, |model, cx| {
                let some = model.pictures().values().find(|own| own.recipe.shape().is_some()).map(|own| own.recipe.clone());
                let photo = Recipe::plain(PhotoBase::new(PhotoBaseSource::File("0000.heic".into())));
                let made = [("Lost at sea".to_owned(), photo), ("Still here".to_owned(), some.expect("a picture"))];
                model.add_made(&made, None, "Half of it", cx);
            })
        });
        let own = model.clone();
        lab::command("displays", cx, move |how, _, cx| {
            count.set(how.split_whitespace().next().and_then(|count| count.parse().ok()).unwrap_or(3));
            own.update(cx, |model, cx| {
                model.refresh(cx);
                if model.state().separate != how.ends_with("own") {
                    model.set_separate(how.ends_with("own"), cx);
                }
                model.dismiss_notice(cx);
            });
        });
        let (own, page) = (model.clone(), lab.clone());
        lab::command("tell", cx, move |_, _, cx| {
            let (count, bytes) = Images::held(cx);
            let model = own.read(cx);
            let notice = model.notice().map(|notice| notice.text.clone());
            println!("held {count} images, {:.1} MB, route {:?}, notice {notice:?}", bytes as f64 / 1e6, navigator.read(cx).current());
            println!("undo {:?}, redo {:?}", model.undo_title(), model.redo_title());
            for own in model.collections() {
                println!("{} {}: {}", own.id, own.name, own.pictures.len());
            }
            if let Some((_, page)) = page.read(cx).open.last() {
                let page = page.read(cx);
                println!("{:?}, {} rounds, own {:?}", page.collection(), page.rounds(), page.own_names());
            }
        });
        let own = model.clone();
        lab::command("undo", cx, move |_, _, cx| _ = own.update(cx, |model, cx| model.undo(cx)));
        let own = model.clone();
        lab::command("redo", cx, move |_, _, cx| _ = own.update(cx, |model, cx| model.redo(cx)));
        lab
    });
}
