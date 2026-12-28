use super::*;
use crate::{palette::Palette, random::Dice, recipe::Layer, shuffler::Shuffler, text_block::PosterLayout};

fn of(shape: ShapeKind, effect: Option<EffectKind>, palette: Palette) -> Recipe {
    Recipe::shaped(shape, [], palette.colors).with_layers(Vec::from_iter(effect.map(Layer::new)))
}

/// Somebody who keeps pours behind reeded glass and throws rings away.
fn learned() -> Taste {
    let (mut taste, free) = (Taste::default(), ShuffleOptions::default());
    for palette in [Palette::EMBER, Palette::COBALT, Palette::MOSS, Palette::PLUM] {
        taste.learn(&of(ShapeKind::Pour, Some(EffectKind::Reeded), palette), &free, true);
        taste.learn(&of(ShapeKind::Echo, Some(EffectKind::Swirl), palette), &free, false);
    }
    taste
}

#[test]
fn palettes_have_the_colours_somebody_would_say() {
    let of = |tint: Tint| Palette::ALL.iter().filter(|palette| Tint::of(&palette.colors) == tint).map(|p| p.id).collect::<Vec<_>>();
    let all = Tint::ALL.map(of);
    assert_eq!(
        all,
        [
            vec!["ember", "rust", "flare", "golden"],
            vec!["moss", "acid", "lagoon"],
            vec!["cobalt"],
            vec!["orchid", "plum", "candy", "iris"],
            vec!["bone", "ice", "sumi"],
            vec!["ring", "spectral", "swiss", "forest", "foil", "sky", "cat"],
        ]
    );
}

#[test]
fn a_picture_has_its_parts() {
    let poster = Layer::text(PosterLayout::Cropped.block(Some("slow"), None));
    let recipe = Recipe::shaped(ShapeKind::Arch, [], Palette::COBALT.colors).with_layers([poster]);
    let parts = [Part::Shape(ShapeKind::Arch), Part::Effect(EffectKind::Text), Part::Plain, Part::Colors(Tint::Blue), Part::Light];
    assert_eq!(Part::of(&recipe), parts);
    assert!(Part::of(&of(ShapeKind::Pour, Some(EffectKind::Stipple), Palette::EMBER)).contains(&Part::Light));
    let mut keys: Vec<_> = Part::all().map(Part::key).collect();
    let mut titles: Vec<_> = Part::all().map(Part::title).collect();
    keys.sort();
    titles.sort();
    let count = keys.len();
    keys.dedup();
    titles.dedup();
    assert_eq!((keys.len(), titles.len()), (count, count));
}

#[test]
fn it_says_nothing_before_the_fifth_answer() {
    let (mut taste, free) = (Taste::default(), ShuffleOptions::default());
    let pour = of(ShapeKind::Pour, Some(EffectKind::Reeded), Palette::EMBER);
    for count in 1..=5 {
        taste.learn(&pour, &free, true);
        assert_eq!(taste.likes().is_empty(), count < 5);
    }
}

#[test]
fn what_is_kept_is_liked_and_what_is_thrown_away_is_not() {
    let taste = learned();
    let (likes, dislikes) = (taste.likes(), taste.dislikes());
    assert!(likes.contains(&Part::Shape(ShapeKind::Pour)) && likes.contains(&Part::Effect(EffectKind::Reeded)));
    assert!(dislikes.contains(&Part::Shape(ShapeKind::Echo)) && dislikes.contains(&Part::Effect(EffectKind::Swirl)));
    assert!(likes.len() <= 3 && dislikes.len() <= 2);
    // Both came in the same colours and on the same ground, so those say nothing.
    assert!(!likes.contains(&Part::Dark) && !dislikes.contains(&Part::Dark));
}

