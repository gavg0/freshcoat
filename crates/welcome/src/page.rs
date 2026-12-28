mod cut;
mod lab;
mod shades;

use std::time::{Duration, Instant};

use freshcoat_film::Film;
use freshcoat_kit::PixelSize;
use freshcoat_model::{WallpaperModel, notices};
use freshcoat_render::{Card, Face, Passage, Shot, Way};
use freshcoat_ui::{
    Follow, Motion,
    motion::{lerp, smoothstep},
    page,
};
use gpui::{
    App, AppContext, Context, Div, Entity, EventEmitter, FocusHandle, Focusable, InteractiveElement, IntoElement, KeyDownEvent, KeyUpEvent,
    MouseButton, MouseMoveEvent, ParentElement, Render, ScrollDelta, ScrollEvent, SharedString, StatefulInteractiveElement, Styled, Task,
    TouchPhase, WeakEntity, Window, div, prelude::FluentBuilder, px,
};

pub(crate) use self::cut::Cut;
use self::shades::{Scenery, Shades, flat};
use crate::{
    LoginSwitch,
    life::Life,
    mine::Mine,
    place::{Fingers, PAUSE, Place, Scroll},
    press::{HIGH, press},
    scene::{Ask, LAST, SCENES, Said, Tick},
    scenes::{self, AnyScene},
    words::{Scale, Words},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WelcomeDid {
    /// The last scene is on. What is under it can be drawn from here, so it is there when this goes.
    Ending,
    /// It was seen to its end or skipped and turns away from here. What is under it can take the keys.
    Leaving,
    /// Nothing of it can be seen any more.
    Gone,
}

/// A frame that comes later than this doesn't let anything jump: the first ones have a lot to load.
const LONGEST: f32 = 0.1;
/// The words go first, and what is under the introduction gets a moment to draw itself.
const BEFORE_LEAVING: f32 = 0.14;
const TURNS_AWAY: f32 = 1.25;
/// Without a picture there is nothing to turn away: the ground fades.
const FADES: f32 = 0.3;
/// If no frame is drawn any more, it is gone after this all the same.
const GONE: Duration = Duration::from_millis(2400);
/// In a narrower window Skip with its key would lie on the name of the app.
const HAS_ROOM: f32 = 1160.0;
const COMES: Motion = Motion::Ease(0.3);
const GOES: Motion = Motion::Ease(0.16);

struct Leaving {
    since: f32,
    face: Face,
    /// How much of a ground without a picture is still there. None: a picture turns away.
    ground: Option<f32>,
}

pub struct Welcome {
    focus: FocusHandle,
    model: Entity<WallpaperModel>,
    mine: Entity<Mine>,
    scenes: [Box<dyn AnyScene>; SCENES],
    seen: Vec<usize>,
    pub(crate) film: Film,
    cut: Cut,
    last: Shot,
    pub(crate) place: Place,
    words: Words,
    /// The scene they are from.
    teller: usize,
    shades: Shades,
    /// Whether its words are up, and what it has beside the button with them.
    told: [Follow; SCENES],
    label: SharedString,
    button: Follow,
    skip: Follow,
    top: Follow,
    scale: Scale,
    has_begun: bool,
    life: Life,
    leaving: Option<Leaving>,
    /// Looks after a pull that nothing more is heard of.
    pause: Option<Task<()>>,
    began: Instant,
    last_frame: Option<Instant>,
}

impl EventEmitter<WelcomeDid> for Welcome {}

impl Focusable for Welcome {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Welcome {
    pub fn new(model: Entity<WallpaperModel>, login: LoginSwitch, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mine = cx.new(|_| Mine::new(model.clone()));
        let scenes = scenes::all(&model, &mine, &login, window, cx);
        let cache = model.read(cx).cache().clone();
        cx.on_app_quit(|own, cx| {
            own.mine.update(cx, |mine, cx| mine.settle(cx));
            std::future::ready(())
        })
        .detach();
        Self {
            focus: cx.focus_handle(),
            model,
            mine,
            scenes,
            seen: Vec::new(),
            film: Film::new(cache.renderer.clone(), cache.shelf.clone()),
            cut: Cut::default(),
            last: Shot::of(Face::Black),
            place: Place::new(),
            words: Words::default(),
            teller: 0,
            shades: Shades::default(),
            told: [Follow::new(0.0, COMES); SCENES],
            label: SharedString::default(),
            button: Follow::new(0.0, COMES),
            skip: Follow::new(0.0, COMES),
            top: Follow::new(0.0, Motion::Spring { response: 0.6, damping: 1.0 }),
            scale: Scale::new(1440.0, 900.0),
            has_begun: false,
            life: Life::default(),
            leaving: None,
            pause: None,
            began: Instant::now(),
            last_frame: None,
        }
    }

    /// Ends it from outside, as Skip does: a page was asked for from the menu bar.
    pub fn leave(&mut self, cx: &mut Context<Self>) {
        if !self.life.is_here() {
            return;
        }
        self.mine.update(cx, |mine, cx| mine.settle(cx));
        // What was running stands still from here, and that is what turns away.
        let is_running = self.last.passage.is_some();
        if is_running && self.last.face != Face::Clear {
            self.film.catch();
        }
        let face = if is_running { Face::Held } else { self.last.face.clone() };
        let ground = (!self.film.is_there()).then_some(1.0);
        self.leaving = Some(Leaving { since: -BEFORE_LEAVING, face, ground });
        self.live(Life::Leaves, cx);
        cx.spawn(async move |this: WeakEntity<Self>, cx| {
            cx.background_executor().timer(GONE).await;
            this.update(cx, |own, cx| own.live(Life::Gone, cx)).ok();
        })
        .detach();
        cx.notify();
    }

    fn live(&mut self, to: Life, cx: &mut Context<Self>) {
        self.life.go(to).for_each(|did| cx.emit(did));
        if to == Life::Gone {
            self.film.clear(cx);
        }
    }

    fn takes_hands(&self) -> bool {
        self.life.is_here() && self.has_begun
    }

    pub(crate) fn answer(&mut self, ask: Ask, cx: &mut Context<Self>) {
        match ask {
            Ask::Next => self.go_on(cx),
            Ask::Leave => self.leave(cx),
        }
    }

    fn go_on(&mut self, cx: &mut Context<Self>) {
        if !self.takes_hands() {
            return;
        }
        if self.place.going() < LAST || self.place.is_held() {
            self.place.next();
            cx.notify();
        } else if self.place.is_on(LAST) {
            // Whoever presses on quickly wants to get there, not out of here.
            self.leave(cx);
        }
    }

    fn press_key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let key = &event.keystroke;
        if !self.life.is_here() || key.modifiers.modified() {
            return;
        }
        let name = key.key.as_str();
        let is_page = matches!(name, "right" | "down" | "left" | "up" | "enter" | "escape");
        // A key held down would run through all of it.
        if event.is_held {
            return cx.stop_propagation();
        }
        let is_scene = !is_page && self.has_begun && self.scenes[self.place.going()].key(name, cx);
        let is_last = self.place.going() == LAST && !self.place.is_held();
        match name {
            _ if is_scene => cx.notify(),
            "right" | "down" if is_last => {}
            // Whoever presses it for one scene after the other isn't through with the last one before something is picked.
            "space" if is_last && self.button.target() == 0.0 => {}
            "right" | "down" | "enter" | "space" => self.go_on(cx),
            "left" | "up" if self.takes_hands() => {
                self.place.back();
                cx.notify();
            }
            "escape" => self.leave(cx),
            _ if !is_page => return,
            _ => {}
        }
        cx.stop_propagation();
    }

    fn clock(&self) -> f64 {
        self.began.elapsed().as_secs_f64()
    }

    fn scroll(&mut self, event: &ScrollEvent, window: &mut Window, cx: &mut Context<Self>) {
        let scroll = match event.delta {
            ScrollDelta::Lines(lines) => Scroll::Notch([lines.x, lines.y]),
            ScrollDelta::Pixels(points) => {
                let fingers = match event.touch_phase {
                    TouchPhase::Started => Fingers::Down,
                    TouchPhase::Moved => Fingers::Move,
                    TouchPhase::Ended | TouchPhase::Cancelled => Fingers::Up,
                };
                Scroll::Points(fingers, [points.x.into(), points.y.into()])
            }
        };
        let now = self.clock();
        if !self.life.is_here() {
            // It is already what lies under it that is scrolled, but not by what is left of a gesture up here.
            if self.place.trails(scroll, now) {
                cx.stop_propagation();
            }
            return;
        }
        cx.stop_propagation();
        if !self.takes_hands() || self.scenes[self.place.going()].is_held(cx) {
            return;
        }
        self.place.scroll(scroll, window.viewport_size().height.into(), now);
        self.pause = self.place.is_held().then(|| {
            cx.spawn(async move |this: WeakEntity<Self>, cx| {
                cx.background_executor().timer(Duration::from_secs_f64(PAUSE)).await;
                this.update(cx, |own, cx| {
                    let now = own.clock();
                    if own.place.pause(now) {
                        cx.notify();
                    }
                })
                .ok();
            })
        });
        cx.notify();
    }

    fn point(&mut self, event: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.takes_hands() {
            let now = self.clock();
            if self.place.let_go(now) {
                cx.notify();
            }
            self.scenes[self.place.going()].point(Some(event.position), cx);
        }
    }

    /// Everything a frame further, and a wish for the next one if something isn't there yet.
    fn step(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let now = Instant::now();
        let dt = self.last_frame.replace(now).map_or(0.0, |last| now.saturating_duration_since(last).as_secs_f32()).min(LONGEST);
        let view = window.viewport_size();
        self.scale = Scale::new(f32::from(view.width).max(1.0), f32::from(view.height).max(1.0));
        self.has_begun |= self.film.is_there() || self.film.has_failed();
        if self.has_begun && self.life.is_here() {
            self.place.step(dt);
        }
        let at = self.place.at();
        let here = (at as usize).min(LAST);
        let seen: Vec<usize> = (here..=if at > here as f32 { here + 1 } else { here }).collect();
        let before = std::mem::replace(&mut self.seen, seen.clone());
        for scene in before.iter().copied().filter(|scene| !seen.contains(scene)) {
            self.scenes[scene].leave(cx);
        }
        let is_here = self.life.is_here() && self.has_begun;
        let mut said: Vec<(usize, Said)> = Vec::with_capacity(2);
        let mut ticks: Vec<Tick> = Vec::with_capacity(2);
        for &scene in &seen {
            if !before.contains(&scene) {
                self.scenes[scene].enter(at > scene as f32, window, cx);
            }
            let tick = Tick {
                dt,
                view,
                off: at - scene as f32,
                is_told: is_here && self.place.is_told(scene),
                is_on: is_here && self.place.is_on(scene),
                is_leaving: !self.life.is_here(),
            };
            said.push((scene, self.scenes[scene].step(&tick, window, cx)));
            ticks.push(tick);
        }
        let pace = said.iter().zip([1.0 - (at - here as f32), at - here as f32]).map(|((_, said), much)| said.pace * much).sum::<f32>();
        let shot = self.shot(at, &said, dt, cx);
        let pixels = view.map(|side| (f32::from(side) * window.scale_factor()).round() as u32);
        self.film.step(shot, pace, PixelSize::new(pixels.width, pixels.height), dt, window, cx);
        self.tell(&said, &ticks, dt, cx);

        if self.place.is_on(LAST) && is_here {
            self.live(Life::Ends, cx);
        }
        let is_moving = !self.has_begun
            || self.place.is_moving() && !self.place.is_held()
            || self.leaving.is_some()
            || said.iter().any(|(_, said)| said.is_moving)
            || self.words.is_moving()
            || [&self.button, &self.skip, &self.top].into_iter().chain(&self.told).any(Follow::is_moving);
        if is_moving && self.life != Life::Gone {
            window.request_animation_frame();
        }
    }

    fn shot(&mut self, at: f32, said: &[(usize, Said)], dt: f32, cx: &mut Context<Self>) -> Shot {
        if let Some(leaving) = &mut self.leaving {
            leaving.since += dt;
            if self.film.has_failed() {
                leaving.ground.get_or_insert(1.0);
            }
            if let Some(ground) = &mut leaving.ground {
                if leaving.since > 0.0 {
                    *ground = (*ground - dt / FADES).max(0.0);
                }
                if *ground <= 0.0 {
                    self.live(Life::Gone, cx);
                }
                return Shot::of(Face::Black);
            }
            let gone = (leaving.since / TURNS_AWAY).clamp(0.0, 1.0);
            let passage = Passage { to: Face::Clear, way: Way::Glass, done: smoothstep(0.0, 1.0, gone), at: [0.5, 0.5] };
            let left = 1.0 - smoothstep(0.0, 0.12, leaving.since + BEFORE_LEAVING);
            let cards = self.last.cards.iter().map(|card| Card { shown: card.shown * left, ..card.clone() }).collect();
            let shot = Shot { passage: Some(passage), bend: self.last.bend, cards, ..Shot::of(leaving.face.clone()) };
            if gone >= 1.0 {
                self.live(Life::Gone, cx);
            }
            return shot;
        }
        let scenes = &self.scenes;
        let mut shot = self.cut.shot(at, said, |scene, before, done| scenes[scene].arrive(before, done, cx));
        shot.cards = said.iter().flat_map(|(scene, _)| scenes[*scene].cards(cx)).collect();
        if self.cut.catches {
            self.film.catch();
        }
        self.last = shot.clone();
        shot
    }

    /// How much of what is behind everything is there.
    pub(crate) fn ground(&self) -> f32 {
        self.leaving.as_ref().and_then(|leaving| leaving.ground).unwrap_or(1.0)
    }

    /// The words, the button and the shades, for what the scenes say now.
    fn tell(&mut self, said: &[(usize, Said)], ticks: &[Tick], dt: f32, cx: &mut Context<Self>) {
        let told = said.iter().zip(ticks).find(|(_, tick)| tick.is_told).map(|((scene, said), _)| (*scene, said));
        for (scene, follow) in self.told.iter_mut().enumerate() {
            let is_told = told.is_some_and(|(own, _)| own == scene);
            follow.to_with(f32::from(is_told), if is_told { COMES } else { GOES });
            follow.step(dt);
        }
        match told {
            Some((scene, said)) => {
                self.teller = scene;
                let note = self.scenes[scene].note(cx);
                self.words.say(&said.title, note.as_ref(), Some(&said.line), said.top);
            }
            None => self.words.say(&[], None, None, 0.0),
        }
        if let Some(next) = self.scenes.get(self.place.going() + 1).filter(|_| told.is_some() && !self.words.is_moving()) {
            let (title, line) = next.first_words(cx);
            self.words.prepare(title, next.note(cx), line);
        }
        self.words.step(dt);

        let is_here = self.takes_hands();
        // The button stays where it is while the pictures change: whoever wants to get on finds it under the pointer.
        let going = said.iter().find(|(scene, _)| *scene == self.place.going()).map(|(_, said)| said);
        if let Some(button) = going.and_then(|said| said.button.clone()) {
            self.label = button;
        }
        let has_button = is_here && going.map_or(self.button.target() > 0.0, |said| said.button.is_some());
        self.button.to_with(f32::from(has_button), if has_button { COMES } else { GOES });
        let skips = is_here && !(self.place.going() == LAST && going.is_some_and(|said| said.button.is_some()));
        self.skip.to_with(f32::from(skips), if skips { COMES } else { GOES });
        if let Some(said) = going {
            self.top.to(said.top);
        }
        [&mut self.button, &mut self.skip, &mut self.top].into_iter().for_each(|follow| _ = follow.step(dt));

        let scenery = said.iter().map(|(scene, _)| {
            let own = &self.scenes[*scene];
            Scenery { scene: *scene, rooms: own.rooms(cx), strips: own.strips(cx), told: self.told[*scene].at() }
        });
        let scenery: Vec<Scenery> = scenery.collect();
        self.shades.is_split = self.last.passage.as_ref().is_some_and(|passage| passage.way == Way::Coat);
        self.shades.step(&self.film, self.scale, self.words.rooms(self.scale), self.teller, &scenery, dt);
        self.words.write_in(self.shades.ink());
    }

    fn buttons(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let own = cx.weak_entity();
        let beside = (0..SCENES).filter(|scene| self.seen.contains(scene)).max_by(|a, b| self.told[*a].at().total_cmp(&self.told[*b].at()));
        let beside = beside.filter(|scene| self.told[*scene].at() > 0.0).and_then(|scene| {
            let shown = self.told[scene].at();
            self.scenes[scene].beside(window, cx).map(|beside| div().opacity(shown).child(beside))
        });
        let (shown, is_quiet) = (self.button.at(), self.scenes[self.place.going()].is_quiet(cx));
        let main = press("on", self.label.clone()).key("return").main().quiet(is_quiet);
        let main = main.on_click(move |_, cx| _ = own.update(cx, |own, cx| own.go_on(cx)));
        // What lies under them takes clicks anywhere.
        div()
            .block_mouse_except_scroll()
            .absolute()
            .right(px(self.scale.side()))
            .bottom(px(self.scale.beside_line(HIGH)))
            .flex()
            .items_center()
            .gap(px(10.0))
            .children(beside)
            .when(shown > 0.0, |el| el.child(div().opacity(shown).child(main)))
    }

    fn skip(&self, cx: &mut Context<Self>) -> Option<Div> {
        let (shown, own) = (self.skip.at(), cx.weak_entity());
        let skip = press("skip", "Skip").small();
        let skip = if self.scale.width < HAS_ROOM { skip } else { skip.key("esc") };
        let skip = skip.on_click(move |_, cx| _ = own.update(cx, |own, cx| own.leave(cx)));
        let top = lerp(20.0, 14.0, (self.top.at() / 30.0).min(1.0)) + self.top.at();
        let place = div().block_mouse_except_scroll().absolute().right(px(20.0)).top(px(top)).opacity(shown);
        // It lies where the window is dragged and a second click zooms it.
        let place = place.on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());
        (shown > 0.0).then(|| place.child(skip))
    }
}

