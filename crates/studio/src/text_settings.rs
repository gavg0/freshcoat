//! The right panel for words: what they say, the face, how they stand and what fills them.

use std::rc::Rc;

use freshcoat_kit::{Align, EffectKind, Fill, Layer, PosterLayout, RGB, Size, TextBlock, TypeFace};
use freshcoat_ui::{
    Field, FieldDid, Icon, ROW_GAP, SNAPPY, fg, ground, icon, mix, motion::grow, panel_title, poster::poster_family, sans, segmented,
    swatch, theme::SANS, tipped, touch, wire,
};
use gpui::{
    App, AppContext, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, RenderOnce, SharedString,
    StatefulInteractiveElement, Styled, Window, div, px,
};

use crate::{
    colors::Target,
    editor::Hand,
    look::{color, eased, title},
    page::StudioPage,
    plan::Plan,
    setting::{Setting, Style},
    settings::{SIDE, Section, SettingsState, Words, head, part, picker, section},
    text_geometry::{SPACINGS, WIDTHS, aligned, holding, sized},
};

/// Two swatches nobody could tell apart.
fn is_nearly(a: RGB, b: RGB) -> bool {
    (a.r - b.r).abs().max((a.g - b.g).abs()).max((a.b - b.b).abs()) < 0.05
}

/// The layouts with a second, small line.
fn has_caption(layout: PosterLayout) -> bool {
    matches!(layout, PosterLayout::Window | PosterLayout::Upright | PosterLayout::Captions)
}

impl SettingsState {
    pub(crate) fn sync_words(&mut self, layer: Option<&Layer>, window: &mut Window, cx: &mut Context<StudioPage>) {
        let Some((layer, block)) =
            layer.filter(|layer| layer.kind == EffectKind::Text).and_then(|layer| layer.text.as_ref().map(|text| (layer.id, text)))
        else {
            self.words = None;
            return;
        };
        if self.words.as_ref().is_none_or(|own| own.layer != layer) {
            let words = cx.new(|cx| Field::new(block.words.clone(), window, cx).placeholder("Your words", cx).growing(2, 4, cx));
            let caption = cx.new(|cx| Field::new(block.caption.clone(), window, cx).placeholder("Small line", cx).growing(1, 2, cx));
            let heard = [
                cx.subscribe(&words, move |own, _, did, cx| {
                    own.editor.act(cx, |editor| match did {
                        FieldDid::Change(text) => editor.write(text, layer),
                        FieldDid::Done(_) | FieldDid::Cancel => editor.rest(),
                    });
                }),
                cx.subscribe(&caption, move |own, _, did, cx| {
                    own.editor.act(cx, |editor| match did {
                        FieldDid::Change(text) => editor.change_text(Some("caption"), |block| block.caption = text.to_string()),
                        FieldDid::Done(_) | FieldDid::Cancel => editor.rest(),
                    });
                }),
            ];
            self.words = Some(Words { layer, words, caption, _heard: heard });
        }
        if let Some(own) = &self.words {
            own.words.update(cx, |field, cx| field.set(block.words.clone(), cx));
            own.caption.update(cx, |field, cx| field.set(block.caption.clone(), cx));
        }
    }
}

type Pick<T> = Rc<dyn Fn(T, &mut Window, &mut App)>;

