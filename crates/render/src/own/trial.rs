//! Does it compile, does it come to an end everywhere, is there anything to see, and does it move without a jump? Asked with
//! small pictures at both ends of every slider, other seeds and the sizes of real displays.

use freshcoat_kit::own::LIMIT;
use freshcoat_kit::{Dice, Mistake, OwnFile, Palette, ParamStyle, RandomNumberGenerator, Recipe, ShapeKind, Values};
use objc2::rc::autoreleasepool;
use objc2_metal::MTLPixelFormat;
use serde::{Deserialize, Serialize};

use super::care::{LIGHT, measured};
use super::source::source;
use crate::gpu::{Gpu, Movement, Parameters, Pipeline, Texture, compiled, pipeline};
use crate::renderer::slots;
use crate::{Cancel, RenderError, WallpaperRenderer};

/// What came out of it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Tried {
    /// It can't be used with these.
    pub mistakes: Vec<Mistake>,
    /// It works, and these would make it better.
    pub hints: Vec<Mistake>,
    /// What the dearest pixel cost, in words of an ordinary line.
    pub most: u32,
    /// Milliseconds the graphics chip needs for a million pixels.
    pub speed: f32,
    /// How many times as long as an included one it takes, with the sliders where it takes longest.
    pub weight: f32,
}

impl Tried {
    pub fn failed(mistakes: Vec<Mistake>) -> Self {
        Self { mistakes, ..Self::default() }
    }

    pub fn works(&self) -> bool {
        self.mistakes.is_empty()
    }

    /// What one pixel may cost from now on: some times as much as it ever did here. A file can't be cheap while it is tried and
    /// dear afterwards.
    pub fn limit(&self) -> u32 {
        self.most.saturating_mul(4).clamp(LIMIT / 20, LIMIT)
    }

    /// The file, with what it may do from now on.
    pub fn allow(&self, file: OwnFile) -> OwnFile {
        OwnFile { limit: self.limit(), weight: self.weight, ..file }
    }
}

/// Times an included one. Terrain has 90, and none of the others more than 20.
const TOO_HEAVY: f32 = 200.0;
/// From here on somebody hears about it.
const HEAVY: f32 = 50.0;

/// Small enough that even the worst file is through in a moment.
const SIZE: (usize, usize) = (96, 60);
/// Three displays, and one that stands upright. Only a small piece in the middle of each is drawn.
const DISPLAYS: [[f32; 2]; 4] = [[2560.0, 1440.0], [6016.0, 3384.0], [10240.0, 2880.0], [1440.0, 3440.0]];

/// Draws with it right here. For a file nobody has tried yet that belongs into a process of its own: `tried_elsewhere`.
pub fn tried(renderer: &WallpaperRenderer, id: &str, text: &str) -> Tried {
    let file = match OwnFile::read(id, text) {
        Ok(file) => file,
        Err(mistakes) => return Tried::failed(mistakes),
    };
    let asked = renderer.gpu().and_then(|gpu| autoreleasepool(|_| Trial::new(renderer, gpu, &file)?.ask()));
    asked.unwrap_or_else(|error| Tried::failed(vec![Mistake::whole(format!("It couldn't be tried: {error}"))]))
}

struct Trial<'a> {
    gpu: &'a Gpu,
    file: &'a OwnFile,
    /// What an effect is laid on.
    under: Texture,
    pal: [[f32; 4]; 10],
}

/// What one small picture is drawn with.
#[derive(Clone)]
struct Asked {
    values: Values,
    seed: f32,
    /// Of the display it would be a piece of.
    size: [f32; 2],
    phase: f32,
}

impl Default for Asked {
    fn default() -> Self {
        Self { values: Values::new(), seed: 7.0, size: [SIZE.0 as f32, SIZE.1 as f32], phase: 0.0 }
    }
}

/// What one small picture said.
struct Look {
    spent: f32,
    at: u32,
    without_colour: usize,
}

impl<'a> Trial<'a> {
    fn new(renderer: &WallpaperRenderer, gpu: &'a Gpu, file: &'a OwnFile) -> Result<Self, RenderError> {
        let colors = file.palettes.first().unwrap_or(&Palette::PLUM).colors;
        let recipe = Recipe::shaped(ShapeKind::Pour, [], colors);
        let pal = freshcoat_kit::Inks::new(&recipe).linear;
        let mut all = [[0.0; 4]; 10];
        all.iter_mut().zip(pal).for_each(|(slot, ink)| *slot = ink);
        let under = renderer.front(&recipe, freshcoat_kit::PixelSize::new(SIZE.0 as u32, SIZE.1 as u32))?;
        Ok(Self { gpu, file, under, pal: all })
    }

