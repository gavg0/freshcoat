//! Shapes and effects from files, on the graphics chip. In a process of their own, as in freshcoat-kit's tests.

mod common;

use std::collections::BTreeSet;
use std::fmt::Write;
use std::sync::Arc;
use std::time::{Duration, Instant};

use common::{Library, NoPhotos};
use freshcoat_kit::own::{LIMIT, skeleton};
use freshcoat_kit::{
    Base, EffectKind, Layer, Own, OwnFile, Palette, Param, ParamStyle, PixelSize, PosterLayout, Recipe, ShapeKind, Tray, Values,
};
use freshcoat_render::{
    Bend, Cancel, Composer, Face, PictureCache, Quality, Shot, Tried, WallpaperRenderer, last_name, moves, tried, unfinished,
};

const SHADER: &str = include_str!("../src/shader.metal");

/// The functions of the included shapes: name and text.
fn functions() -> Vec<(String, String)> {
    let start = SHADER.find("// Soft pools of colour").expect("the shapes");
    let shapes = &SHADER[start..SHADER.find("constexpr sampler S0").expect("their end")];
    let mut all: Vec<(String, String)> = Vec::new();
    for line in shapes.lines().filter(|line| !line.starts_with("//")) {
        if let Some(rest) = line.strip_prefix("static ") {
            let name = rest.split_whitespace().nth(1).and_then(|rest| rest.split('(').next()).expect("a name");
            all.push((name.to_owned(), String::new()));
        }
        if let Some((_, text)) = all.last_mut() {
            let _ = writeln!(text, "{line}");
        }
    }
    all
}

/// An included shape as somebody would copy it into a file.
fn as_file(kind: ShapeKind, title: &str) -> String {
    let case = format!("case {}:c=", kind.kernel());
    let in_base = SHADER.split(&case).nth(1).and_then(|rest| rest.split('(').next());
    let name = in_base.unwrap_or(kind.raw_value());
    assert!(in_base.is_some() || SHADER.contains(&format!("\nALONE({name})\n")), "nothing draws {kind:?}");
    let all = functions();
    let (mut wanted, mut open) = (BTreeSet::new(), vec![name.to_owned()]);
    while let Some(name) = open.pop() {
        let Some((_, text)) = all.iter().find(|(known, _)| *known == name) else { continue };
        if wanted.insert(name) {
            open.extend(all.iter().filter(|(other, _)| text.contains(&format!("{other}("))).map(|(other, _)| other.clone()));
        }
    }
    let mut text = format!("// shape: {title}\n");
    let slots = kind.params().iter().map(|param| param.slot + 1).max().unwrap_or(0);
    for slot in 0..slots {
        let Some(param) = kind.params().iter().find(|param| param.slot == slot) else {
            let _ = writeln!(text, "// slider: Nothing {slot}, 0 to 1, starts at 0");
            continue;
        };
        let (low, high) = (param.range.start(), param.range.end());
        match param.style {
            ParamStyle::Choice(names) => {
                let _ = writeln!(text, "// slider: {}, {}, starts at {}", param.title, names.join(" or "), names[param.standard as usize]);
            }
            style => {
                let style = format!("{style:?}").to_lowercase();
                let _ = writeln!(text, "// slider: {}, {low} to {high}, starts at {}, {style}", param.title, param.standard);
            }
        }
    }
    text.extend(all.iter().filter(|(name, _)| wanted.contains(name)).map(|(_, text)| text.as_str()));
    text
}

fn put(id: &str, text: &str) -> Own {
    Own::put(OwnFile::read(id, text).unwrap_or_else(|mistakes| panic!("{id}: {mistakes:?}")))
}

fn image(recipe: &Recipe) -> Vec<u8> {
    let picture = WallpaperRenderer::shared().image(recipe, PixelSize::new(320, 200), Quality::Full, &NoPhotos, &Cancel::new());
    picture.expect("a picture").drawn().expect("its pixels").bgra.to_vec()
}

