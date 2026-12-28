//! A wall alone, as Home or as the Library hangs it.
//!
//! Commands besides the usual ones: `face home|library`, `scene usual|own|few|many|empty` (a library of its own), `only 0|1|2`,
//! `hue <0-7>` (the same one again takes it back), `pick <index>`, `dark 0|1`, `separate 0|1`, `on <index>`.

use std::{cell::Cell, rc::Rc};

use freshcoat_kit::{Dice, Mode, Showing, ShuffleOptions, Shuffler, Size};
use freshcoat_model::{Navigator, WallpaperModel, fixtures::Fixture};
use freshcoat_ui::{lab, page};
use freshcoat_wall::{
    Bands, Did, Face, HUES, Hung, Only, Piece, Rows, Sight, Wall,
    parts::{Scroll, pt},
};
use gpui::{
    App, AppContext, Context, Entity, FocusHandle, InteractiveElement, IntoElement, MouseButton, ParentElement, Render,
    StatefulInteractiveElement, Styled, Window, div,
};

struct Lab {
    model: Entity<WallpaperModel>,
    wall: Entity<Wall>,
    face: Face,
    focus: FocusHandle,
    scroll: Scroll,
    is_dark: Rc<Cell<bool>>,
    hung: Option<Rc<Hung>>,
}

const TOP: f64 = 60.0;
const SIDE: f64 = 36.0;

impl Lab {
    fn new(scene: &str, face: Face, cx: &mut Context<Self>) -> Self {
        let fixture = Fixture { has_samples: std::env::var_os("FRESHCOAT_LAB_STARTERS").is_none(), ..Fixture::default() };
        let model = fixture.model(cx);
        model.update(cx, |model, cx| set_scene(scene, model, cx));
        let (navigator, focus) = (cx.new(Navigator::new), cx.focus_handle());
        let wall = cx.new(|cx| Wall::new(face, &model, &navigator, &focus, cx));
        wall.update(cx, |wall, _| wall.seed(7));
        cx.observe(&wall, |_, _, cx| cx.notify()).detach();
        cx.subscribe(&wall, |_, wall, did, cx| {
            println!("{did:?}");
            if let Did::Pick(showing) = did {
                wall.update(cx, |wall, cx| match showing {
                    Showing::Picture(id) if wall.picked.is_none() => wall.open_look(&id.clone(), false, cx),
                    _ => wall.picked = Some(showing.clone()),
                });
            }
        })
        .detach();
        Self { model, wall, face, focus, scroll: Scroll::default(), is_dark: fixture.is_dark, hung: None }
    }
}

fn set_scene(scene: &str, model: &mut WallpaperModel, cx: &mut Context<WallpaperModel>) {
    let fresh = |count: usize| Shuffler::recipes(count, &ShuffleOptions::default(), &mut Dice::new(7));
    let mut keep = |count: usize, model: &mut WallpaperModel| -> Vec<String> {
        fresh(count).iter().map(|recipe| model.keep(recipe, None, None, cx).id).collect()
    };
    match scene {
        "own" => {
            let ids = keep(26, model);
            model.new_collection("Desk blues", ids[..9].to_vec(), Mode::Interval, cx);
            model.new_collection("Evenings with a name that is far too long for it", ids[9..10].to_vec(), Mode::Sun, cx);
            model.new_collection("Two", ids[11..13].to_vec(), Mode::Single, cx);
            model.new_collection("Still empty", Vec::new(), Mode::Interval, cx);
        }
        "many" => _ = keep(300, model),
        "few" | "empty" => {
            let all: Vec<_> = model.collections().iter().map(|one| one.id.clone()).collect();
            all.iter().for_each(|id| model.delete_collection(id, cx));
            let all: Vec<_> = model.pictures().keys().skip(if scene == "few" { 3 } else { 0 }).cloned().collect();
            model.delete_from_library(&all, cx);
        }
        _ => {}
    }
}