    fn ask(&self) -> Result<Tried, RenderError> {
        let library = match compiled(&self.gpu.device, &source(self.file, Movement::Still, true)) {
            Ok(library) => library,
            Err(error) => return Ok(Tried::failed(self.said(&error))),
        };
        let made =
            pipeline(&self.gpu.device, &library, "own_try").and_then(|trial| Ok((trial, pipeline(&self.gpu.device, &library, "own_run")?)));
        let (trial, still) = match made {
            Ok(made) => made,
            Err(error) => return Ok(Tried::failed(self.said(&error))),
        };
        // The rest is compiled here too: macOS keeps what it made, so the app has it at once.
        let mut moving = None;
        for movement in [Movement::Moving, Movement::Bending] {
            match compiled(&self.gpu.device, &source(self.file, movement, false))
                .and_then(|library| pipeline(&self.gpu.device, &library, "own_run"))
            {
                Ok(made) if movement == Movement::Moving => moving = Some(made),
                Ok(_) => {}
                Err(error) => return Ok(Tried::failed(self.said(&error))),
            }
        }
        let mut trials = vec![(trial, Movement::Still)];
        if self.file.moves {
            let library = compiled(&self.gpu.device, &source(self.file, Movement::Moving, true))?;
            trials.push((pipeline(&self.gpu.device, &library, "own_try")?, Movement::Moving));
        }
        let mut tried = Tried::default();
        let mut without_colour = 0;
        let (mut dearest, mut dice) = ((0.0, Asked::default()), Dice::new(self.file.stamp ^ 1));
        for (asked, (trial, movement)) in
            self.questions().into_iter().flat_map(|asked| trials.iter().map(move |trial| (asked.clone(), trial)))
        {
            let phase = if *movement == Movement::Moving { dice.float(0.0..=std::f32::consts::TAU) } else { 0.0 };
            let asked = Asked { phase, ..asked };
            let look = self.look(trial, &asked)?;
            if look.spent > dearest.0 && *movement == Movement::Still {
                dearest = (look.spent, asked);
            }
            if look.spent >= LIMIT as f32 {
                let line = Some(look.at).filter(|line| *line > 0);
                let why = "It goes on for too long here. Every loop needs an end that is soon there, also when a slider is at its end: some hundred rounds are fine, some thousand aren't.";
                return Ok(Tried::failed(vec![Mistake { line, says: why.into() }]));
            }
            tried.most = tried.most.max(look.spent as u32);
            without_colour = without_colour.max(look.without_colour);
        }
        if without_colour * 200 > SIZE.0 * SIZE.1 {
            let share = (without_colour * 100).div_ceil(SIZE.0 * SIZE.1);
            tried.hints.push(Mistake::whole(format!(
                "Up to {share} % of the picture have no colour and stay black: somewhere it divides by 0 or takes a root or a power of something below 0."
            )));
        }
        let usual = measured(self.gpu)?;
        // The dearest words there are take this long. What is beyond it is somebody else's work.
        let at_most = tried.most as f32 * 0.002 + LIGHT;
        for asked in [&Asked::default(), &dearest.1] {
            let speed = self.speed(&still, asked, tried.most)?.min(at_most * usual);
            tried.speed = if tried.speed == 0.0 { speed } else { tried.speed };
            tried.weight = tried.weight.max(speed / usual);
        }
        // Once more: maybe the chip only had something else to do.
        if tried.weight > TOO_HEAVY {
            let again = self.speed(&still, &dearest.1, tried.most)?.max(self.speed(&still, &Asked::default(), tried.most)?);
            tried.weight = tried.weight.min(again / measured(self.gpu)?);
        }
        if tried.weight > TOO_HEAVY {
            let why = format!(
                "It takes the graphics chip {:.0} times as long as an ordinary one, and up to {TOO_HEAVY:.0} is all right. Make its loops shorter.",
                tried.weight
            );
            return Ok(Tried::failed(vec![Mistake::whole(why)]));
        }
        self.looks(&still, moving.as_ref(), &mut tried)?;
        let times = tried.speed / usual;
        if times > HEAVY {
            let says = format!(
                "It takes the graphics chip {times:.0} times as long as an ordinary one. Above {HEAVY:.0} its movement may stutter in a large window."
            );
            tried.hints.push(Mistake::whole(says));
        }
        Ok(tried)
    }