/// "The same function an included shape has, so one can become the other by copying."
#[test]
fn every_included_shape_works_as_a_file_and_looks_the_same() {
    let renderer = WallpaperRenderer::shared();
    let mut most = 0;
    for kind in ShapeKind::ALL {
        let text = as_file(kind, &format!("Copied {}", kind.title()));
        let id = format!("copied-{}", kind.raw_value());
        let tried = tried(&renderer, &id, &text);
        println!(
            "{:<10} most {:>7}  {:>6.1} ms/Mpx {:>6.1} times  {:?} {:?}",
            kind.title(),
            tried.most,
            tried.speed,
            tried.weight,
            tried.mistakes,
            tried.hints
        );
        assert!(tried.works(), "{kind:?}: {:?}", tried.mistakes);
        most = most.max(tried.most);
        let own = put(&id, &text);
        let colors = kind.palettes()[0].colors;
        let mut values = Values::new();
        for (param, own) in kind
            .params()
            .iter()
            .flat_map(|param| own.file().expect("it").params.iter().filter(|own| own.slot == param.slot).map(move |own| (param, own)))
        {
            values.insert(own.id.to_owned(), param.standard);
        }
        let (included, copied) =
            (image(&Recipe::shaped(kind, [], colors)), image(&Recipe::new(Base::Shape(ShapeKind::Own(own), values), colors)));
        let apart = apart(&included, &copied);
        assert!(apart < 0.6, "{kind:?} is {apart} apart");
    }
    println!("most {most} of {LIMIT}");
}

/// They came in from these files, and whoever has one has pictures made with it. A file counts what it costs, so the last bit is
/// rounded another way here and there.
#[test]
fn what_came_in_draws_what_its_file_draws() {
    let is_same = |one: &[u8], other: &[u8]| {
        let others = one.iter().zip(other).filter(|(a, b)| a != b).count();
        one.iter().zip(other).all(|(a, b)| a.abs_diff(*b) <= 1) && others * 500 < one.len()
    };
    for (kind, text) in [(ShapeKind::Pleats, include_str!("data/pleats.metal"))] {
        let own = put(kind.raw_value(), text);
        assert_eq!(own.came_in(), Some(kind));
        for turn in 0..8 {
            let at = |param: &Param| {
                let (low, high) = (*param.range.start(), *param.range.end());
                if turn == 0 { param.standard } else { low + (high - low) * ((turn * 5 + param.slot * 3) % 8) as f32 / 7.0 }
            };
            let values: Values = kind.params().iter().map(|param| (param.id.to_owned(), at(param))).collect();
            let palettes = kind.palettes();
            let colors = palettes[turn % palettes.len()].colors;
            let recipe = |kind| Recipe::new(Base::Shape(kind, values.clone()), colors).with_seed(turn as f32 * 3.7).with_grain(0.12);
            let (included, file) = (recipe(kind), recipe(ShapeKind::Own(own)));
            assert!(is_same(&image(&included), &image(&file)), "{kind:?} {turn}");
            WallpaperRenderer::shared().prepare_own(&file).expect("its shaders");
            let frame = |recipe: Recipe| {
                let mut composer = Composer::new(WallpaperRenderer::shared(), Arc::new(NoPhotos));
                let (shot, size) = (Shot::of(Face::Picture(Arc::new(recipe))), PixelSize::new(320, 200));
                composer.compose(&shot, 0.3, size, 1.0, &Cancel::new()).expect("a frame").bgra
            };
            assert!(is_same(&frame(included), &frame(file)), "{kind:?} {turn} as it moves");
        }
    }
}

fn shape(name: &str, code: &str) -> String {
    format!("// shape: {name}\n// slider: Length, 0.2 to 1.6, starts at 0.9, percent\n{code}\n")
}

