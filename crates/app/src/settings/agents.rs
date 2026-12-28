//! Letting an agent in: the line it is told about Freshcoat with, who is there, and what they did last.

use std::{
    path::{Component, Path, PathBuf},
    time::Duration,
};

use freshcoat_agent::{Agents, Deed, line_for_claude_code, lines_for_others};
use freshcoat_model::{Navigator, WallpaperModel};
use freshcoat_ui::{Icon, button, divider, dot, fg, hot, look, mono, motion::grow, panel, sans, segmented, space, text, toggle};
use gpui::{
    Context, Entity, FontWeight, IntoElement, ParentElement, Render, SharedString, Styled, Subscription, Task, Window, div,
    prelude::FluentBuilder, px,
};

use super::parts::{PAD, every, is_on_top, row, swap};

/// So long the button says that it did.
const SAYS: Duration = Duration::from_millis(2600);

const CAN: [&str; 3] = [
    "It draws, saves pictures and collections, writes new shapes, and puts one on your desktop when you ask for it.",
    "Everything it does has an Undo, and what it deletes waits in Recently deleted.",
    "It sees your pictures and their names, and what it sees goes to whoever makes it. Your own photos stay here.",
];

pub struct AgentPanel {
    model: Entity<WallpaperModel>,
    /// None: nobody can come in here.
    agents: Option<Entity<Agents>>,
    /// This program, as others start it.
    program: PathBuf,
    is_visiting: bool,
    is_for_others: bool,
    copied: Option<Task<()>>,
    _watch: (Subscription, Option<Subscription>, Task<()>),
}

impl AgentPanel {
    pub fn new(
        model: Entity<WallpaperModel>,
        navigator: Entity<Navigator>,
        agents: Option<Entity<Agents>>,
        (program, is_visiting): (PathBuf, bool),
        cx: &mut Context<Self>,
    ) -> Self {
        let watch = cx.observe(&model, |_, _, cx| cx.notify());
        let hears = agents.as_ref().map(|agents| cx.observe(agents, |_, _, cx| cx.notify()));
        // "2 min ago" is 3 at some time.
        let ages = every(20, cx, move |own, cx| {
            if is_on_top(&own.model, &navigator, cx) {
                cx.notify();
            }
        });
        Self { model, agents, program, is_visiting, is_for_others: false, copied: None, _watch: (watch, hears, ages) }
    }

    fn line(&self) -> String {
        if self.is_for_others { lines_for_others(&self.program) } else { line_for_claude_code(&self.program) }
    }

    /// The path begins a line of its own.
    fn shown(&self) -> String {
        self.line().replacen(" -- ", " --\n", usize::from(!self.is_for_others))
    }

