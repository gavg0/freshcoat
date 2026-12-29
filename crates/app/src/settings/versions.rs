//! The versions on this Mac, to change between them. Only there where somebody builds Freshcoat: `scripts/local.sh`.

use freshcoat_kit::Date;
use freshcoat_model::{HomeText, Navigator, WallpaperModel};
use freshcoat_ui::{Icon, button, divider, fg, hot, motion::grow, sans, space, text};
use freshcoat_update::{Choice, Kept, Step};
use gpui::{
    AnyElement, Context, Entity, FontWeight, IntoElement, ParentElement, Render, SharedString, Styled, Task, Window, div,
    prelude::FluentBuilder, px,
};

use super::{
    about::when,
    parts::{every, is_on_top, swap},
};
use crate::updates::{Getting, Updates};

pub struct Versions {
    model: Entity<WallpaperModel>,
    updates: Entity<Updates>,
    _watch: Task<()>,
}

/// One row of the list.
struct Version {
    id: SharedString,
    title: SharedString,
    note: String,
    choice: Choice,
    is_on: bool,
}

impl Versions {
    pub fn new(model: Entity<WallpaperModel>, navigator: Entity<Navigator>, updates: Entity<Updates>, cx: &mut Context<Self>) -> Self {
        cx.observe(&updates, |_, _, cx| cx.notify()).detach();
        let watch = every(4, cx, move |own: &mut Self, cx| {
            if is_on_top(&own.model, &navigator, cx) {
                own.updates.update(cx, |updates, cx| updates.look(cx));
            }
        });
        Self { model, updates, _watch: watch }
    }

    fn all(&self, cx: &Context<Self>) -> Vec<Version> {
        let updates = self.updates.read(cx);
        let text = HomeText::new(self.model.read(cx).zone().clone());
        let stable = Version {
            id: "stable".into(),
            title: updates.stable().map_or("Stable".into(), |version| format!("Stable {version}").into()),
            note: if updates.local.is_some() { "GitHub is asked for a newer one first" } else { "The release everybody has" }.into(),
            choice: Choice::Stable,
            is_on: updates.local.is_none(),
        };
        let build = |kept: Kept| {
            let local = kept.build.local.clone()?;
            let at = local.built.parse::<Date>().map_or(String::new(), |at| format!(" {}", when(at, Date::now(), &text)));
            Some(Version {
                id: kept.name().to_owned().into(),
                title: local.name.clone().into(),
                note: format!("Built{at}"),
                is_on: updates.local.as_ref() == Some(&local),
                choice: Choice::Local(kept),
            })
        };
        [stable].into_iter().chain(updates.builds().filter_map(build)).collect()
    }

    fn row(&self, version: Version, cx: &Context<Self>) -> AnyElement {
        let updates = self.updates.read(cx);
        let Version { id, title, note, choice, is_on } = version;
        let getting = updates.getting.as_ref().filter(|_| updates.switching.as_ref() == Some(&choice));
        let is_busy = matches!(updates.getting, Some(Getting::On(_) | Getting::Leaving));
        let (label, note, is_problem) = match getting {
            Some(Getting::On(Step::Loading(part))) => (format!("Loading {:.0}%", part * 100.0), note, false),
            Some(Getting::On(Step::Checking)) => ("Checking…".into(), note, false),
            Some(Getting::Leaving) => ("Restarting…".into(), note, false),
            Some(Getting::Failed(why)) => ("Try again".into(), why.to_string(), true),
            None => ("Switch".into(), note, false),
        };
        let name = |part: &str| SharedString::from(format!("{part}-{id}"));
        let (own, to) = (self.updates.clone(), choice.clone());
        let switch = button(name("switch"), label)
            .small()
            .disabled(is_busy)
            .on_click(move |_, _, cx| own.update(cx, |updates, cx| updates.switch(to.clone(), cx)));
        let discard = match choice {
            Choice::Local(kept) if !is_on => {
                let own = self.updates.clone();
                let discard = button(name("discard"), "Remove this build").small().quiet().icon(Icon::Trash).icon_only().disabled(is_busy);
                Some(discard.on_click(move |_, _, cx| own.update(cx, |updates, cx| updates.discard(kept.clone(), cx))))
            }
            _ => None,
        };
        let dot = div()
            .flex_none()
            .size(px(8.0))
            .rounded_full()
            .map(|dot| if is_on { dot.bg(hot()) } else { dot.border_1().border_color(fg().opacity(0.35)) });
        let words = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(2.0))
            .child(sans(text::BODY).font_weight(FontWeight::MEDIUM).truncate().child(title))
            .child(
                sans(text::LABEL)
                    .text_color(if is_problem { hot() } else { fg().opacity(0.68) })
                    .child(grow(name("grow"), swap(name("note"), note))),
            );
        let on = sans(text::LABEL).text_color(fg().opacity(0.68)).child("On now");
        div()
            .flex()
            .items_center()
            .gap(px(space::S))
            // As high as one with a button.
            .min_h(px(40.0))
            .child(dot)
            .child(words)
            .children(discard)
            .child(div().flex_none().map(|el| if is_on { el.child(on) } else { el.child(switch) }))
            .into_any_element()
    }
}

impl Render for Versions {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let is_shown = self.updates.read(cx).has_choice();
        let rows: Vec<_> = self.all(cx).into_iter().map(|version| self.row(version, cx)).collect();
        let promise = "Freshcoat restarts, and goes back by itself if the other version doesn’t start. Before a local build runs, your \
                       library is copied.";
        let list = div()
            .pt(px(space::M))
            .flex()
            .flex_col()
            .gap(px(space::S))
            .child(div().pb(px(space::XXS)).child(divider()))
            .child(sans(text::BODY).font_weight(FontWeight::MEDIUM).child("Versions on this Mac"))
            .children(rows)
            .child(sans(text::LABEL).text_color(fg().opacity(0.6)).child(promise));
        grow("versions", list).shown(is_shown)
    }
}