fn says(name: &str, code: &str) -> (Tried, String) {
    let tried = tried(&WallpaperRenderer::shared(), &Own::id_for(name), &shape(name, code));
    let text = tried.mistakes.iter().chain(&tried.hints).map(ToString::to_string).collect::<Vec<_>>().join("\n");
    (tried, text)
}

/// Whatever the numbers in it are, one pixel costs no more than `LIMIT`, so the chip is always back soon.
#[test]
fn nothing_goes_on_for_ever() {
    let loops = [
        ("Sines", "float s=u.x; for(int i=0;i<2000000000;i++){\n s+=sin(s+i); }\n return float4(s);"),
        ("While", "float s=u.x; while(true) s+=1; return float4(s);"),
        ("Twice", "float s=u.x; do { for(;;) { s+=fbm(u+s,12); } } while(true); return float4(s);"),
        ("Late", "float s=0; if(q.a.x>1.5) for(int i=0;i>=0;i+=0) s+=1; return float4(s);"),
        ("Large", "float s=0; if(q.size.x>9000) for(;;) s+=tan(s); return float4(s);"),
    ];
    for (name, code) in loops {
        let started = Instant::now();
        let (tried, text) = says(name, &format!("static float4 f(float2 u, constant P &q) {{ {code} }}"));
        assert!(!tried.works() && text.contains("too long"), "{name}: {text}");
        assert_eq!(tried.mistakes[0].line, Some(3), "{name}: {text}");
        assert!(started.elapsed() < Duration::from_secs(20), "{name} took {:?}", started.elapsed());
    }
    // One that got by, because it only does it for one seed. It still ends, and at what it was allowed.
    let text =
        shape("Sly", "static float4 f(float2 u, constant P &q) { float s=0; if(q.seed==77) for(;;) s+=sin(s); return float4(s+u.x); }");
    let tried = tried(&WallpaperRenderer::shared(), "sly", &text);
    assert!(tried.works() && tried.limit() <= LIMIT / 20, "{tried:?}");
    let file = tried.allow(OwnFile::read("sly", &text).expect("a file"));
    let recipe = Recipe::shaped(ShapeKind::Own(Own::put(file)), [], Palette::PLUM.colors).with_seed(77.0);
    let started = Instant::now();
    image(&recipe);
    assert!(started.elapsed() < Duration::from_secs(5), "{:?}", started.elapsed());
}

#[test]
fn a_mistake_has_the_line_of_the_file() {
    let (_, text) = says("Typo", "\nstatic float4 f(float2 u, constant P &q) {\n  float a = u.x;\n  return flot4(a);\n}");
    assert!(text.starts_with("Line 6:"), "{text}");
    let (_, text) = says("Kinds", "static float4 f(float2 u, constant P &q) {\n  float3 a = u;\n  return float4(b, 1);\n}");
    assert!(text.contains("Line 4:") && text.contains("Line 5:"), "{text}");
    for (name, code) in [
        ("Bracket", "static float4 f(float2 u, constant P &q) { return float4(1;\n}"),
        ("Half", "static float4 f(float2 u, constant P &q) { return"),
    ] {
        let (tried, text) = says(name, code);
        assert!(!tried.works() && !text.contains("own_"), "{text}");
    }
    let (_, text) = says(
        "Memory",
        "static float4 f(float2 u, constant P &q) { float4x4 a[256]; for(int i=0;i<256;i++) a[i]=float4x4(u.x*i); float4 s=0; for(int i=0;i<256;i++) s+=a[int(u.y*i)][0]; return s; }",
    );
    println!("{text}");
}