impl Render for Welcome {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.step(window, cx);
        let (scale, is_here) = (self.scale, self.life.is_here());
        let shades: Vec<Div> = self.shades.elements(&flat(&self.last.cards, scale)).collect();
        let views: Vec<_> = self.seen.iter().map(|scene| div().absolute().inset_0().child(self.scenes[*scene].view())).collect();
        let words: Vec<Div> = self.words.elements(scale).collect();
        let (buttons, skip) = (self.buttons(window, cx), self.skip(cx));
        page()
            .id("welcome")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::press_key))
            .on_key_up(cx.listener(|own, event: &KeyUpEvent, _, cx| {
                own.scenes[own.place.going()].key_up(&event.keystroke.key, cx);
                cx.notify();
            }))
            .on_scroll(cx.listener(Self::scroll))
            .on_mouse_move(cx.listener(Self::point))
            .on_hover(cx.listener(|own, is_over: &bool, _, cx| {
                if !is_over {
                    own.scenes[own.place.going()].point(None, cx);
                }
            }))
            .overflow_hidden()
            .child(self.film.element().opacity(self.ground()))
            .children(shades)
            .children(views)
            .children(words)
            .child(buttons)
            .children(skip)
            .when(is_here, |el| el.child(notices(&self.model, 120.0 * scale.unit)))
    }
}