#[test]
fn an_answer_can_be_taken_back_and_a_part_forgotten() {
    let (mut taste, free) = (learned(), ShuffleOptions::default());
    let before = taste.clone();
    let parts = taste.learn(&of(ShapeKind::Foil, None, Palette::FOIL), &free, true);
    taste.unlearn(&parts, true);
    assert_eq!(taste, before);
    taste.forget(Part::Shape(ShapeKind::Pour));
    assert!(taste.lean(Part::Shape(ShapeKind::Pour)) == 0.0 && !taste.likes().contains(&Part::Shape(ShapeKind::Pour)));
    assert!(taste.likes().contains(&Part::Effect(EffectKind::Reeded)));
}

#[test]
fn what_somebody_chose_teaches_nothing() {
    let mut taste = Taste::default();
    let options = ShuffleOptions { shape: Some(ShapeKind::Pour), colors: Some(Palette::EMBER.colors), ..Default::default() };
    let parts = taste.learn(&of(ShapeKind::Pour, Some(EffectKind::Dots), Palette::EMBER), &options, false);
    assert_eq!(parts, [Part::Effect(EffectKind::Dots)]);
}

#[test]
fn old_answers_fade() {
    let (mut taste, free) = (Taste::default(), ShuffleOptions::default());
    let (pour, foil) = (of(ShapeKind::Pour, None, Palette::EMBER), of(ShapeKind::Foil, None, Palette::EMBER));
    for (one, other) in [(&pour, &foil), (&foil, &pour)] {
        for _ in 0..150 {
            taste.learn(one, &free, true);
            taste.learn(other, &free, false);
        }
        let part = Part::Shape(one.shape().expect("a shape"));
        assert!(taste.likes().contains(&part));
        assert!(taste.answers.all() <= Taste::MOST);
    }
}

#[test]
fn it_is_read_whatever_is_there() {
    let taste = learned();
    let text = serde_json::to_string(&taste).expect("text");
    assert_eq!(serde_json::from_str::<Taste>(&text).expect("taste"), taste);
    let odd = r#"{"answers":{"kept":6,"not":"x"},"parts":{"shape.new":{"kept":2,"not":1},"shape.pour":3},"more":1}"#;
    let odd: Taste = serde_json::from_str(odd).expect("taste");
    assert!(odd.likes().is_empty() && serde_json::to_string(&odd).expect("text").contains("shape.new"));
    assert_eq!(serde_json::from_str::<Taste>("[1, 2]").expect("taste"), Taste::default());
}

fn share(taste: &Taste, is: impl Fn(&Recipe) -> bool) -> f32 {
    let (mut dice, options) = (Dice::new(8), ShuffleOptions::default());
    let made = (0..1500).filter(|_| is(&Shuffler::another(&options, taste, &[], &mut dice))).count();
    made as f32 / 1500.0
}

#[test]
fn the_dice_lean_to_what_is_liked_and_never_get_stuck() {
    let (none, taste) = (Taste::default(), learned());
    let is = |shape: ShapeKind| move |recipe: &Recipe| recipe.shape() == Some(shape);
    let (pours, liked) = (share(&none, is(ShapeKind::Pour)), share(&taste, is(ShapeKind::Pour)));
    assert!(liked > pours * 2.0 && liked < 0.6, "{pours} {liked}");
    let (rings, disliked) = (share(&none, is(ShapeKind::Echo)), share(&taste, is(ShapeKind::Echo)));
    assert!(disliked < rings * 0.7 && disliked > 0.0, "{rings} {disliked}");
    for shape in ShapeKind::ALL {
        assert!(share(&taste, is(shape)) > 0.0, "{shape:?} never comes");
    }
}

#[test]
fn without_a_taste_the_dice_roll_as_always() {
    let (mut dice, mut same, options) = (Dice::new(21), Dice::new(21), ShuffleOptions::default());
    for _ in 0..50 {
        let (one, other) = (Shuffler::another(&options, &Taste::default(), &[], &mut dice), Shuffler::recipe(&options, &mut same));
        assert!(one.base == other.base && one.colors == other.colors && one.seed == other.seed && Part::of(&one) == Part::of(&other));
    }
}
