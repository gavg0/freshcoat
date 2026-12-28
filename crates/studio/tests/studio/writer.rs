//! Writing on the picture: what the keys, the mouse and macOS's input methods do to the words.

use freshcoat_kit::{Layer, PosterLayout, Size};
use freshcoat_studio::{
    editor::{Hand, StudioEditor},
    text_geometry::{Spot, caret},
    writer::{Writer, Written},
};
use gpui::{AppContext, AsyncApp, Context, Empty, Entity, EntityInputHandler, KeyDownEvent, Keystroke, Render, Window, WindowOptions};

use crate::editor::recipe;

crate::tests! { [
    letters_go_in_at_the_caret, whole_letters_are_erased_and_undone_as_one_step, words_and_lines, the_selection_is_replaced,
    half_typed_japanese_is_shown_and_then_confirmed, a_dead_key_becomes_its_letter, places_are_counted_as_macos_does,
    a_double_click_takes_a_word, keys_that_end_it,
] [] }

const DISPLAY: Size = Size::new(1728.0, 1117.0);

struct Blank;

impl Render for Blank {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl gpui::IntoElement {
        Empty
    }
}

/// A writer in a window nobody sees, with the caret at the end of those words.
async fn write(
    words: &str,
    cx: &AsyncApp,
    test: impl FnOnce(&Entity<Writer>, &Entity<StudioEditor>, &mut Window, &mut gpui::App) + 'static,
) {
    let mut block = PosterLayout::Centre.block(None, None);
    block.words = words.to_owned();
    let made = cx.update(|cx| cx.open_window(WindowOptions { show: false, focus: false, ..Default::default() }, |_, cx| cx.new(|_| Blank)));
    let window = made.await.expect("a window");
    let done = window.update(&mut cx.clone(), |_, window, cx| {
        let layer = Layer::text(block);
        let id = layer.id;
        let editor = cx.new(|_| StudioEditor::new(recipe(&[layer]), "Words", None, None));
        let writer = cx.new(|cx| Writer::new(editor.clone(), id, usize::MAX, DISPLAY, cx));
        test(&writer, &editor, window, cx);
        window.remove_window();
    });
    done.expect("still open");
}

fn text(editor: &Entity<StudioEditor>, cx: &gpui::App) -> String {
    editor.read(cx).recipe().layers[0].text.clone().expect("words").words
}

fn key(writer: &Entity<Writer>, keys: &str, window: &mut Window, cx: &mut gpui::App) -> Written {
    let mut last = Written::Other;
    for key in keys.split(' ') {
        let keystroke = Keystroke::parse(String::leak(key.to_owned())).expect("a key");
        let event = KeyDownEvent { keystroke, is_held: false, prefer_character_input: false, layout: None };
        last = writer.update(cx, |writer, cx| writer.key(&event, window, cx));
    }
    last
}

fn type_in(writer: &Entity<Writer>, words: &str, window: &mut Window, cx: &mut gpui::App) {
    writer.update(cx, |writer, cx| writer.replace_text_in_range(None, words, window, cx));
}

async fn letters_go_in_at_the_caret(cx: AsyncApp) {
    write("Halo", &cx, |writer, editor, window, cx| {
        type_in(writer, "s", window, cx);
        assert_eq!(text(editor, cx), "Halos");
        key(writer, "left left enter", window, cx);
        assert_eq!(text(editor, cx), "Hal\nos");
        key(writer, "cmd-up", window, cx);
        type_in(writer, "é", window, cx);
        assert_eq!(text(editor, cx), "éHal\nos");
    })
    .await;
}

async fn whole_letters_are_erased_and_undone_as_one_step(cx: AsyncApp) {
    write("a👩‍🚀é", &cx, |writer, editor, window, cx| {
        key(writer, "backspace backspace", window, cx);
        assert_eq!(text(editor, cx), "a");
        key(writer, "left delete", window, cx);
        assert_eq!(text(editor, cx), "");
        editor.act(cx, StudioEditor::undo);
        assert_eq!(text(editor, cx), "a👩‍🚀é");
        // The caret was at the start of nothing and is still somewhere in the words.
        type_in(writer, "b", window, cx);
        assert_eq!(text(editor, cx), "ba👩‍🚀é");
    })
    .await;
}

