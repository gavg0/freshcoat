use std::{collections::HashSet, sync::Arc};

use super::{
    colour::{apart, hue_of},
    *,
};
use crate::{Dice, Palette, PhotoBase, json};

fn made(style: &Arc<Style>, count: usize, wish: Wish) -> Vec<Made> {
    deal(style, count, &mut Dice::new(7)).iter().map(|card| card.make(&wish)).collect()
}

fn every_kind() -> Vec<Arc<Style>> {
    let all = Style::all();
    let pairs = all.iter().enumerate().flat_map(|(at, one)| all[at + 1..].iter().map(|other| Arc::new(Style::both(one, other))));
    let mix = Style::mix(&MIX_SHAPES, &MIX_TOPS, &[]).map(Arc::new);
    all.iter().cloned().chain(pairs).chain(mix).collect()
}

#[test]
fn eleven_styles_come_along_and_print_is_none_of_them() {
    let ids: Vec<_> = Style::all().iter().map(|style| style.id.as_str()).collect();
    assert_eq!(ids, ["velvet", "paint", "rain", "north", "blocks", "peaks", "ribs", "chrome", "sheets", "frost", "soft"]);
    assert!(Style::all().iter().all(|style| !style.line.is_empty() && style.covers.len() == 1 && style.colors.len() >= 10));
    assert_eq!(Style::named("Wet Paint").map(|style| style.id.clone()), Some("paint".into()));
    assert!(Style::named("print").is_none());
}

/// Every one of them opens in the Studio, and none can be further than a slider goes.
#[test]
fn whatever_is_asked_for_is_a_picture_like_any_other() {
    for style in every_kind() {
        for wild in [0.0, Wish::MIDDLE, 0.7, 1.0] {
            for hue in [None, Some(Hue::Blue), Some(Hue::White)] {
                for made in made(&style, 6, Wish { hue, wild }) {
                    let recipe = &made.recipe;
                    let Base::Shape(shape, values) = &recipe.base else { panic!("a photo") };
                    let of_layers = recipe.layers.iter().map(|layer| (layer.kind.params(), &layer.values));
                    for (params, values) in of_layers.chain([(shape.params(), values)]) {
                        assert_eq!(values.len(), params.len());
                        for param in params {
                            assert!(param.range.contains(&values[param.id]), "{}: {} is {}", style.name, param.title, values[param.id]);
                            assert_eq!(values[param.id], param.snapped(values[param.id]));
                        }
                    }
                    let file = json::to_vec(recipe).expect("it is written");
                    assert_eq!(&serde_json::from_slice::<Recipe>(&file).expect("and read"), recipe);
                }
            }
        }
    }
}

#[test]
fn the_same_card_gives_the_same_picture_and_a_wish_changes_only_what_it_is_about() {
    for style in Style::all() {
        for card in deal(style, 12, &mut Dice::new(3)) {
            let (plain, again) = (card.make(&Wish::default()), card.make(&Wish::default()));
            assert_eq!(plain, again);
            let blue = card.make(&Wish { hue: Some(Hue::Blue), ..Wish::default() }).recipe;
            assert_eq!((&plain.recipe.base, &plain.recipe.layers, plain.recipe.seed), (&blue.base, &blue.layers, blue.seed));
            let wilder = card.make(&Wish { wild: 0.6, ..Wish::default() }).recipe;
            assert_eq!((plain.recipe.shape(), plain.recipe.seed), (wilder.shape(), wilder.seed));
            let kinds = |recipe: &Recipe| recipe.layers.iter().map(|layer| (layer.id, layer.kind)).collect::<Vec<_>>();
            assert_eq!(kinds(&plain.recipe), kinds(&wilder));
        }
    }
}