    /// The sliders as they start, each at both of its ends, all of them somewhere, and other seeds and displays.
    fn questions(&self) -> Vec<Asked> {
        let asked = |values: Values, seed: f32, size: [f32; 2]| Asked { values, seed, size, phase: 0.0 };
        let small = Asked::default().size;
        let mut all = vec![Asked::default()];
        for param in self.file.params {
            for end in [*param.range.start(), *param.range.end()] {
                all.push(asked(Values::from([(param.id.to_owned(), end)]), 7.0, small));
            }
        }
        for upper in [false, true] {
            let ends =
                self.file.params.iter().map(|param| (param.id.to_owned(), if upper { *param.range.end() } else { *param.range.start() }));
            all.push(asked(ends.collect(), 31.0, DISPLAYS[1]));
        }
        let mut dice = Dice::new(self.file.stamp);
        for turn in 0..8 {
            let mut somewhere = |param: &freshcoat_kit::Param| {
                let value = dice.float(param.range.clone());
                (param.id.to_owned(), if matches!(param.style, ParamStyle::Percent | ParamStyle::Number) { value } else { value.round() })
            };
            let values = self.file.params.iter().map(&mut somewhere).collect();
            all.push(asked(values, 1.0 + 12.7 * turn as f32, DISPLAYS[turn % DISPLAYS.len()]));
        }
        all
    }

    fn parameters(&self, Asked { values, seed, size, phase }: &Asked) -> Parameters {
        let (a, mut b) = slots(self.file.params, values);
        if self.file.is_effect {
            b[3] = 1.0;
        }
        let offset = [0, 1].map(|side| ((size[side] - [SIZE.0, SIZE.1][side] as f32) / 2.0).floor().max(0.0));
        Parameters { a, b, seed: *seed, size: *size, phase: *phase, offset, pal: self.pal, ..Default::default() }
    }

    fn look(&self, trial: &Pipeline, asked: &Asked) -> Result<Look, RenderError> {
        let grid = self.gpu.texture(SIZE.0, SIZE.1, MTLPixelFormat::RGBA32Float, true)?;
        self.gpu.piece(trial, &[&self.under, &grid], self.parameters(asked), SIZE)?;
        let mut cells = vec![[0_f32; 4]; SIZE.0 * SIZE.1];
        grid.read(&mut cells);
        let dearest = cells.iter().max_by(|a, b| a[0].total_cmp(&b[0])).copied().unwrap_or_default();
        Ok(Look { spent: dearest[0], at: dearest[1] as u32, without_colour: cells.iter().filter(|cell| cell[2] > 0.0).count() })
    }

    /// Milliseconds for a million pixels. What costs much is asked with a smaller picture, so the chip is back after a tenth of a
    /// second at most.
    fn speed(&self, still: &Pipeline, asked: &Asked, most: u32) -> Result<f32, RenderError> {
        let size = if most > LIMIT / 10 { (320, 200) } else { (640, 400) };
        let to = self.gpu.texture(size.0, size.1, MTLPixelFormat::RGBA16Float, false)?;
        let all = [size.0 as f32, size.1 as f32];
        let p = Parameters { offset: [0.0; 2], ..self.parameters(&Asked { size: all, ..asked.clone() }) };
        let textures = if self.file.is_effect { vec![&self.under, &to] } else { vec![&to] };
        self.gpu.speed(still, &textures, p, size, 3)
    }

    fn drawn(&self, pipeline: &Pipeline, seed: f32, phase: f32) -> Result<Vec<[f32; 4]>, RenderError> {
        let to = self.gpu.texture(SIZE.0, SIZE.1, MTLPixelFormat::RGBA32Float, true)?;
        let p = self.parameters(&Asked { seed, phase, ..Asked::default() });
        let textures = if self.file.is_effect { vec![&self.under, &to] } else { vec![&to] };
        self.gpu.piece(pipeline, &textures, p, SIZE)?;
        let mut cells = vec![[0_f32; 4]; SIZE.0 * SIZE.1];
        to.read(&mut cells);
        Ok(cells)
    }

