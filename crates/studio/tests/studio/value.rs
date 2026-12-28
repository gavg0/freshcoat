use freshcoat_kit::{EffectKind, PixelSize, RGB};
use freshcoat_render::LivePicture;
use freshcoat_studio::{
    characters::{is_enough, ordered, ramp},
    hsb::HSB,
    setting::{Setting, Style},
};

crate::tests! { [] [
    reads_what_you_type, shows_what_it_reads, colours_survive_hue_and_back, orders_characters_by_ink, drafts_are_small_and_keep_the_shape,
] }

fn reads_what_you_type() {
    let share = Setting::new("a", "A", 0.0..=1.0, None, Style::Percent);
    let whole = Setting::new("b", "B", -90.0..=90.0, None, Style::Whole);
    assert_eq!(["54 %", "54", "250"].map(|text| share.read(text)), [Some(0.54), Some(0.54), Some(1.0)]);
    assert_eq!(["-12°", "\u{2212}12,4", "wide", ""].map(|text| whole.read(text)), [Some(-12.0), Some(-12.0), None, None]);
}

fn shows_what_it_reads() {
    for kind in EffectKind::ALL {
        for setting in kind.params().iter().map(Setting::from) {
            let text = setting.text(*setting.range.end());
            if let Some(value) = setting.read(&text) {
                assert_eq!(setting.text(value), text, "{kind:?}.{}", setting.id);
            }
        }
    }
}

fn colours_survive_hue_and_back() {
    for hex in ["#C8402F", "#1F7A78", "#F4EFE6", "#101010", "#3A3AF0"] {
        let color = RGB::from_hex(hex).expect("a colour");
        let back = HSB::from(color).rgb();
        assert!((back.r - color.r).abs() < 0.002 && (back.g - color.g).abs() < 0.002 && (back.b - color.b).abs() < 0.002, "{hex}");
    }
}

fn orders_characters_by_ink() {
    assert_eq!(ordered("@.+"), ".+@");
    assert_eq!(ramp("@ .\n+", false), " @.+");
    assert_eq!(ramp("@.+", true), " .+@");
    assert!(!is_enough("a ") && is_enough("ab"));
    assert_eq!(ramp(&"ab".repeat(60), false).chars().count(), 64);
}

fn drafts_are_small_and_keep_the_shape() {
    for size in [PixelSize::new(3456, 2234), PixelSize::new(3840, 1600), PixelSize::new(1600, 3840)] {
        let draft = LivePicture::draft_size(size);
        assert!(draft.width.max(draft.height) <= 1401 && (draft.aspect() / size.aspect() - 1.0).abs() < 0.01);
    }
    assert_eq!(LivePicture::draft_size(PixelSize::new(400, 260)), PixelSize::new(400, 260));
}