impl Render for Lab {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let room = window.viewport_size();
        let size = Size::new(f32::from(room.width).into(), f32::from(room.height).into());
        let width = size.width - SIDE * 2.0;
        let wall = self.wall.read(cx);
        let (covers, items) = (wall.shelf.covers(&wall.memory.filter), wall.shelf.items(&wall.memory.filter));
        let hung = Rc::new(match self.face {
            Face::Home => Bands::new(width).hang(covers, items),
            Face::Library => {
                let (large, small) = (Rows::covers(width), Rows::pictures(width));
                let top = large.height(covers.len()) + 60.0;
                let covers = covers.into_iter().enumerate().map(|(at, cover)| (Piece::Collection(cover), large.place(at)));
                let items = items.into_iter().enumerate().map(|(at, item)| {
                    let place = small.place(at);
                    (Piece::Picture(item), freshcoat_kit::Rect { y: place.y + top, ..place })
                });
                Hung::new(covers.chain(items).collect())
            }
        });
        let end = TOP + hung.height + 48.0 - size.height;
        // The first one that stays keeps its place.
        let y = self.scroll.y() - TOP;
        if let Some(before) = self.hung.replace(hung.clone())
            && before.pieces.len() != hung.pieces.len()
            && y > 0.0
            && let Some(down) = before.keeps(&hung, y, y + size.height)
        {
            let down = (self.scroll.y() + down).clamp(0.0, end.max(0.0)) - self.scroll.y();
            self.scroll.shift(down);
            self.wall.update(cx, |wall, _| wall.shift(down));
        }
        self.scroll.step(window);
        self.scroll.hold(end);
        let scroll = &mut self.scroll;
        self.wall.update(cx, |wall, cx| {
            wall.hang(hung.clone());
            wall.scroll_at_edges(scroll, end, window, cx);
        });
        let sight = Sight { at: (SIDE, TOP - self.scroll.y()), window: size, covered: 0.0 };
        let (pieces, drawn, large, bar) = self.wall.update(cx, |wall, cx| {
            (wall.pieces(sight, window, cx), wall.drawn(window, cx), wall.large(size, window, cx), wall.bar(size, window, cx))
        });
        let wall = self.wall.clone();
        let place = div().absolute().left(pt(SIDE)).top(pt(TOP)).w(pt(width)).h(pt(hung.height)).children(pieces).children(drawn);
        page()
            .bg(freshcoat_ui::ground())
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|own, event: &gpui::KeyDownEvent, _, cx| {
                if let Some(key) = freshcoat_wall::Key::of(&event.keystroke) {
                    own.wall.update(cx, |wall, cx| wall.press(key, event.is_held, cx));
                }
            }))
            .child(
                div()
                    .id("scroll")
                    .absolute()
                    .inset_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll.handle)
                    .on_scroll(cx.listener(|own, _, _, cx| {
                        own.scroll.stop();
                        cx.notify();
                    }))
                    .on_mouse_down(MouseButton::Left, move |event, _, cx| wall.update(cx, |wall, _| wall.begin_drawing(event)))
                    .child(div().relative().w_full().h(pt(TOP + hung.height + 48.0)).child(place)),
            )
            .children(bar)
            .children(large)
            .child(freshcoat_model::notices(&self.model, 0.0))
    }
}

fn main() {
    lab::run("freshcoat-wall", (1728.0, 1080.0), |_, cx| {
        freshcoat_model::init(cx);
        let page = cx.new(|cx| Lab::new("usual", Face::Home, cx));
        let on = |name: &'static str, cx: &mut App, f: fn(&mut Lab, &str, &mut Context<Lab>)| {
            let own = page.clone();
            lab::command(name, cx, move |text, _, cx| {
                own.update(cx, |own, cx| {
                    f(own, text, cx);
                    cx.notify();
                })
            });
        };
        on("face", cx, |own, face, cx| *own = Lab::new("own", if face == "home" { Face::Home } else { Face::Library }, cx));
        on("scene", cx, |own, scene, cx| *own = Lab::new(scene, own.face, cx));
        on("only", cx, |own, at, cx| {
            own.wall.update(cx, |wall, _| wall.memory.filter.only = Only::ALL[at.parse::<usize>().unwrap_or(0).min(2)])
        });
        on("hue", cx, |own, at, cx| {
            let hue = at.parse::<usize>().ok().and_then(|at| HUES.get(at).copied());
            own.wall.update(cx, |wall, _| wall.memory.filter.hue = hue.filter(|_| wall.memory.filter.hue != hue));
        });
        on("pick", cx, |own, at, cx| {
            let picked = at.parse::<usize>().ok().and_then(|at| Some(own.hung.as_ref()?.pieces.get(at)?.0.showing()));
            own.wall.update(cx, |wall, _| wall.picked = picked);
        });
        on("on", cx, |own, at, cx| {
            let showing = at.parse::<usize>().ok().and_then(|at| Some(own.hung.as_ref()?.pieces.get(at)?.0.showing()));
            own.model.update(cx, |model, cx| showing.map(|showing| model.put_on(showing, None, cx)));
        });
        on("dark", cx, |own, on, cx| {
            own.is_dark.set(on == "1");
            own.model.update(cx, |model, cx| model.refresh(cx));
        });
        on("separate", cx, |own, on, cx| own.model.update(cx, |model, cx| model.set_separate(on == "1", cx)));
        page
    });
}