    /// Whether there is anything to see, and how it moves.
    fn looks(&self, still: &Pipeline, moving: Option<&Pipeline>, tried: &mut Tried) -> Result<(), RenderError> {
        let picture = self.drawn(still, 7.0, 0.0)?;
        let (low, high) = picture.iter().fold(([f32::MAX; 3], [f32::MIN; 3]), |(low, high), cell| {
            (std::array::from_fn(|at| low[at].min(cell[at])), std::array::from_fn(|at| high[at].max(cell[at])))
        });
        if (0..3).all(|at| high[at] - low[at] < 0.004) {
            tried.hints.push(Mistake::whole("The whole picture has the same colour."));
        }
        if !self.file.is_effect && !self.file.text.contains("seed") {
            let says = "Nothing in it uses q.seed, so every picture of this shape looks the same. Add it to the place that goes into a noise: fbm(u + q.seed, 3).";
            tried.hints.push(Mistake::whole(says));
        }
        if let Some(moving) = moving.filter(|_| self.file.moves && !self.file.is_effect) {
            let at = |share: f32| self.drawn(moving, 7.0, share * std::f32::consts::TAU);
            let (start, half, end) = (at(0.0)?, at(0.37)?, at(1.0)?);
            if apart(&picture, &start) > 0.02 {
                tried.hints.push(Mistake::whole(
                    "Its movement doesn't begin with the still picture, so it jumps. What stands in M(\u{2026}) has to be 0 when q.phase is 0: use ring(q.phase, a, r) and wave(q.phase, a).",
                ));
            } else if apart(&start, &end) > 0.02 {
                tried.hints.push(Mistake::whole(
                    "Its movement doesn't end where it began, so it jumps every 16 seconds. q.phase may only stand in whole turns: q.phase, -q.phase or 2 * q.phase inside of a sine.",
                ));
            } else if apart(&start, &half) < 0.0005 {
                tried.hints.push(Mistake::whole("It uses M(\u{2026}), but nothing moves."));
            }
        }
        Ok(())
    }

    /// What the compiler said, one line for each mistake, with the lines of the file.
    fn said(&self, error: &RenderError) -> Vec<Mistake> {
        let RenderError::Failed(text) = error else { return vec![Mistake::whole(error.to_string())] };
        let id = self.file.own.id();
        let mut mistakes: Vec<Mistake> = Vec::new();
        for line in text.lines() {
            let Some((place, says)) = line.split_once(": error: ") else { continue };
            let at = place.strip_prefix(id).and_then(|rest| rest.strip_prefix(':')).and_then(|rest| rest.split(':').next()?.parse().ok());
            let mistake = Mistake { line: at, says: plain(says) };
            if !mistakes.contains(&mistake) && mistakes.len() < 8 {
                mistakes.push(mistake);
            }
        }
        if text.contains("stack") && mistakes.is_empty() {
            mistakes.push(Mistake::whole("It needs too much memory for every pixel. Make its arrays smaller."));
        }
        if mistakes.is_empty() {
            mistakes.push(Mistake::whole(format!("The graphics chip can't use it: {}", text.lines().next().unwrap_or("it says no more"))));
        }
        mistakes
    }
}

/// How far two pictures are from each other on average, 0..1.
fn apart(a: &[[f32; 4]], b: &[[f32; 4]]) -> f32 {
    let root = |v: f32| v.clamp(0.0, 1.0).sqrt();
    let sum: f32 = a.iter().zip(b).map(|(a, b)| (0..3).map(|at| (root(a[at]) - root(b[at])).abs()).sum::<f32>() / 3.0).sum();
    sum / a.len().max(1) as f32
}

/// Without the names nobody wrote.
fn plain(says: &str) -> String {
    let says = says.trim().trim_end_matches('.');
    if says.contains("own_ix") {
        return "[ ] only works on arrays, on vectors like float3 and on float2x2 up to float4x4".into();
    }
    says.replace("own_Shape::", "").replace("'own_Shape'", "the shape").replace("program_source", "the file")
}

impl WallpaperRenderer {
    /// A picture before its last touches, as an effect gets it.
    fn front(&self, recipe: &Recipe, size: freshcoat_kit::PixelSize) -> Result<Texture, RenderError> {
        struct None;
        impl crate::PhotoSource for None {
            fn file(&self, _: &freshcoat_kit::PhotoBaseSource) -> Option<std::path::PathBuf> {
                Option::None
            }
        }
        let gpu = self.gpu()?;
        let cancel = Cancel::new();
        let sitting = crate::easel::Sitting {
            gpu,
            movement: Movement::Still,
            comes: false,
            share: 0.0,
            hand: [0.0; 4],
            width: size.width as usize,
            height: size.height as usize,
            size,
            photos: &None,
            saves: true,
            cancel: &cancel,
        };
        self.layered(&sitting, &mut crate::easel::Tiles(&sitting), recipe, &[], Vec::new())
    }
}