#[test]
fn hints_say_what_would_make_it_better() {
    let hint = |name: &str, code: &str| {
        let (tried, text) = says(name, &format!("static float4 f(float2 u, constant P &q) {{ {code} }}"));
        assert!(tried.works(), "{name}: {text}");
        text
    };
    assert!(hint("Flat", "return float4(pal(q,.4)+q.seed*0,1);").contains("the same colour"));
    assert!(hint("Alike", "return float4(pal(q,u.x),1);").contains("q.seed"));
    assert!(hint("Holes", "return float4(pal(q,sqrt(u.x)+vn(u+q.seed)),1)/step(0,u.y);").contains("no colour"));
    assert!(hint("Jumps", "return float4(pal(q,fbm(u+q.seed M(+cos(q.phase)),3)),1);").contains("begin with the still"));
    assert!(hint("Leaps", "return float4(pal(q,fbm(u+q.seed M(+q.phase*.5),3)),1);").contains("end where it began"));
    assert!(hint("Stands", "return float4(pal(q,fbm(u+q.seed M(+0*q.phase),3)),1);").contains("nothing moves"));
    assert_eq!(hint("Good", "return float4(pal(q,fbm(u*q.a.x+q.seed M(+ring(q.phase,0,.3)),3)),1);"), "");
}

const DUSK: &str = "// effect: Dusk\n// slider: Amount, 0 to 1, starts at 0.5\nstatic float3 dusk(float3 c, float2 uv, float2 p, uint2 px, texture2d<float> s, constant P &q) { return mix(c, s.sample(S, 1 - uv).rgb * float3(1, .4, .2), q.a.x); }\n";
const RAIN: &str = "// shape: Night Rain\nstatic float4 rain(float2 u, constant P &q) { float f = fbm(u * float2(6, .4) + q.seed M(+ring(q.phase, 0, .3)), 4); return float4(pal(q, f * f * 1.6), 1); }\n";

fn apart(a: &[u8], b: &[u8]) -> f64 {
    a.iter().zip(b).map(|(a, b)| u64::from(a.abs_diff(*b))).sum::<u64>() as f64 / a.len() as f64
}

#[test]
fn what_somebody_begins_with_works() {
    for tray in [Tray::Shape, Tray::Glass, Tray::Print, Tray::Bend, Tray::Light] {
        let text = skeleton(tray, "To Begin");
        let tried = tried(&WallpaperRenderer::shared(), "to-begin", &text);
        assert!(tried.works() && tried.hints.is_empty(), "{tried:?}");
        let file = OwnFile::read("to-begin", &text).expect("a file");
        assert_eq!((file.is_effect, file.title, file.moves), (tray != Tray::Shape, "To Begin", tray == Tray::Shape));
        assert!(!file.is_effect || file.tray == tray);
    }
}

#[test]
fn an_effect_from_a_file_lies_on_the_picture() {
    let tried = tried(&WallpaperRenderer::shared(), "dusk", DUSK);
    assert!(tried.works() && tried.hints.is_empty() && tried.most < 200, "{tried:?}");
    let dusk = EffectKind::Own(put("dusk", DUSK));
    let plain = Recipe::shaped(ShapeKind::Halo, [], Palette::EMBER.colors);
    let with = |amount: f32| image(&plain.clone().with_layers([Layer::with(dusk, [("amount", amount)])]));
    assert!(apart(&image(&plain), &with(0.0)) < 0.2);
    assert!(apart(&image(&plain), &with(1.0)) > 3.0);
}