async fn words_and_lines(cx: AsyncApp) {
    write("Slow hours\nof light", &cx, |writer, editor, window, cx| {
        key(writer, "alt-backspace", window, cx);
        assert_eq!(text(editor, cx), "Slow hours\nof ");
        key(writer, "up cmd-left", window, cx);
        type_in(writer, "+", window, cx);
        assert_eq!(text(editor, cx), "+Slow hours\nof ");
        key(writer, "cmd-right cmd-backspace", window, cx);
        assert_eq!(text(editor, cx), "\nof ");
        key(writer, "cmd-down cmd-backspace cmd-backspace", window, cx);
        assert_eq!(text(editor, cx), "");
    })
    .await;
}

async fn the_selection_is_replaced(cx: AsyncApp) {
    write("Slow halo", &cx, |writer, editor, window, cx| {
        key(writer, "alt-shift-left", window, cx);
        assert_eq!(writer.read(cx).chosen(&editor.read(cx).text().cloned().expect("words")).len(), 1);
        type_in(writer, "arch", window, cx);
        assert_eq!(text(editor, cx), "Slow arch");
        key(writer, "cmd-a", window, cx);
        type_in(writer, "X", window, cx);
        assert_eq!(text(editor, cx), "X");
    })
    .await;
}

async fn half_typed_japanese_is_shown_and_then_confirmed(cx: AsyncApp) {
    write("A", &cx, |writer, editor, window, cx| {
        let compose = |words: &str, window: &mut Window, cx: &mut gpui::App| {
            writer.update(cx, |writer, cx| writer.replace_and_mark_text_in_range(None, words, None, window, cx));
        };
        compose("h", window, cx);
        compose("ひ", window, cx);
        compose("ひかり", window, cx);
        assert_eq!(text(editor, cx), "Aひかり");
        let marked = writer.update(cx, |writer, cx| writer.marked_text_range(window, cx));
        assert_eq!(marked, Some(1..4));
        assert_eq!(writer.read(cx).composing(&editor.read(cx).text().cloned().expect("words")).len(), 1);
        type_in(writer, "光", window, cx);
        assert_eq!(text(editor, cx), "A光");
        assert_eq!(writer.update(cx, |writer, cx| writer.marked_text_range(window, cx)), None);
        editor.act(cx, StudioEditor::undo);
        assert_eq!(text(editor, cx), "A");
    })
    .await;
}

async fn a_dead_key_becomes_its_letter(cx: AsyncApp) {
    write("caf", &cx, |writer, editor, window, cx| {
        writer.update(cx, |writer, cx| writer.replace_and_mark_text_in_range(None, "´", None, window, cx));
        assert_eq!(text(editor, cx), "caf´");
        type_in(writer, "é", window, cx);
        assert_eq!(text(editor, cx), "café");
    })
    .await;
}

async fn places_are_counted_as_macos_does(cx: AsyncApp) {
    write("👩‍🚀光", &cx, |writer, _, window, cx| {
        writer.update(cx, |writer, cx| {
            let selection = writer.selected_text_range(false, window, cx).expect("a caret");
            assert_eq!(selection.range, 6..6);
            let mut actual = None;
            assert_eq!(writer.text_for_range(5..6, &mut actual, window, cx).as_deref(), Some("光"));
            assert_eq!(actual, Some(5..6));
        });
    })
    .await;
}

async fn a_double_click_takes_a_word(cx: AsyncApp) {
    write("Slow halo", &cx, |writer, editor, window, cx| {
        let block = editor.read(cx).text().cloned().expect("words");
        let place = caret(&block, 7, DISPLAY);
        let spot = Spot::new(place.mid_x(), place.mid_y());
        writer.update(cx, |writer, cx| writer.press(spot, false, 2, cx));
        type_in(writer, "day", window, cx);
        assert_eq!(text(editor, cx), "Slow day");
        writer.update(cx, |writer, cx| writer.press(spot, false, 3, cx));
        type_in(writer, "", window, cx);
        assert_eq!(text(editor, cx), "");
    })
    .await;
}

async fn keys_that_end_it(cx: AsyncApp) {
    write("Halo", &cx, |writer, editor, window, cx| {
        for end in ["escape", "tab", "cmd-enter"] {
            assert!(matches!(key(writer, end, window, cx), Written::Finished), "{end}");
        }
        for other in ["cmd-z", "a", "cmd-s"] {
            assert!(matches!(key(writer, other, window, cx), Written::Other), "{other}");
        }
        assert_eq!(text(editor, cx), "Halo");
    })
    .await;
}
