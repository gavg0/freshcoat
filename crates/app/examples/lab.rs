//! The whole app on a fixture library, without a menu bar item and without a Dock icon of its own.
//!
//! Commands besides the usual ones: `go <route key>`, `ask skip|settings|export`, `login off|on|approval|unknown|refuse`,
//! `files <path>|<path>`, `pack <path>|<id>|<id>` (writes a .freshcoat file with these collections or pictures), `menu` (prints what the menu bar item would show), `board <png> [light] [empty]` (draws its upper part, `empty` before its pictures are there), `set <collection> [display]`, `each 1|0` (each display its own), `can` (prints what the menu bar at the top
//! offers), `act <Action>` (what a row of it does), `agents on|off` (then `<lab> --agent` with this library in FRESHCOAT_SUPPORT_DIR is one), `undo` (its Edit > Undo), `deleted 8` (so many pictures and a collection were deleted in the last weeks), `glyph <png>`, `alone`.
//! The lock screen's are in `lab/lock_screen.rs`, the ones about a newer version in `lab/updates.rs`.
//! `FRESHCOAT_LAB_START=first` starts like a new Mac: nothing is set, no place was chosen and the introduction comes first.
//! `visiting` starts as if it ran from the disk image. `FRESHCOAT_LAB_PROGRAM` is where it says that it lies.

#[path = "lab/lock_screen.rs"]
mod lock_screen;
#[path = "lab/updates.rs"]
mod updates;

use std::{cell::Cell, path::PathBuf, rc::Rc, time::Duration};

use bezel::ui::input as field;
use freshcoat::{
    actions::{Back, CloseWindow, GoHome, SkipOnce},
    ask::{Ask, Asks},
    menu_bar::{self, Entry},
    only_one::{Claim, OnlyOne},
    root::Root,
    settings::{Outside, login::Login},
    shell,
};
use freshcoat_agent::Agents;
use freshcoat_desktop::{LoginItemStatus, PlaceHit, PlaceSearch, now};
use freshcoat_kit::{Picture, Place, Showing, WallpaperCollection, WallpaperFolder};
use freshcoat_model::{Navigator, Route, fixtures::Fixture};
use freshcoat_ui::{lab, sound::Silence};
use gpui::{AppContext, Global};

struct Pretend {
    status: Cell<LoginItemStatus>,
    refuses: Cell<bool>,
}

impl Login for Pretend {
    fn status(&self) -> LoginItemStatus {
        self.status.get()
    }
    fn set(&self, on: bool) -> Result<(), String> {
        if self.refuses.get() {
            return Err("Operation not permitted".into());
        }
        self.status.set(if on { LoginItemStatus::On } else { LoginItemStatus::Off });
        Ok(())
    }
    fn open_list(&self) {
        println!("would open Login Items");
    }
}

