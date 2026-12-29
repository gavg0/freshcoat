//! What Freshcoat is, and whether there is a newer one.

use freshcoat_kit::Date;
use freshcoat_model::{HomeText, Navigator, WallpaperModel};
use freshcoat_ui::{Icon, button, divider, fg, mono, panel, poster, sans, space, text, toggle};
use freshcoat_update::{NoAnswer, WhyNot};
use gpui::{Context, Entity, EventEmitter, IntoElement, ParentElement, Render, Styled, Window, div, prelude::FluentBuilder, px};

use super::{
    news::News,
    parts::{PAD, row},
    versions::Versions,
};
use crate::updates::{Asked, Getting, Updates};

pub struct OpenLicences;

pub struct About {
    model: Entity<WallpaperModel>,
    updates: Entity<Updates>,
    news: Entity<News>,
    versions: Entity<Versions>,
}

impl EventEmitter<OpenLicences> for About {}

impl About {
    pub fn new(model: Entity<WallpaperModel>, navigator: Entity<Navigator>, updates: Entity<Updates>, cx: &mut Context<Self>) -> Self {
        cx.observe(&model, |_, _, cx| cx.notify()).detach();
        cx.observe(&updates, |_, _, cx| cx.notify()).detach();
        let news = gpui::AppContext::new(cx, |cx| News::new(updates.clone(), cx));
        let versions = gpui::AppContext::new(cx, |cx| Versions::new(model.clone(), navigator, updates.clone(), cx));
        Self { model, updates, news, versions }
    }

    fn updates_row(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let (updates, model) = (self.updates.read(cx), self.model.read(cx));
        let looks = model.looks_for_updates();
        let asked = updates.last_asked().map(|at| when(at, Date::now(), &HomeText::new(model.zone().clone())));
        let newest = if updates.newer().is_none() { ". You have the newest." } else { "" };
        let note = match (updates.why_not, updates.asked) {
            (Some(why), _) => why_not(why).to_owned(),
            (_, Asked::Now) => "Asking GitHub…".to_owned(),
            (_, Asked::Not(why)) => no_answer(why).to_owned(),
            (_, Asked::Answered) => format!("Checked just now{newest}"),
            (_, Asked::Before) => match asked {
                Some(at) => format!("Checked {at}{newest}"),
                None if looks => "Asks GitHub, and tells you with a dot on the gear".to_owned(),
                None => "Off: GitHub is only asked when you click".to_owned(),
            },
        };
        let is_own_way = updates.why_not.is_some();
        let is_busy = matches!(updates.getting, Some(Getting::On(_) | Getting::Leaving));
        let (own, of) = (self.updates.clone(), self.model.clone());
        let check = button("check-now", "Check now")
            .small()
            .disabled(updates.asked == Asked::Now || is_busy)
            .on_click(move |_, _, cx| own.update(cx, |updates, cx| updates.ask(true, cx)));
        let daily = toggle("daily", looks).on_change(move |on, _, cx| of.update(cx, |model, cx| model.set_looks_for_updates(on, cx)));
        let control = div().flex().items_center().gap(px(space::M)).when(!is_own_way, |el| el.child(check).child(daily));
        row("updates-note", if is_own_way { "Updates" } else { "Look for a new version every day" }, note, control)
    }

    fn buttons(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let model = self.model.clone();
        div()
            .flex()
            .flex_wrap()
            .gap(px(space::XS))
            .child(
                button("introduce", "Show the introduction")
                    .small()
                    .tip("Afterwards every page shows its tips again")
                    .on_click(move |_, _, cx| model.update(cx, |model, cx| model.introduce_again(cx))),
            )
            .child(
                button("licences", "Licences")
                    .small()
                    .icon_after(Icon::ChevronRight)
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(OpenLicences))),
            )
            .child(
                button("source", "Source code")
                    .small()
                    .icon(Icon::Link)
                    .tip("Opens the project's page in your browser")
                    .on_click(|_, _, cx| cx.open_url(env!("CARGO_PKG_REPOSITORY"))),
            )
    }
}