#[test]
fn every_style_comes_in_every_colour() {
    for style in every_kind() {
        for hue in Hue::ALL {
            for made in made(&style, 8, Wish { hue: Some(hue), wild: Wish::MIDDLE }) {
                let own = hue_of(&made.recipe.colors);
                let is_it = match (hue.degrees(), own) {
                    // The darkest and palest sets lose some of it at the ends of what a display can show.
                    (Some(wanted), Some(own)) => apart(wanted, own) < 34.0,
                    // A pale one stays pale.
                    (Some(_), None) => made.recipe.colors.iter().any(|color| color.chroma() > 0.03),
                    (None, own) => own.is_none(),
                };
                assert!(is_it, "{} in {}: {own:?} {:?}", style.name, hue.title(), made.recipe.colors.map(|color| color.hex()));
            }
        }
    }
}

#[test]
fn no_colours_come_again_before_all_have_been_there() {
    let rain = Style::named("rain").expect("it is there");
    let cards = deal(&rain, rain.colors.len(), &mut Dice::new(1));
    for (at, card) in cards.iter().enumerate() {
        assert!(cards[at + 1..].iter().all(|other| other.own != card.own));
    }
}

#[test]
fn names_say_the_colour_and_come_only_once() {
    let mut used = HashSet::new();
    let rain = Style::named("rain").expect("it is there");
    for made in made(&rain, 600, Wish { hue: Some(Hue::Blue), wild: 0.4 }) {
        let name = made.name(|name| used.contains(name));
        assert!(name.contains("Rain") && !name.contains("Rainy"), "{name}");
        used.insert(name);
    }
    assert_eq!(used.len(), 600);
    let longest =
        every_kind().iter().flat_map(|style| made(style, 30, Wish::default())).map(|made| made.name(|_| false).chars().count()).max();
    assert!(longest <= Some(22), "{longest:?}");
    let calls = |name| names::noun(name);
    assert_eq!(calls("Night Rain 2").as_deref(), Some("Rain"));
    assert_eq!(calls("Tree, reeded glass").as_deref(), Some("Glass"));
    assert_eq!(calls("2026-12-28 at 17.03"), None);
    assert_eq!(calls("Everything I ever liked"), None);
    assert_eq!(calls("Donaudampfschifffahrt"), None);
}

/// Dark petrol with thin pink edges was once called "Blush Chrome".
#[test]
fn a_name_goes_by_what_is_seen() {
    let petrol = [0x04070A, 0x0A2A30, 0x0FA3A0, 0xFF4F8B, 0xFFF0E0].map(RGB::code);
    let pink = [0x050507, 0x0B3A44, 0xC81E8C, 0xFF4F8B, 0xF4FBFF].map(RGB::code);
    let word = |shape, colors| {
        let name = names::name(&Recipe::shaped(shape, [], colors), "Chrome", 0.0, |_| false);
        name.split(' ').next().map(str::to_owned).expect("a colour")
    };
    assert_eq!([petrol, pink].map(|colors| word(ShapeKind::Foil, colors)), ["Lagoon", "Lagoon"]);
    assert_eq!(word(ShapeKind::Cloth, pink), "Rose", "cloth shows its middle");
}

#[test]
fn like_one_takes_after_it() {
    let layers = [Layer::with(EffectKind::Reeded, [("count", 12.0)]), Layer { is_on: false, ..Layer::new(EffectKind::Frost) }];
    let own = Recipe::shaped(ShapeKind::Pour, [("scale", 0.6)], Palette::PLUM.colors).with_grain(0.3).with_layers(layers);
    let photo = Recipe::plain(PhotoBase::mac("Tree"));
    let style = Style::like("one", "Late Swim", &[photo.clone(), own.clone()]).expect("there is something to take after");
    let style = Arc::new(style);
    assert_eq!(style.covers[0].layers, own.layers);
    for made in made(&style, 24, Wish::default()) {
        let recipe = made.recipe;
        assert_eq!((recipe.shape(), recipe.grain), (Some(ShapeKind::Pour), 0.3));
        assert_eq!(recipe.layers.iter().map(|layer| layer.kind).collect::<Vec<_>>(), [EffectKind::Reeded]);
        assert!((recipe.layers[0].values["count"] - 12.0).abs() <= 21.0 * 0.22 + 0.5);
        let (is, was) = (hue_of(&recipe.colors), hue_of(&own.colors));
        assert!(apart(is.expect("a colour"), was.expect("a colour")) < 40.0);
    }
    assert!(Style::like("none", "Trees", &[photo]).is_none(), "a photo has no shape to take after");
}