/// The file goes, the picture stays. The file comes back, and so does the picture.
#[test]
fn a_picture_without_its_file_shows_how_it_looked_last() {
    let library = Library::new();
    let (shelf, size) = (library.shelf(), PixelSize::new(320, 200));
    let draw = |recipe: &Recipe| {
        let picture = WallpaperRenderer::shared().image(recipe, size, Quality::Full, &*shelf, &Cancel::new()).expect("a picture");
        picture.drawn().expect("its pixels").bgra.to_vec()
    };
    let rain = put("night-rain", RAIN);
    let recipe = Recipe::shaped(ShapeKind::Own(rain), [], Palette::PLUM.colors)
        .with_layers([Layer::new(EffectKind::Reeded), Layer::text(PosterLayout::Centre.block(Some("Rain"), None))]);
    let (there, key) = (draw(&recipe), PictureCache::key(&recipe, size));
    let last = WallpaperRenderer::shared().image(&unfinished(&recipe), PixelSize::new(1280, 800), Quality::Full, &*shelf, &Cancel::new());
    let name = last_name(&recipe);

    assert!(rain.take_away());
    let without = PictureCache::key(&recipe, size);
    assert!(without != key && last_name(&recipe) == name);
    // Never drawn on this Mac: a shape that is there, in its colours.
    assert!(apart(&draw(&recipe), &there) > 3.0);
    last.expect("the last one").write(&library.0.last_drawn(&name), 0.94).expect("a file");
    let shown = draw(&recipe);
    assert!(apart(&shown, &there) < 4.0, "{}", apart(&shown, &there));
    // Its grain and its dark corners are still its own.
    assert!(apart(&draw(&recipe.clone().with_grain(0.8).with_vignette(0.9)), &shown) > 3.0);
    // The film has it too, and it stands still.
    assert!(!moves(&recipe));
    let mut composer = Composer::new(WallpaperRenderer::shared(), shelf.clone());
    let shot = Shot::of(Face::Picture(Arc::new(recipe.clone())));
    let frame = composer.compose(&shot, 0.4, size, 1.0, &Cancel::new()).expect("a frame");
    assert!(apart(&frame.bgra, &there) < 6.0, "{}", apart(&frame.bgra, &there));

    put("night-rain", RAIN);
    assert_eq!((draw(&recipe), PictureCache::key(&recipe, size)), (there, key));
    put("night-rain", &RAIN.replace("* 1.6", "* 1.2"));
    let changed = PictureCache::key(&recipe, size);
    assert!(changed != PictureCache::key(&Recipe { seed: 2.0, ..recipe.clone() }, size) && changed != without);
    rain.take_away();
    assert!(PictureCache::key(&recipe, size) != without, "it would show the one of the older file");
}

#[test]
fn the_film_moves_and_bends_it() {
    let recipe = Recipe::shaped(ShapeKind::Own(put("moving-rain", &RAIN.replace("Night", "Moving"))), [], Palette::PLUM.colors);
    assert!(moves(&recipe));
    let mut composer = Composer::new(WallpaperRenderer::shared(), Arc::new(NoPhotos));
    let size = PixelSize::new(320, 200);
    let mut frame = |share: f32, bend: Bend| {
        let shot = Shot { bend, ..Shot::of(Face::Picture(Arc::new(recipe.clone()))) };
        composer.compose(&shot, share, size, 1.0, &Cancel::new()).expect("a frame").bgra
    };
    let still = frame(0.0, Bend::default());
    assert!(apart(&still, &image(&recipe)) < 6.0);
    assert!(apart(&still, &frame(0.5, Bend::default())) > 1.0);
    assert!(apart(&still, &frame(1.0, Bend::default())) < 0.5);
    let hand = Bend { at: [0.5, 0.5], strength: 1.0 };
    // Nobody waits for the kernel that bends.
    assert!(apart(&still, &frame(0.0, hand)) < 0.1);
    WallpaperRenderer::shared().prepare_own(&recipe).expect("its shaders");
    assert!(apart(&still, &frame(0.0, hand)) > 1.0);
}