/// "today at 14:02"
pub(super) fn when(at: Date, now: Date, text: &HomeText) -> String {
    let day = |date: Date| date.to_zoned_datetime(text.zone.clone()).date();
    let clock = text.clock(at);
    match (day(now) - day(at)).get_days() {
        ..=0 => format!("today at {clock}"),
        1 => format!("yesterday at {clock}"),
        _ => format!("on {}", day(at).strftime("%-d %B")),
    }
}

fn why_not(why: WhyNot) -> &'static str {
    match why {
        WhyNot::OwnBuild => "You built this copy yourself, so it leaves itself as it is",
        WhyNot::Visiting => "Drag Freshcoat to Applications first. There it can update itself.",
        WhyNot::Elsewhere => "Move Freshcoat to the Applications folder, and it can update itself",
        WhyNot::Local => "This is a local build. Choose Stable below to go back to the releases.",
        WhyNot::Locked => "Another user of this Mac put Freshcoat here, and only they can update it",
    }
}

fn no_answer(why: NoAnswer) -> &'static str {
    match why {
        NoAnswer::NoConnection => "There is no connection right now",
        NoAnswer::Nothing | NoAnswer::NotAsked => "There is no version to download on GitHub right now",
        NoAnswer::Later => "GitHub doesn’t answer right now. Try it again later.",
    }
}

impl Render for About {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let number = || crate::mac::build_number().map_or("Development build".to_owned(), |number| format!("Build {number}"));
        let build = self.updates.read(cx).local.as_ref().map_or_else(number, |local| local.name.clone());
        let own = self.updates.read(cx).own().to_string();
        let title = div()
            .flex()
            .flex_wrap()
            .items_end()
            .justify_between()
            .gap_x(px(space::M))
            .child(
                div()
                    .flex()
                    .items_end()
                    .gap(px(10.0))
                    .child(poster("Freshcoat", 30.0, 118.0))
                    .child(poster(own, 30.0, 118.0).color(fg().opacity(0.62))),
            )
            .child(mono(text::META).text_color(fg().opacity(0.6)).child(build));
        let asks = self.updates.read(cx).why_not.is_none();
        let promise = "Your library stays on this Mac. Only a city you look up goes to Apple, and the macOS wallpapers you download come \
                       from there.";
        let promise =
            if asks { format!("{promise} GitHub is asked for the newest version and told nothing about you.") } else { promise.to_owned() };
        let has_agents = self.model.read(cx).lets_agents_in();
        let promise = if has_agents { format!("{promise} An agent that you connect sees your pictures.") } else { promise };
        let rights = "© 2026 gavg0. Free software under the GNU General Public License, version 3 or later, without any warranty.";
        panel()
            .flex()
            .flex_col()
            .p(px(PAD))
            .child(title)
            .child(self.news.clone())
            .child(div().pt(px(space::M)).child(self.updates_row(cx)))
            .child(self.versions.clone())
            .child(div().py(px(space::M)).child(divider()))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(space::M))
                    .child(sans(text::LABEL).text_color(fg().opacity(0.78)).child(promise))
                    .child(sans(text::META).text_color(fg().opacity(0.6)).child(rights))
                    .child(self.buttons(cx)),
            )
    }
}

#[cfg(test)]
mod tests {
    use jiff::tz::TimeZone;

    use super::*;

    #[test]
    fn when_it_was_asked() {
        let date = |text: &str| text.parse::<Date>().unwrap();
        let (now, text) = (date("2026-12-27T15:00:00Z"), HomeText::new(TimeZone::UTC));
        let when = |at: &str| when(date(at), now, &text);
        assert_eq!(when("2026-12-27T14:02:00Z"), "today at 14:02");
        assert_eq!(when("2026-12-26T23:59:00Z"), "yesterday at 23:59");
        assert_eq!(when("2026-12-03T09:00:00Z"), "on 3 December");
        assert_eq!(when("2026-12-29T09:00:00Z"), "today at 09:00", "the clock was turned back");
    }
}