#[test]
fn a_collection_gives_pictures_like_each_of_its_own() {
    let one = Recipe::shaped(ShapeKind::Cloth, [], Palette::EMBER.colors);
    let two = Recipe::shaped(ShapeKind::Pools, [], Palette::COBALT.colors).with_layers([Layer::new(EffectKind::Streaks)]);
    let style = Arc::new(Style::like("two", "Slow Nights", &[one, two]).expect("two to take after"));
    let shapes: HashSet<_> = made(&style, 30, Wish::default())
        .into_iter()
        .map(|made| (made.recipe.shape(), made.recipe.layers.first().map(|layer| layer.kind)))
        .collect();
    assert_eq!(shapes, HashSet::from([(Some(ShapeKind::Cloth), None), (Some(ShapeKind::Pools), Some(EffectKind::Streaks))]));
}

#[test]
fn two_together_have_the_shape_of_one_and_the_glass_of_the_other() {
    let of = |one: &str, other: &str| {
        let [one, other] = [one, other].map(|id| Style::named(id).expect("it is there"));
        let both = Arc::new(Style::both(&one, &other));
        assert_eq!(both.covers.len(), 2);
        made(&both, 40, Wish::default())
            .into_iter()
            .map(|made| (made.recipe.shape().expect("a shape"), made.recipe.layers.iter().map(|layer| layer.kind).collect::<Vec<_>>()))
            .collect::<HashSet<_>>()
    };
    let sheets = of("sheets", "ribs");
    assert!(sheets.iter().all(|(shape, top)| *shape == ShapeKind::Sheets && top[0] == EffectKind::Reeded), "{sheets:?}");
    // Neither has glass: then both shapes come as they are.
    let shapes = [ShapeKind::Cloth, ShapeKind::Sheets, ShapeKind::Foil, ShapeKind::Pleats];
    assert_eq!(of("velvet", "chrome"), shapes.map(|shape| (shape, vec![])).into());
}

#[test]
fn thin_lines_are_never_drawn_on_a_ground_as_light_as_they_are() {
    let pale = Style::like("pale", "Paper", &[Recipe::shaped(ShapeKind::Pour, [], Palette::ICE.colors.map(|_| RGB::code(0xEAF3EE)))]);
    let ranges = Style::named("mountains").expect("it is there");
    let both = Arc::new(Style::both(&ranges, &pale.expect("a shape")));
    for made in made(&both, 40, Wish::default()) {
        let light = made.recipe.colors.map(|color| color.lab()[0]);
        if made.recipe.shape() == Some(ShapeKind::Terrain) {
            assert!(light[0] < 0.42 && light[2..].iter().sum::<f32>() / 3.0 - light[0] > 0.2, "{light:?}");
        }
    }
}

#[test]
fn a_wall_goes_from_red_to_pink_and_one_colour_from_dark_to_light() {
    let cloth = |palette: Palette| Recipe::shaped(ShapeKind::Cloth, [], palette.colors);
    let place = |palette: Palette| order(&cloth(palette), None);
    assert!(place(Palette::EMBER) < place(Palette::GOLDEN) && place(Palette::GOLDEN) < place(Palette::LAGOON));
    assert!(place(Palette::LAGOON) < place(Palette::COBALT) && place(Palette::COBALT) < place(Palette::BONE));
    let dark = |palette: Palette| order(&cloth(palette), Some(Hue::Blue));
    assert!(dark(Palette::COBALT) < dark(Palette::ICE));
}

#[test]
fn colours_have_the_names_people_use() {
    assert!(Hue::ALL.iter().all(|hue| Hue::named(hue.title()) == Some(*hue)));
    assert_eq!((Hue::named("purple"), Hue::named(" GREY "), Hue::named("tartan")), (Some(Hue::Violet), Some(Hue::White), None));
}