/// Whatever is written in it, the budget says about how long it takes. Copies of large values, looks into arrays, whole numbers
/// that are divided and places all over a picture once were up to 600 times as dear as they said.
#[test]
fn nothing_is_much_dearer_than_it_says() {
    // In times of a plain line, never in seconds: the virtual Macs of CI differ by half. Arrays are up to 25 times as dear there,
    // and 7 on an M3 Pro.
    const MOST: f32 = 40.0;
    const SHEET: &str = "struct A { float4 m[10]; };";
    let shapes = [
        ("Plain", "float s=u.x; for(;;) s+=1; return float4(s);"),
        ("Sines", "float4 s=u.x; for(;;) s=sin(sin(sin(sin(sin(sin(sin(sin(s)))))))); return s;"),
        ("Angles", "float4 s=u.x; for(;;) s=atan2(s,atan2(s,atan2(s,atan2(s,s+1)))); return s;"),
        ("Matrices", "float4x4 m=float4x4(u.x),n=float4x4(u.y); for(;;) m=m*n*m*n*m; return m[0];"),
        ("Whole", "int4 s=int4(u.x*999),t=int4(u.y*999)+3; for(;;) s=s/t/s/t/s/t/s/t/s/t+9999; return float4(s);"),
        ("Rest", "int4 s=int4(u.x*999),t=int4(u.y*999)+3; for(;;) s=s%t%s%t%s%t%s%t%s%t+9999; return float4(s);"),
        (
            "Copies",
            "A a,b,c; for(int i=0;i<10;i++){ a.m[i]=u.x*i; b.m[i]=u.y*i; } int k=0; for(;;){ c=a; a=b; b=c; k+=int(a.m[k&7].x)&3; a.m[k&7]+=1; } return a.m[k&7];",
        ),
        (
            "Lists",
            "float4 a[32],b[32]; for(int i=0;i<32;i++){ a[i]=u.x*i; b[i]=u.y*i; } int k=int(u.y*200); for(;;){ k=(k*77+int(a[k&31].x))&31; b[(k*31)&31]+=a[(k*13)&31]; a[(k*7)&31]=b[(k*3)&31]; } return a[k&31];",
        ),
        ("Filled", "float s=u.x; for(int i=0;;i++){ float a[256]={s}; a[int(s)&255]=i; s+=a[(i*77)&255]; } return float4(s);"),
    ];
    let effect = "for(;;) c+=s.sample(S,fract(uv*99+c.xy*77+s.sample(S,fract(uv*9+c.yx*77)).rg)).rgb; return c;";
    let time = |recipe: &Recipe| {
        let draw = |width, height| {
            let started = Instant::now();
            let picture =
                WallpaperRenderer::shared().image(recipe, PixelSize::new(width, height), Quality::Draft, &NoPhotos, &Cancel::new());
            assert!(picture.is_ok(), "{:?}", picture.err());
            started.elapsed().as_secs_f32()
        };
        draw(16, 16);
        draw(400, 250) * 10.0
    };
    // Once more if it is too much: maybe the chip only had something else to do.
    let within = |name: &str, recipe: &Recipe, plain: f32| {
        let mut took = time(recipe);
        for _ in 0..2 {
            if took >= plain * MOST {
                took = took.min(time(recipe));
            }
        }
        println!("{name:<9} {took:>6.2} s/Mpx {:>5.1} times", took / plain);
        assert!(took < plain * MOST, "{name}: {took} s for a million pixels, {} times a plain line", took / plain);
    };
    // So heavy already that nothing about them is a surprise.
    let known = |file: OwnFile| Own::put(OwnFile { weight: 1e6, ..file });
    let mut plain = 0.0;
    for (name, code) in shapes {
        let text = format!("// shape: {name}\n{SHEET}\nstatic float4 f(float2 u, constant P &q) {{ {code} }}\n");
        let own = known(OwnFile::read(&format!("dear-{name}"), &text).unwrap_or_else(|mistakes| panic!("{name}: {mistakes:?}")));
        let recipe = Recipe::shaped(ShapeKind::Own(own), [], Palette::PLUM.colors);
        if name == "Plain" {
            plain = time(&recipe).min(time(&recipe)).min(time(&recipe));
        }
        within(name, &recipe, plain);
    }
    let text = format!(
        "// effect: Places\nstatic float3 f(float3 c, float2 uv, float2 p, uint2 px, texture2d<float> s, constant P &q) {{ {effect} }}\n"
    );
    let own = known(OwnFile::read("dear-places", &text).expect("an effect"));
    let recipe = Recipe::shaped(ShapeKind::Halo, [], Palette::PLUM.colors).with_layers([Layer::new(EffectKind::Own(own))]);
    within("Places", &recipe, plain);
}

