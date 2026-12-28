use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

use freshcoat_kit::{Base, DisplayInfo, PhotoBaseSource, PixelSize, Rect, Size, Tray};
use freshcoat_model::{LiveView, Navigator, PhotoInHand, Route, WallpaperModel, page_frame, tip_on};
use freshcoat_ui::{FADE, Follow, Presence, ground, page, poster, sans, shadow};
use gpui::{
    App, AppContext, Context, Entity, ExternalPaths, FocusHandle, InteractiveElement, IntoElement, MouseButton, ParentElement, Render,
    Styled, Task, Window, div, prelude::FluentBuilder, px,
};

use crate::{
    desk,
    editor::{Hand, Selection, StudioEditor},
    hand::{AROUND, Held, PAGE, Panels, bind},
    hold::Back,
    kept::Tried,
    layers::LayersState,
    options::tray_of,
    plan::{Plan, Travel},
    pull::watch,
    settings::SettingsState,
    soft::Soft,
    text_stage::{CORNER, StageState},
    tray::TrayState,
    writer::Writer,
};

/// One picture, its layers and every setting: the picture over the whole window with three panels floating on it.
pub struct StudioPage {
    pub(crate) model: Entity<WallpaperModel>,
    pub(crate) navigator: Entity<Navigator>,
    pub(crate) editor: Entity<StudioEditor>,
    pub(crate) live: Entity<LiveView>,
    soft: Entity<Soft>,
    pub(crate) focus: FocusHandle,
    /// Gone with Tab, and only the picture is left.
    pub(crate) panels: Presence,
    hint: Presence,
    hinting: Option<Task<()>>,
    dropping: Presence,
    travel: Travel,
    /// The display the picture is shown whole for. None: it fills the window.
    pub(crate) looks_at: Option<String>,
    /// The display words are placed on.
    pub(crate) stage_display: Option<String>,
    /// What the mouse holds.
    pub(crate) held: Option<Held>,
    /// The mouse is down since that many runs of the editor.
    pub(crate) pressed: Option<usize>,
    pub(crate) back: Option<Back>,
    /// The selection of the last change, to know another one.
    selected: Selection,
    /// The names of the displays under the stage fade with it.
    switch: Follow,
    pub(crate) offer: Presence,
    pub(crate) kept_at: Option<Instant>,
    pub(crate) tried: Tried,
    pub(crate) layers: LayersState,
    pub(crate) tray: TrayState,
    pub(crate) settings: SettingsState,
    pub(crate) stage: StageState,
    /// Dropped here. Their videos are made for as long as the Studio is open.
    brought: Vec<PhotoInHand>,
    has_left: bool,
}

impl StudioPage {
    /// Opens `model.draft`, or goes on with what the Studio was at. The page expects to live for as long as its route is on
    /// the navigator's stack.
    pub fn new(model: Entity<WallpaperModel>, navigator: Entity<Navigator>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        bind(cx);
        let desk::Work { editor, live } = desk::open(&model, cx);
        cx.observe(&model, |own, _, cx| {
            own.follow_try_on(cx);
            cx.notify();
        })
        .detach();
        cx.observe(&live, |_, _, cx| cx.notify()).detach();
        cx.observe(&editor, Self::changed).detach();
        cx.observe(&navigator, |own, navigator, cx| {
            let pages = navigator.read(cx).pages();
            let is_open = pages.iter().any(|page| page.route == Route::Studio);
            let is_shown = pages.last().is_some_and(|page| page.route == Route::Studio);
            if !is_shown {
                own.offer.show(false);
                own.leave(is_open, cx);
            }
        })
        .detach();
        cx.on_release(|own, cx| own.leave(false, cx)).detach();
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let (selected, tray) = {
            let own = editor.read(cx);
            (own.selection(), tray_of(own.selection(), own.recipe()))
        };
        let own = Self {
            soft: cx.new(|_| Soft::new(&model)),
            model,
            navigator,
            editor,
            live,
            focus,
            panels: Presence::new(true, FADE),
            hint: Presence::new(false, FADE),
            hinting: None,
            dropping: Presence::new(false, FADE),
            travel: Travel::new(),
            looks_at: None,
            stage_display: None,
            held: None,
            pressed: None,
            back: None,
            selected,
            switch: Follow::new(0.0, FADE),
            offer: Presence::new(false, FADE),
            kept_at: None,
            tried: None,
            layers: LayersState::default(),
            tray: TrayState::new(tray),
            settings: SettingsState::default(),
            stage: StageState::default(),
            brought: Vec::new(),
            has_left: false,
        };
        own.remember_photo(cx);
        own
    }