impl StudioPage {
    pub(crate) fn text_sections(&mut self, layer: &Layer, plan: &Plan, cx: &mut Context<Self>) -> Vec<Section> {
        let (Some(block), Some(fields)) = (layer.text.clone(), &self.settings.words) else { return Vec::new() };
        // The display's shape, so sizes and turns keep the words in place.
        let display = plan.stage.size();
        let (words, caption) = (fields.words.clone(), fields.caption.clone());
        let id = layer.id;
        let dial = |setting: Setting, value: f32, edit: fn(&TextBlock, f32, Size) -> TextBlock| {
            self.dial(format!("text.{id}.{}", setting.id), setting, value, move |editor, key, value| {
                editor.change_layer(id, Some(key), |layer| {
                    if let Some(block) = &mut layer.text {
                        *block = edit(block, value, display);
                    }
                });
            })
        };
        let size = block.layout.block(None, None).size;
        let size = dial(Setting::new("size", "Size", 0.01..=1.2, size, Style::Percent), block.size, sized);
        let width = dial(Setting::new("width", "Width", WIDTHS, 100.0, Style::Whole), block.width, |block, value, display| {
            holding(block, display, |copy| copy.width = value)
        });
        let spacing = dial(Setting::new("spacing", "Spacing", SPACINGS, 0.0, Style::Hundredths), block.spacing, |block, value, display| {
            holding(block, display, |copy| copy.spacing = value)
        });
        let (editor, face, align) = (self.editor.clone(), block.face, block.align);
        let set_face: Pick<TypeFace> = {
            let editor = editor.clone();
            Rc::new(move |face, _, cx| {
                editor.act(cx, |editor| editor.change_text(None, |block| *block = holding(block, display, |copy| copy.face = face)))
            })
        };
        let set_align: Pick<Align> =
            Rc::new(move |align, _, cx| editor.act(cx, |editor| editor.change_text(None, |block| *block = aligned(block, align, display))));
        let has_caption = has_caption(block.layout);
        let mut parts = vec![section(move |_, _| {
            let faces = TypeFace::ALL.map(|own| FaceButton { face: own, is_on: own == face, pick: set_face.clone() });
            part(10.0)
                .child(head(title("Text")))
                .child(words.clone())
                .children(has_caption.then(|| caption.clone()))
                .child(div().flex().gap(px(6.0)).children(faces))
                .child(AlignPicker { align, pick: set_align.clone() })
                .child(
                    div()
                        .child(size.clone())
                        .child(grow("width", div().pt(px(ROW_GAP)).child(width.clone())).shown(face == TypeFace::Anybody))
                        .child(div().pt(px(ROW_GAP)).child(spacing.clone())),
                )
        })];
        parts.push(self.fill_section(&block, cx));
        let sheet = match block.layout {
            PosterLayout::Band => Some("Band"),
            PosterLayout::Disc => Some("Disc"),
            _ => None,
        };
        if let Some(sheet) = sheet.filter(|_| block.fill != Fill::Window) {
            let (row, page) = (self.swatches("sheet", Some(block.paper.unwrap_or(RGB::LIGHT)), Target::Sheet, cx), cx.weak_entity());
            parts.push(section(move |window, cx| {
                let below = div().child(row.clone()).child(picker(Target::Sheet, &page, window, cx));
                part(10.0).child(head(panel_title(sheet))).child(below)
            }));
        }
        parts
    }

    fn fill_section(&self, block: &TextBlock, cx: &Context<Self>) -> Section {
        let (fill, editor) = (block.fill, self.editor.clone());
        let picks_itself = fill == Fill::Color && block.layout != PosterLayout::Band;
        let is_itself = block.color.is_none();
        // Paper is light until it gets a colour. Ink without one picks itself.
        let chosen = Target::Fill.of(block).or((fill == Fill::Window).then_some(RGB::LIGHT));
        let row = self.swatches("fill", chosen, Target::Fill, cx);
        let page = cx.weak_entity();
        section(move |window, cx| {
            let own = editor.clone();
            let itself =
                div().id("itself").child(sans(12.0).text_color(fg().opacity(if is_itself { 1.0 } else { 0.62 })).child("By itself"));
            let itself = tipped(itself, "Light or dark, whichever reads better on the picture")
                .on_click(move |_, _, cx| own.act(cx, |editor| editor.change_text(None, |block| block.color = None)));
            let much = eased("itself-shown", f32::from(picks_itself), freshcoat_ui::FADE, window, cx);
            let line = div().flex().items_center().justify_between().child(panel_title("Fill"));
            let own = editor.clone();
            let kinds = segmented("kinds", Fill::ALL.map(Fill::title), Fill::ALL.iter().position(|kind| *kind == fill).unwrap_or(0), {
                move |index, _, cx| own.act(cx, |editor| editor.change_text(None, |block| block.fill = Fill::ALL[index]))
            });
            let below = div().pt(px(10.0)).child(row.clone()).child(picker(Target::Fill, &page, window, cx));
            div()
                .p(px(SIDE))
                .child(head(line.pb(px(10.0)).children((much > 0.0).then(|| div().opacity(much).child(itself)))))
                .child(kinds.fills())
                .child(grow("colors", below).shown(fill != Fill::Invert))
        })
    }