    fn copy(&mut self, cx: &mut Context<Self>) {
        let line = self.line();
        self.model.update(cx, |model, cx| model.copy_text(line, cx));
        self.copied = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SAYS).await;
            this.update(cx, |own, cx| {
                own.copied = None;
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    fn switch(&self, is_on: bool, cx: &Context<Self>) -> impl IntoElement + use<> {
        let problem = self.agents.as_ref().and_then(|agents| agents.read(cx).problem());
        let note = match (&self.agents, problem) {
            (None, _) if self.is_visiting => "Drag Freshcoat to Applications first. There an agent finds it again.".to_owned(),
            (None, _) => "Not while the library can’t be opened".to_owned(),
            (_, Some(problem)) if is_on => format!("Nobody can come in: {problem}"),
            _ if is_on => "On while Freshcoat is open, and only on this Mac".to_owned(),
            _ => "Claude Code and others can make pictures, collections and new shapes for you".to_owned(),
        };
        let model = self.model.clone();
        let control = toggle("agents", is_on)
            .disabled(self.agents.is_none())
            .on_change(move |on, _, cx| model.update(cx, |model, cx| model.set_lets_agents_in(on, cx)));
        row("agents-note", "Connect an agent", note, control)
    }

    /// The one thing to do here.
    fn well(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let own = cx.weak_entity();
        let kinds = segmented("agent-kind", ["Claude Code", "Another agent"], usize::from(self.is_for_others), move |at, _, cx| {
            own.update(cx, |own, cx| {
                own.is_for_others = at == 1;
                own.copied = None;
                cx.notify();
            })
            .ok();
        });
        let how = if self.is_for_others {
            "Goes into its list of MCP servers"
        } else {
            "Paste it into a terminal once, then ask Claude for wallpapers"
        };
        let did = self.copied.is_some();
        let copy = button("copy-line", if did { "Copied" } else { "Copy" })
            .main()
            .icon(if did { Icon::Checkmark } else { Icon::Copy })
            .on_click(cx.listener(|own, _, _, cx| own.copy(cx)));
        let moves =
            "This copy isn’t in your Applications folder. Move it there first: the line only works while Freshcoat stays where it is.";
        div()
            .p(px(space::M))
            .rounded(px(look::TALL_RADIUS))
            .bg(fg().opacity(0.055))
            .flex()
            .flex_col()
            .gap(px(space::M))
            .child(div().flex().items_center().justify_between().gap(px(space::M)).child(kinds).child(copy))
            .child(mono(text::BODY).line_height(px(22.0)).child(grow("agent-line", swap("agent-line-text", self.shown()))))
            .child(sans(text::LABEL).text_color(fg().opacity(0.68)).child(swap("agent-how", how)))
            .when(!is_settled(&self.program), |el| el.child(sans(text::LABEL).text_color(hot()).child(moves)))
    }

    fn there(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let agents = self.agents.as_ref().map(|agents| agents.read(cx));
        let names: Vec<SharedString> = agents.map(|agents| agents.guests()).unwrap_or_default();
        let last = agents.and_then(|agents| agents.last());
        let is_there = !names.is_empty();
        let said = last.map(|last| did(last, &names));
        div()
            .flex()
            .flex_col()
            .child(
                sans(text::BODY)
                    .font_weight(FontWeight::MEDIUM)
                    .flex()
                    .items_center()
                    .gap(px(space::XS))
                    .when(is_there, |el| el.child(dot(8.0)))
                    .child(div().flex_1().min_w_0().child(swap("agent-names", who(&names)))),
            )
            .child(
                grow(
                    "agent-last",
                    sans(text::LABEL)
                        .pt(px(3.0))
                        .text_color(fg().opacity(0.68))
                        .child(swap("agent-last-text", said.clone().unwrap_or_default())),
                )
                .shown(said.is_some()),
            )
    }
}

/// Wherever a person keeps programs for good.
fn is_settled(program: &Path) -> bool {
    program.components().any(|part| part == Component::Normal("Applications".as_ref()))
}

fn who(names: &[SharedString]) -> String {
    let mut unique: Vec<&str> = Vec::new();
    for name in names {
        if !unique.contains(&name.as_str()) {
            unique.push(name);
        }
    }
    match unique[..] {
        [] => "Nobody is connected right now".into(),
        [one] => format!("{one} is connected"),
        [one, other] => format!("{one} and {other} are connected"),
        [one, .., _] => format!("{one} and {} others are connected", unique.len() - 1),
    }
}

/// "Made 9 pictures, 2 min ago". Whose deed it was is only said when that isn't clear.
fn did(last: &Deed, names: &[SharedString]) -> String {
    let when = match last.at.elapsed().as_secs() / 60 {
        0 => "just now".to_owned(),
        minutes @ 1..60 => format!("{minutes} min ago"),
        minutes => format!("{} h ago", minutes / 60),
    };
    if names == [last.who.clone()] {
        return format!("{}, {when}", last.what);
    }
    let mut letters = last.what.chars();
    let what: String = letters.next().map(|first| first.to_lowercase().chain(letters).collect()).unwrap_or_default();
    format!("{} {what}, {when}", last.who)
}

impl Render for AgentPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let is_on = self.agents.is_some() && self.model.read(cx).lets_agents_in();
        let line = |words: &'static str| {
            sans(text::LABEL)
                .flex()
                .gap(px(10.0))
                .text_color(fg().opacity(0.68))
                .child(div().flex_none().mt(px(7.0)).size(px(4.0)).rounded_full().bg(fg().opacity(0.4)))
                .child(div().flex_1().min_w_0().child(words))
        };
        let more = div()
            .pt(px(space::M))
            .flex()
            .flex_col()
            .gap(px(space::M))
            .child(self.well(cx))
            .child(self.there(cx))
            .child(divider())
            .child(div().flex().flex_col().gap(px(6.0)).children(CAN.map(line)));
        panel().flex().flex_col().p(px(PAD)).child(self.switch(is_on, cx)).child(grow("agents-more", more).shown(is_on))
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::*;

    #[test]
    fn where_it_stays() {
        for (path, settled) in [
            ("/Applications/Freshcoat.app/Contents/MacOS/Freshcoat", true),
            ("/Users/someone/Applications/Freshcoat.app/Contents/MacOS/Freshcoat", true),
            ("/Users/someone/Downloads/Freshcoat.app/Contents/MacOS/Freshcoat", false),
        ] {
            assert_eq!(is_settled(Path::new(path)), settled);
        }
    }

    #[test]
    fn who_is_there_and_what_they_did() {
        let names = |all: &[&'static str]| all.iter().map(|name| SharedString::from(*name)).collect::<Vec<_>>();
        assert_eq!(who(&names(&[])), "Nobody is connected right now");
        assert_eq!(who(&names(&["Claude Code", "Claude Code"])), "Claude Code is connected");
        assert_eq!(who(&names(&["Claude Code", "Codex", "Claude Code"])), "Claude Code and Codex are connected");
        assert_eq!(who(&names(&["Claude Code", "Codex", "Zed"])), "Claude Code and 2 others are connected");
        let deed = Deed { who: "Codex".into(), what: "Made 9 pictures".into(), at: Instant::now() - Duration::from_secs(150) };
        assert_eq!(did(&deed, &names(&["Codex"])), "Made 9 pictures, 2 min ago");
        assert_eq!(did(&deed, &names(&["Claude Code"])), "Codex made 9 pictures, 2 min ago");
    }
}