/// Quick while it is tried, and slow for one seed.
#[test]
fn one_that_turns_slow_is_put_aside() {
    let text = |name: &str| {
        shape(
            name,
            "static float4 f(float2 u, constant P &q) { float4 s=u.x; for(int i=0;i<3000;i++) s=s*1.0001+i; if(q.seed==77) for(;;) s=sin(sin(sin(sin(sin(sin(sin(sin(s)))))))); return float4(pal(q,s.x+fbm(u,3)),1); }",
        )
    };
    let renderer = WallpaperRenderer::shared();
    let told = Arc::new(std::sync::Mutex::new(Vec::new()));
    let tell = told.clone();
    Own::when_one_rests(move |own| {
        tell.lock().expect("a list").push(own);
        true
    });
    let mut composer = Composer::new(renderer.clone(), Arc::new(NoPhotos));
    for (name, is_film) in [("Turns", false), ("Turns Later", true)] {
        let tried = tried(&renderer, &Own::id_for(name), &text(name));
        assert!(tried.works() && tried.weight < 40.0, "{tried:?}");
        let own = Own::put(tried.allow(OwnFile::read(&Own::id_for(name), &text(name)).expect("a file")));
        let recipe = Recipe::shaped(ShapeKind::Own(own), [], Palette::PLUM.colors);
        let slow = recipe.clone().with_seed(77.0);
        let size = PixelSize::new(1440, 900);
        let mut draw = |recipe: &Recipe| {
            let started = Instant::now();
            let picture = if is_film {
                let shot = Shot::of(Face::Picture(Arc::new(recipe.clone())));
                composer.compose(&shot, 0.4, size, 1.0, &Cancel::new()).expect("a frame").bgra
            } else {
                renderer
                    .image(recipe, size, Quality::Full, &NoPhotos, &Cancel::new())
                    .expect("a picture")
                    .drawn()
                    .expect("pixels")
                    .bgra
                    .to_vec()
            };
            (picture, started.elapsed())
        };
        for _ in 0..4 {
            draw(&recipe);
        }
        assert!(own.is_here(), "{name} went although it was quick");
        println!("{name}: {tried:?}");
        let started = Instant::now();
        let mut last = Vec::new();
        while own.is_here() && started.elapsed() < Duration::from_secs(20) {
            last = draw(&slow).0;
        }
        println!("{name} was put aside after {:?}", started.elapsed());
        assert!(!own.is_here());
        assert_eq!(told.lock().expect("a list").pop(), Some(own));
        // The picture it happened in shows what it does without the file from then on.
        assert!(last.iter().any(|value| *value > 60) && apart(&last, &draw(&slow).0) < 0.1);
        assert!(draw(&slow).1 < Duration::from_secs(1));
    }
}

/// How many pieces a frame is drawn in depends on what the file may cost.
#[test]
fn pieces_fit_together() {
    let mut composer = Composer::new(WallpaperRenderer::shared(), Arc::new(NoPhotos));
    let mut frame = |limit: u32| {
        let file = OwnFile::read("in-pieces", &RAIN.replace("Night Rain", "In Pieces")).expect("a file");
        let shape = ShapeKind::Own(Own::put(OwnFile { limit, weight: 1.0, ..file }));
        let shot = Shot::of(Face::Picture(Arc::new(Recipe::shaped(shape, [], Palette::PLUM.colors))));
        composer.compose(&shot, 0.3, PixelSize::new(1201, 751), 1.0, &Cancel::new()).expect("a frame").bgra
    };
    assert!(frame(1000) == frame(LIMIT));
}