struct Kept(#[allow(dead_code)] gpui::Entity<Navigator>);
impl Global for Kept {}

fn main() {
    if freshcoat_render::answer_try() || freshcoat_agent::answer(&WallpaperFolder::live().root) {
        return;
    }
    lab::run("Freshcoat", (1440.0, 900.0), |window, cx| {
        freshcoat_model::init(cx);
        let starts = |how: &str| std::env::var("FRESHCOAT_LAB_START").is_ok_and(|start| start == how);
        let (first, visits) = (starts("first"), starts("visiting"));
        let fixture = if first { Fixture { showing: None, place: None, ..Fixture::default() } } else { Fixture::default() };
        let driver = fixture.driver.clone();
        let model = fixture.model(cx);
        let (rest, open) = lock_screen::install(&model, &driver, cx);
        if !first {
            model.update(cx, |model, cx| model.end_introduction(cx));
        }
        let updater = Rc::new(updates::Pretend::new(cx));
        let login = Rc::new(Pretend { status: Cell::new(LoginItemStatus::Off), refuses: Cell::new(false) });
        let silence = Rc::new(Cell::new(None));
        let timer = cx.background_executor().clone();
        cx.set_global(Outside {
            login: login.clone(),
            find: Rc::new(move |name| {
                let (name, wait) = (name.to_owned(), timer.timer(Duration::from_millis(700)));
                Box::pin(async move {
                    wait.await;
                    let hit = |name: &str, region: &str, lat, long| PlaceHit { place: Place::new(name, lat, long), region: region.into() };
                    match name.to_lowercase().as_str() {
                        "lisbon" => PlaceSearch::Found(vec![hit("Lisbon", "Portugal", 38.72, -9.14)]),
                        "tokyo" => PlaceSearch::Found(vec![hit("Tokyo", "Japan", 35.68, 139.69)]),
                        "portland" => PlaceSearch::Found(vec![
                            hit("Portland", "Oregon, United States", 45.52, -122.68),
                            hit("Portland", "Maine, United States", 43.66, -70.26),
                        ]),
                        _ => PlaceSearch::Failed(format!("No city called {name} was found.")),
                    }
                })
            }),
            rest,
            open,
            updates: updater.clone(),
            start_over: Rc::new(|| {
                println!("would throw everything away");
                Err(std::io::Error::other("this is a lab"))
            }),
            sounds: None,
            silence: {
                let silence = silence.clone();
                Rc::new(move || now(silence.get()))
            },
            program: std::env::var_os("FRESHCOAT_LAB_PROGRAM")
                .unwrap_or("/Applications/Freshcoat.app/Contents/MacOS/Freshcoat".into())
                .into(),
            is_visiting: visits,
        });
        let (asks, heard) = Asks::new();
        let library = model.read(cx).folder.root.clone();
        let only = OnlyOne::claim(&library, false).ok().and_then(|claim| if let Claim::Mine(only) = claim { Some(only) } else { None });
        let agents = (!visits).then(|| cx.new(|cx| Agents::new(model.clone(), cx)));
        shell::install(model.clone(), agents, asks.clone(), heard, (None, only, None), cx);
        model.update(cx, |model, cx| model.page_opened(cx));
        let navigator = cx.global::<shell::Shell>().navigator.clone();
        updates::install(updater, cx);

        lab::command("go", cx, {
            let navigator = navigator.clone();
            move |key, _, cx| match Route::from_key(key) {
                Some(route) => navigator.update(cx, |navigator, cx| navigator.open(route, cx)),
                None => println!("no page {key}"),
            }
        });
        lab::command("ask", cx, {
            let (asks, model) = (asks.clone(), model.clone());
            move |what, _, cx| match what {
                "skip" => asks.tell(Ask::Skip),
                "stay" => asks.tell(Ask::Stay),
                "on" => asks.tell(Ask::GoOn),
                "now" => asks.tell(Ask::BackToNow),
                "back" => {
                    if let Some(to) = model.read(cx).back() {
                        asks.tell(Ask::GoBack(to))
                    }
                }
                "settings" => asks.tell(Ask::ToggleSettings),
                "export" => asks.tell(Ask::ExportAll),
                _ => println!("no ask {what}"),
            }
        });
        lab::command("login", cx, move |what, window, _| {
            login.refuses.set(what == "refuse");
            login.status.set(match what {
                "on" => LoginItemStatus::On,
                "approval" => LoginItemStatus::NeedsApproval,
                "unknown" => LoginItemStatus::Unknown,
                _ => LoginItemStatus::Off,
            });
            window.refresh();
        });
        lab::command("silence", cx, move |why, _, _| {
            silence.set(match why {
                "mac" => Some(Silence::Mac),
                "airplay" => Some(Silence::AirPlay),
                _ => None,
            })
        });
        lab::command("agents", cx, {
            let model = model.clone();
            move |what, _, cx| model.update(cx, |model, cx| model.set_lets_agents_in(what == "on", cx))
        });
        lab::command("alone", cx, {
            let model = model.clone();
            move |_, _, cx| model.update(cx, |model, cx| model.stop(cx))
        });
        lab::command("menu", cx, {
            let model = model.clone();
            move |_, _, cx| {
                let line = |row: menu_bar::Row| {
                    println!(
                        "menu {} {} | {} -> {:?}",
                        if row.is_on { "*" } else { " " },
                        row.title,
                        row.detail.unwrap_or_default(),
                        row.act
                    )
                };
                for entry in menu_bar::entries(model.read(cx), &Default::default()) {
                    match entry {
                        Entry::Line => println!("menu ----"),
                        Entry::Board(board) => {
                            let parts = [("now", board.cards), ("can", board.buttons), ("set", board.tiles)];
                            for (part, rows) in parts.into_iter().chain([("all", board.all.into_iter().collect())]) {
                                println!("menu [{part}]");
                                rows.into_iter().for_each(line);
                            }
                        }
                        Entry::Row(row) => line(row),
                        Entry::More(row, rows) => {
                            println!("menu   {} >", row.title);
                            rows.into_iter().for_each(line);
                        }
                    }
                }
            }
        });
        lab::command("board", cx, {
            let model = model.clone();
            move |what, _, cx| {
                let (file, how) = what.split_once(' ').unwrap_or((what, ""));
                let (is_dark, has_pictures) = (!how.contains("light"), !how.contains("empty"));
                if let Err(problem) = menu_bar::photograph_board(model.read(cx), is_dark, has_pictures, std::path::Path::new(file)) {
                    println!("no board: {problem}");
                }
            }
        });
        lab::command("set", cx, {
            let model = model.clone();
            move |what, _, cx| {
                let (id, display) = what.split_once(' ').map_or((what, None), |(id, at)| (id, at.parse::<usize>().ok()));
                model.update(cx, |model, cx| {
                    let on = display.and_then(|at| Some(model.displays().get(at)?.id.clone()));
                    model.put_on(Showing::Collection(id.to_owned()), on.as_deref(), cx);
                });
            }
        });
        lab::command("each", cx, {
            let model = model.clone();
            move |on, _, cx| model.update(cx, |model, cx| model.set_separate(on == "1", cx))
        });
        lab::command("can", cx, |_, window, cx| {
            let entries: [(&str, &dyn gpui::Action); 5] =
                [("back", &Back), ("skip", &SkipOnce), ("home", &GoHome), ("undo", &field::Undo), ("close", &CloseWindow)];
            let can = entries.into_iter().filter(|(_, action)| window.is_action_available(*action, cx)).map(|(name, _)| name);
            println!("can {}", can.collect::<Vec<_>>().join(", "));
        });
        lab::command("deleted", cx, {
            let model = model.clone();
            move |many, _, cx| {
                model.update(cx, |model, cx| {
                    let many = many.parse().unwrap_or(8);
                    let mut pictures: Vec<_> = model.pictures().values().cloned().collect();
                    pictures.sort_by(|a, b| a.name.cmp(&b.name));
                    let collection = model.collections().last().cloned();
                    let days = |i: usize| Some(freshcoat_kit::now() - jiff::Span::new().hours(4 + 70 * i as i64));
                    for (i, picture) in pictures.into_iter().take(many).enumerate() {
                        model.save_picture(&Picture { deleted_at: days(i % 10), ..picture }, cx);
                    }
                    if let Some(collection) = collection.filter(|_| many > 1) {
                        model.save_collection(&WallpaperCollection { deleted_at: days(2), ..collection }, cx);
                    }
                });
            }
        });
        lab::command("pack", cx, {
            let model = model.clone();
            move |what, _, cx| {
                let mut what = what.split('|').map(str::to_owned);
                let file = PathBuf::from(what.next().unwrap_or_default());
                let (collections, pictures) = what.partition(|id| model.read(cx).collection(id).is_some());
                model.update(cx, |model, cx| model.export_to(file, pictures, collections, cx).detach());
            }
        });
        lab::command("act", cx, |name, window, cx| match cx.build_action(&format!("freshcoat::{name}"), None) {
            Ok(action) => window.dispatch_action(action, cx),
            Err(_) => println!("no action {name}"),
        });
        lab::command("undo", cx, |_, window, cx| window.dispatch_action(Box::new(field::Undo), cx));
        lab::command("glyph", cx, |file, _, _| {
            if let Err(problem) = menu_bar::photograph(std::path::Path::new(file)) {
                println!("no glyph: {problem}");
            }
        });
        cx.set_global(Kept(navigator.clone()));
        let root = cx.new(|cx| Root::new(model, navigator, window, cx));
        lab::command("files", cx, {
            let root = root.clone();
            move |files, _, cx| {
                let files: Vec<PathBuf> = files.split('|').map(PathBuf::from).collect();
                root.update(cx, |root, cx| root.bring_in(files, cx));
            }
        });
        root
    });
}