    /// Light, dark and the picture's own, and any other one behind a plus.
    fn swatches(&self, id: &'static str, chosen: Option<RGB>, target: Target, cx: &Context<Self>) -> Section {
        let mut colors: Vec<RGB> = Vec::new();
        for next in [RGB::LIGHT, RGB::DARK].into_iter().chain(self.editor.read(cx).recipe().lit_colors()) {
            if !colors.iter().any(|known| is_nearly(*known, next)) {
                colors.push(next);
            }
        }
        let (editor, page, is_open) = (self.editor.clone(), cx.weak_entity(), self.settings.open == Some(target));
        section(move |window, cx| {
            let picks = colors.iter().enumerate().map(|(index, own)| {
                let (editor, own) = (editor.clone(), *own);
                swatch((id, index), color(own)).wide().on(chosen == Some(own)).on_click(move |_, _, cx| {
                    editor.act(cx, |editor| editor.change_text(None, |block| target.give(own, block)));
                })
            });
            let (own, now) = touch((id, colors.len()), is_open, false, window, cx);
            let turned = |shown: f32, symbol| {
                let el = div().absolute().inset_0().flex().items_center().justify_center().opacity(shown);
                el.child(icon(symbol, 14.0).text_color(fg()))
            };
            let el = div().id((id, colors.len())).relative().flex_1().min_w_0().h(px(28.0)).rounded(px(8.0));
            let el =
                el.bg(fg().opacity(0.1 + 0.07 * now.hover)).child(turned(1.0 - now.on, Icon::Plus)).child(turned(now.on, Icon::ChevronUp));
            let page = page.clone();
            let more = tipped(wire(el, &own, false), "Another colour")
                .on_click(move |_, window, cx| _ = page.update(cx, |page, cx| page.toggle_color(target, window, cx)));
            div().flex().gap(px(8.0)).children(picks).child(more)
        })
    }
}

#[derive(IntoElement)]
struct FaceButton {
    face: TypeFace,
    is_on: bool,
    pick: Pick<TypeFace>,
}

impl RenderOnce for FaceButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self { face, is_on, pick } = self;
        let id = face.title();
        let (own, now) = touch(id, is_on, false, window, cx);
        let (family, size, weight): (SharedString, f32, FontWeight) = match face {
            TypeFace::Anybody => (poster_family(104.0), 19.0, FontWeight::BLACK),
            TypeFace::Didot => ("Didot".into(), 20.0, FontWeight::BOLD),
            TypeFace::Helvetica => ("Helvetica Neue".into(), 19.0, FontWeight::BOLD),
            TypeFace::Mincho => ("Hiragino Mincho ProN".into(), 20.0, FontWeight::SEMIBOLD),
            TypeFace::Plex => (SANS.into(), 19.0, FontWeight::BOLD),
        };
        let words = div().font_family(family).font_weight(weight).text_size(px(size)).line_height(px(26.0)).child(face.specimen());
        let el = div()
            .id(id)
            .flex_1()
            .min_w_0()
            .h(px(44.0))
            .rounded(px(11.0))
            .flex()
            .items_center()
            .justify_center()
            .bg(fg().opacity((0.09 + 0.08 * now.hover) * (1.0 - now.on) + 0.96 * now.on))
            .text_color(mix(fg(), ground(), now.on))
            .child(words);
        wire(tipped(el, id), &own, false).on_click(move |_, window, cx| pick(face, window, cx))
    }
}

#[derive(IntoElement)]
struct AlignPicker {
    align: Align,
    pick: Pick<Align>,
}

impl RenderOnce for AlignPicker {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self { align, pick } = self;
        let chosen = Align::ALL.iter().position(|own| *own == align).unwrap_or(0);
        let at = eased("align-thumb", chosen as f32, SNAPPY, window, cx).clamp(0.0, 3.0);
        let options = Align::ALL.into_iter().enumerate().map(|(index, own)| {
            let pick = pick.clone();
            let tip = ["Left", "Centred", "Right", "Upright"][index];
            let el = div().id(tip).flex_1().h(px(32.0)).flex().items_center().justify_center().child(strokes(own));
            tipped(el, tip).on_click(move |_, window, cx| pick(own, window, cx))
        });
        // Four parts with 2 points between them.
        let thumb = div().absolute().top_0().h_full().left(gpui::relative(at / 4.0)).w(gpui::relative(0.25));
        let thumb = thumb.child(div().size_full().rounded(px(9.0)).bg(fg().opacity(0.18)));
        div()
            .p(px(3.0))
            .rounded(px(freshcoat_ui::look::RADIUS))
            .bg(fg().opacity(0.07))
            .child(div().relative().flex().child(thumb).children(options))
    }
}

/// Three strokes, lying or hanging.
fn strokes(align: Align) -> impl IntoElement {
    let stroke = |length: f32| {
        let (width, height) = if align == Align::Upright { (1.8, length) } else { (length, 1.8) };
        div().flex_none().w(px(width)).h(px(height)).rounded_full().bg(fg())
    };
    let row = div().flex().children([13.0, 8.0, 11.0].map(stroke));
    match align {
        Align::Upright => row.gap(px(3.5)).items_start(),
        Align::Left => row.flex_col().gap(px(3.0)).items_start(),
        Align::Center => row.flex_col().gap(px(3.0)).items_center(),
        Align::Right => row.flex_col().gap(px(3.0)).items_end(),
    }
}