    fn changed(&mut self, editor: Entity<StudioEditor>, cx: &mut Context<Self>) {
        let own = editor.read(cx);
        if own.selection() != self.selected {
            self.selected = own.selection();
            self.back = None;
            if own.is_text() {
                self.looks_at = None;
            }
            self.stage.writer = None;
            self.settings.turn();
        }
        // A hidden layer is out of reach.
        if editor.read(cx).text_on_picture().is_none() {
            self.stop_writing(cx);
        }
        cx.notify();
    }

    // What is where

    /// With words selected the picture steps back, so you see the whole screen they stand on.
    pub(crate) fn is_staged(&self, cx: &App) -> bool {
        self.panels.is_shown() && (self.editor.read(cx).is_text() || self.looks_at.is_some())
    }

    /// The panels are there and nothing lies over them.
    pub(crate) fn is_calm(&self) -> bool {
        self.panels.is_shown() && !self.offer.is_shown() && self.stage.writer.is_none()
    }

    pub(crate) fn display(&self, cx: &App) -> DisplayInfo {
        let id = if self.editor.read(cx).is_text() { &self.stage_display } else { &self.looks_at };
        let model = self.model.read(cx);
        let found = id.as_ref().and_then(|id| model.displays().iter().find(|display| display.id == *id));
        found.cloned().unwrap_or_else(|| model.main_display())
    }

    pub(crate) fn plan(&self, window: &Window, cx: &App) -> Plan {
        let size = window.viewport_size();
        let size = Size::new(f32::from(size.width).into(), f32::from(size.height).into());
        Plan::new(size, self.display(cx).size.aspect(), self.model.read(cx).displays().len() > 1)
    }

    pub(crate) fn photo_name(&self, cx: &App) -> Option<String> {
        match self.editor.read(cx).photo()? {
            PhotoBaseSource::Mac(id) => {
                let mut letters = id.chars();
                Some(letters.next()?.to_uppercase().chain(letters).collect())
            }
            PhotoBaseSource::File(file) => desk::photo_name(file, self.model.read(cx), cx),
        }
    }

    /// The Shuffle wall's photo keeps its name after another one is in hand.
    fn remember_photo(&self, cx: &mut App) {
        if let (Some(PhotoBaseSource::File(file)), Some(name)) = (self.editor.read(cx).photo().cloned(), self.photo_name(cx)) {
            desk::name_photo(file, name, cx);
        }
    }

    // Doing

    pub(crate) fn know_tip(&self, tip: &str, cx: &mut App) {
        self.model.update(cx, |model, cx| model.know_tip(tip, cx));
    }

    pub(crate) fn select(&mut self, next: Selection, cx: &mut Context<Self>) {
        self.editor.act(cx, |editor| editor.select(next));
        let editor = self.editor.read(cx);
        let tray = tray_of(next, editor.recipe());
        self.show_tray(tray, cx);
    }

    pub(crate) fn show_tray(&mut self, tray: Tray, cx: &mut Context<Self>) {
        if self.tray.turn(tray) {
            self.editor.act(cx, StudioEditor::stop_pointing);
        }
        cx.notify();
    }

    pub(crate) fn toggle_panels(&mut self, cx: &mut Context<Self>) {
        self.panels.toggle();
        let is_bare = !self.panels.is_shown();
        self.know_tip("studio/picture", cx);
        self.hint.show(is_bare);
        self.offer.show(false);
        self.hinting = is_bare.then(|| {
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(Duration::from_secs(2)).await;
                this.update(cx, |own, cx| {
                    own.hint.show(false);
                    cx.notify();
                })
                .ok();
            })
        });
        if is_bare {
            self.stop_writing(cx);
            self.editor.act(cx, StudioEditor::stop_pointing);
        }
        cx.notify();
    }

    pub(crate) fn keep(&mut self, cx: &mut Context<Self>) {
        let editor = self.editor.clone();
        let own = editor.read(cx);
        if !own.is_unsaved() {
            return;
        }
        let is_new = own.saved().is_none() && own.collection.is_none();
        self.model.update(cx, |model, cx| desk::keep(&editor, model, cx));
        self.kept_at = Some(Instant::now());
        if is_new && self.panels.is_shown() && self.editor.read(cx).saved().is_some() {
            self.offer.show(true);
        }
        cx.notify();
    }

    pub(crate) fn pick_photo(&mut self, cx: &mut Context<Self>) {
        let picked = self.model.read(cx).choose_photos();
        cx.spawn(async move |this, cx| {
            let files = picked.await;
            this.update(cx, |own, cx| own.use_files(files, cx)).ok();
        })
        .detach();
    }

    /// The first one takes the place of the shape.
    pub fn use_files(&mut self, files: Vec<PathBuf>, cx: &mut Context<Self>) {
        let Some(file) = files.into_iter().next() else { return };
        let brought = self.model.update(cx, |model, cx| model.bring_in(vec![file], cx));
        let model = self.model.clone();
        cx.spawn(async move |this, cx| {
            let Some(photo) = brought.await.into_iter().next() else { return };
            let in_hand = photo.clone();
            let used = this.update(cx, |own, cx| {
                own.brought.push(photo.clone());
                if let PhotoBaseSource::File(file) = &photo.photo.source {
                    desk::name_photo(file.clone(), photo.name.clone(), cx);
                }
                own.editor.act(cx, |editor| editor.change(|recipe| recipe.base = Base::Photo(photo.photo)));
                own.select(Selection::Base, cx);
            });
            if used.is_err() {
                model.update(cx, |model, cx| model.put_photos_down(&[in_hand], cx));
            }
        })
        .detach();
    }

    /// Who writes on the picture right now.
    pub fn writer(&self) -> Option<&Entity<Writer>> {
        self.stage.writer.as_ref()
    }

    pub fn show_drop(&mut self, is_over: bool, cx: &mut Context<Self>) {
        if self.dropping.is_shown() != is_over {
            self.dropping.show(is_over);
            cx.notify();
        }
    }

    fn leave(&mut self, is_covered: bool, cx: &mut App) {
        if !self.has_left {
            self.has_left = !is_covered;
            desk::leave(&self.editor, &self.model, is_covered, cx);
            if !is_covered {
                let brought = std::mem::take(&mut self.brought);
                self.model.update(cx, |model, cx| model.put_photos_down(&brought, cx));
            }
        }
    }
}

impl Render for StudioPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Whoever had the keys is gone: a field that was closed, a menu.
        if window.focused(cx).is_none() {
            window.focus(&self.focus, cx);
        }
        let (plan, is_staged) = (self.plan(window, cx), self.is_staged(cx));
        let whole = Rect::new(0.0, 0.0, plan.window.width, plan.window.height);
        let target = if is_staged { plan.stage } else { whole };
        let (area, staged) = self.travel.now(target, is_staged, plan.window, window);
        self.ask_for(target, window, cx);
        let (panels, hint, dropping) = (self.panels.now(window), self.hint.now(window), self.dropping.now(window));
        self.live.update(cx, |live, _| live.set_radius(CORNER * staged));
        self.settings.sync(&self.editor, window, cx);
        self.glide_back(window);

        let picture = div()
            .absolute()
            .left(px(area.x as f32))
            .top(px(area.y as f32))
            .w(px(area.width as f32))
            .h(px(area.height as f32))
            .rounded(px(CORNER * staged))
            .when(staged > 0.0, |el| el.shadow(shadow(24.0, 10.0, 0.35 * staged)))
            .child(self.live.clone());
        let soft = (staged > 0.0).then(|| div().absolute().inset_0().opacity(staged).child(self.soft.clone()));
        let problem = self.problem(area, cx);
        let words = self.text_stage(area, &plan, is_staged, window, cx);
        let floating = (panels > 0.0).then(|| self.floating(&plan, window, cx).opacity(panels));

        // Not about one spot: its bubble hangs between the panels, level with their upper edges.
        let middle = div().absolute().left(px(plan.room.mid_x() as f32)).top(px(Plan::TOP - 1.0)).size(px(1.0));
        let middle = tip_on("studio/picture", (&self.model, &self.navigator), middle).shown(!is_staged && self.is_calm());

        let mut frame = page_frame(&self.model, &self.navigator, cx).wash(None);
        if self.panels.is_shown() {
            frame = frame.notice_inset(plan.tray() + Plan::MARGIN);
        }
        if panels > 0.0 {
            frame = frame.action(div().opacity(panels).child(self.bar(&plan, window, cx)));
        }
        let (moved, let_go) = (cx.weak_entity(), cx.weak_entity());
        page()
            .track_focus(&self.focus)
            .key_context(if self.focus.is_focused(window) { PAGE } else { AROUND })
            .on_action(cx.listener(|own, _: &Panels, _, cx| own.toggle_panels(cx)))
            .capture_key_down(cx.listener(Self::hear_escape))
            .on_key_down(cx.listener(Self::press))
            .on_modifiers_changed(cx.listener(|own, event: &gpui::ModifiersChangedEvent, _, cx| {
                if own.tray.adds != event.modifiers.alt {
                    own.tray.adds = event.modifiers.alt;
                    cx.notify();
                }
            }))
            .on_drag_move::<ExternalPaths>(cx.listener(|own, _, _, cx| own.show_drop(true, cx)))
            .on_file_drop_exit(cx.listener(|own, _, _, cx| own.show_drop(false, cx)))
            .on_drop(cx.listener(|own, paths: &ExternalPaths, _, cx| {
                own.show_drop(false, cx);
                own.use_files(paths.paths().to_vec(), cx);
            }))
            .child(frame.children(soft).child(picture).child(middle).children(problem).children(words).children(floating))
            .children(self.offer(window, cx))
            .children((hint > 0.0).then(|| {
                let pill = freshcoat_ui::panel().radius(19.0).h(px(38.0)).px(px(16.0)).flex().items_center();
                let pill = pill.child(sans(13.0).child("Tab brings the panels back"));
                div().absolute().left_0().right_0().bottom(px(24.0)).flex().justify_center().opacity(hint).child(pill)
            }))
            .children((dropping > 0.0).then(|| {
                let cover = div().absolute().inset_0().bg(ground().opacity(0.6)).flex().items_center().justify_center();
                cover.opacity(dropping).child(poster("Use this photo or video", 72.0, 118.0).fit(plan.window.width as f32 - 120.0))
            }))
            .child(Self::watch_press(cx.weak_entity()))
            .child(watch(
                move |at, keys, window, cx| _ = moved.update(cx, |own, cx| own.pull(at, keys, window, cx)),
                move |_, cx| _ = let_go.update(cx, |own, cx| own.let_go(cx)),
            ))
    }
}

impl StudioPage {
    /// Has the picture drawn for where it is going, never with more pixels than the display has.
    fn ask_for(&mut self, target: Rect, window: &Window, cx: &mut Context<Self>) {
        let (display, editor) = (self.display(cx).size, self.editor.clone());
        let longest = f64::from(display.width.max(display.height));
        let scale = f64::from(window.scale_factor()).min(longest / target.width.max(target.height).max(1.0));
        let size = PixelSize::scaled_from(target.size(), scale);
        let editor = editor.read(cx);
        let (shown, fades, settled) = (editor.shown().clone(), !editor.is_moving(), editor.settled().clone());
        self.live.update(cx, |live, cx| live.show_at(&shown, size, fades, cx));
        self.soft.update(cx, |soft, cx| soft.show(&settled, cx));
    }

    /// The three panels, and under the stage what the words look like on every display.
    fn floating(&mut self, plan: &Plan, window: &mut Window, cx: &mut Context<Self>) -> gpui::Div {
        let (width, height) = (plan.window.width as f32, plan.window.height as f32);
        let is_writing = self.stage.writer.is_some();
        let place = |x: f32, y: f32| {
            let el = div().absolute().left(px(x)).top(px(y)).occlude();
            // You go on writing while you try colours and sizes. Only a field takes the keys.
            el.when(is_writing, |el| el.on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default()))
        };
        let layers = self.layers_panel(plan, window, cx).into_any_element();
        let settings = self.settings_panel(plan, window, cx).into_any_element();
        let tray = self.tray_panel(plan, window, cx).into_any_element();
        let has_switch = self.editor.read(cx).is_text() && self.model.read(cx).displays().len() > 1;
        self.switch.to(f32::from(has_switch));
        let switch = self.switch.now(window);
        let room = plan.room;
        let displays = (switch > 0.0).then(|| {
            let chosen = Some(self.display(cx).id);
            let tiles = self.screens("switch", chosen, room.width as f32, plan.switch, 92.0, cx);
            let row = div().absolute().left(px(room.x as f32)).top(px(room.max_y() as f32 + 14.0)).w(px(room.width as f32));
            row.flex().justify_center().opacity(switch).child(tiles)
        });
        let across = width - 2.0 * Plan::MARGIN;
        div()
            .absolute()
            .inset_0()
            .children(displays)
            .child(place(Plan::MARGIN, Plan::TOP).w(px(plan.panel)).child(layers))
            .child(place(width - Plan::MARGIN - plan.panel, Plan::TOP).w(px(plan.panel)).child(settings))
            .child(place(Plan::MARGIN, height - Plan::MARGIN - plan.tray()).w(px(across)).h(px(plan.tray())).child(tray))
    }
}
