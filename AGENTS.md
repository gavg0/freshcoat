# Working on Freshcoat

This file is for coding agents and for the people who send them. It says where things are, how to see a change within a minute, and how to do the changes people ask for most.

Only want wallpapers, or a shape that isn't there yet? Then you don't need this repository: a running Freshcoat has [tools for agents](README.md#let-an-agent-in), and a [shape of your own](README.md#shapes-of-your-own) is one text file in the library.

Freshcoat is a macOS app (Apple silicon, macOS 26 or newer) that draws wallpapers and changes them with the hours or the sun. A picture is a small recipe in a JSON file (a shape or a photo, colours, effects, text), and a Metal shader draws it at the size of each display. The app is written in Rust with [bezel](https://github.com/crabtalk/bezel) on gpui; a Swift extension in `live/` plays pictures on the lock screen.

## Where a change goes

| Folder | What is in it |
|---|---|
| `crates/kit` | the logic, without macOS: recipes, shapes, palettes, effects, library files, schedule, sun, the dice behind Shuffle and the taste that loads them, the styles behind New collection (`src/styles`), `.freshcoat` files, and in `src/own` what a shape file may say |
| `crates/render` | drawing: `src/shader.metal` for pictures, `src/film.metal` for films, text, photos, the cache of drawn pictures, and in `src/own` how a shape file is tried and drawn |
| `crates/film` | a moving picture that fills a window: drawn ahead on a thread of its own, with pictures that lie on it like cards. The introduction and Shuffle stand on it |
| `crates/motion` | how a picture moves on the lock screen, films, loops made of videos |
| `crates/desktop` | everything done with macOS: displays and Spaces, setting the desktop, accent, login item, lock screen |
| `crates/update` | newer versions of Freshcoat: what GitHub says, loading, proving that a version is ours, changing places with it and going back |
| `crates/agent` | what agents can do with a running Freshcoat: the tools, the protocol (MCP), and the socket between the two |
| `crates/ui` | colours, sizes, type, motion, icons, controls and their sounds, and the lab |
| `crates/model` | the library as all pages share it, settings, routes, made-up libraries for tests and labs |
| `crates/wall` | what Home and the Library hang on their walls: tiles, collections, filters, choosing several, the large picture |
| `crates/home`, `library`, `styles`, `stage`, `shuffle`, `studio`, `welcome` | one page each. `styles` is New collection by style, the stage is an open collection, `welcome` is the introduction |
| `crates/screens` | how displays are drawn, and trying a picture on |
| `crates/app` | the window, menus, menu bar item, Settings, import. Its package is called `freshcoat`, all others `freshcoat-<folder>` |
| `live` | the wallpaper extension in Swift |
| `scripts` | `lab.sh` (try a page), `bundle.sh` (make the app), `starter.py` (add starter pictures), `try-update.py` (try an update), `local.sh` (a build of your own in the place of the installed Freshcoat, and back), `release.sh` and `RELEASE.md` (make a release) |

What a picture is goes into `kit`, how it looks into `render`, how it is chosen into a page. A page never talks to macOS itself; it asks the model, and the model asks `desktop`.

## The quickest loop

Work from the root of the repository, or rustup may take another compiler than the pinned one. Times are from an M3 Pro with everything built once.

| Command | What it is for | Time |
|---|---|---|
| `cargo check -p freshcoat-studio` | does it compile | seconds |
| `cargo test -p freshcoat-kit` | the logic | 15 to 30 s |
| `cargo test -p freshcoat-kit --test kit -- starters` | only tests with that in their name | the same build, then under a second |
| `scripts/lab.sh studio start` | builds one page and opens it | 5 to 60 s |
| `cargo run -p freshcoat-motion --example sheet -- target/sheets shapes halo` | how a shape moves: eight moments, what changes between them, the seam of the loop | seconds for each shape |
| `cargo test --workspace` | everything | about 10 minutes, so run it in the background. `target/` grows to about 10 GB |

### The lab: look at your change

The lab opens one page with a made-up library, in a window behind all others that ignores the real mouse. You drive it with commands, and it writes its own picture. That needs no screen recording permission, and nobody is disturbed.

```sh
export FRESHCOAT_LAB_NAME=mine                  # folders of your own: target/lab/mine-app, target/lab/mine-studio
scripts/lab.sh app start                      # home, library, wall, stage, shuffle, studio, screens, welcome, ui work too
scripts/lab.sh app do "go settings" "wait 1"
scripts/lab.sh app snap settings              # prints the path of a PNG. Open it and look
scripts/lab.sh app log                        # what the program said
scripts/lab.sh app stop
```

- Positions are in points and the window is 1440x900. The picture has two pixels per point, so halve what you measure in it.
- `size 1060 700` makes the window another size, and 1060x700 is the smallest the app allows. `click x y`, `move x y`, `drag x1 y1 x2 y2 seconds`, `scroll x y dx dy`, `key cmd-z`, `type text`, `wait seconds` work everywhere. The full list is in `crates/ui/src/lab/drive.rs`.
- A lab makes no sound. `heard` prints what would have been heard since the last `heard`, and only after `aloud` it is played.
- Each page adds its own commands. They are described in the first lines of its `examples/lab.rs`.
- `scripts/lab.sh app pace 3 "go shuffle"` prints how even the frames were for three seconds. Use it when you touch motion.
- Set `FRESHCOAT_LAB_NAME` in every new shell. Without it two agents looking at the same page would share one lab.

### The whole app

```sh
FRESHCOAT_SUPPORT_DIR="$PWD/target/library" cargo run -p freshcoat
```

This is the real app with a library of its own. A copy started like this can't change your desktop, accent or login items. Always set `FRESHCOAT_SUPPORT_DIR` in front of the command: without it the app opens your real library. If a Freshcoat is already running with the same library, the second one says so and only brings the first to the front.

## Rules

1. **Tests, examples and labs never change the Mac they run on.** No wallpaper, no accent, no login item, no registered extension. What changes a Mac needs a `RealMac` (`crates/desktop/src/real.rs`), and only the finished app gets one. Don't work around it.
2. **Freshcoat asks macOS for no permission.** If an idea needs a prompt (screen recording, accessibility, files, location), open an issue first.
3. **What is stored stays readable.** Libraries and `.freshcoat` files of older versions open in newer ones. Don't rename or drop a JSON key, not even one nothing seems to use. New keys are optional and have a default.
4. **`bezel` and `bezel-gpui` are pinned** to exact versions, because breaking changes arrive in patch versions. An update is a change of its own.
5. **Colours, sizes, type and springs come from `crates/ui`** (`theme.rs`, `poster.rs`, `motion/`). If a page needs a new one, add it there.
6. **Pictures people have don't change by accident.** `crates/render/tests/data/*.txt` and `crates/kit/tests/data/reference.json` record what existing pictures look like and what seeds give. Record them again only in the ways described below, and look at the diff.
7. **Nothing slow on the main thread.** Drawing, reading and encoding block; see how a page uses `PicturePool`.
8. **What a hand does can be taken back.** A change to the library, the desktop or a setting goes through the model's own functions, which write it down for ⌘Z (`crates/model/src/model/history`). Say what was done with `show_step`, and its notice has Undo by itself. What is deleted only gets a date, and goes for good 30 days later (`crates/kit/src/deleted.rs`). Nothing but `delete_for_good`, that clearing out and Reset in Settings (`crates/update/src/start_over.rs`, which moves everything to the Trash) may remove a picture or a photo.
9. Few comments, only for reasons that aren't obvious. Files of about 500 lines at most. Texts in the app are plain words.
10. After a dependency changed: `cargo fetch && python3 crates/app/licences/make.py`, so Settings lists the right licences.

Before you call it done:

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace     # about 10 minutes
```

For a palette, shape, effect or starter this is enough while you work, and CI runs the rest:

```sh
cargo test -p freshcoat-kit -p freshcoat-render -p freshcoat-studio -p freshcoat-shuffle
cargo test -p freshcoat-motion --test moves
```

Some tests bring their own `main` (the pages, `model`, the import of `app`). They take part of a name as a filter, as in `cargo test -p freshcoat-model --test model -- setting`, but don't know `--skip` or `--exact`. Their asynchronous tests are listed by name in the `tests!` block of the file; one that isn't listed never runs.

## Recipes

### Add a palette

1. `crates/kit/src/palette.rs`: look in `ALL` whether there is one with that name or nearly those colours. Then add a `const` with an id, a name and five colours from dark to light, like the ones around it, and put it into `ALL`, whose number goes up by one.
2. If Shuffle should pick it for a certain shape, add it to `ShapeKind::palettes` in `crates/kit/src/shapes.rs`.
3. Shuffle now rolls other pictures for the same seed, which a test notices. Kept pictures are stored as recipes and stay as they are. Record it:
   ```sh
   FRESHCOAT_RECORD_SEEDS=1 cargo test -p freshcoat-kit --test kit reference
   cargo test -p freshcoat-kit
   ```
4. Look: `scripts/lab.sh studio start`, `do "use shape.halo" "use colours.<id>" "wait 1"`, `snap`, and the same on two or three other shapes. The tray and Shuffle have it by themselves.

### Add a style

A style is what New collection makes pictures from: some shapes, how far their sliders go, what may lie on top, and sets of colours. Agents get the same list, so a new one is theirs too.

1. `crates/kit/src/styles/included.rs`: one more entry in `ALL`, whose number goes up by one. Copy the one that comes closest. `line` says in a few words what it looks like, `noun` is the second word of its pictures' names. Ranges are what a middle picture may have; Calm and Wild go to their ends and a little past them. Colours are places in `SETS`, from the shadows to the light: use what is there before you add a set.
2. Its place in `ALL` is its place on the page: the colours of the covers run from one to the next. The `cover` is always the same picture, so choose a seed that still looks good as a narrow strip.
3. Look at it, at the edges too, then beside every other one, because two styles can be taken together:
   ```sh
   cargo run --release -p freshcoat-render --example styles -- target/sheets rain              # twelve pictures
   cargo run --release -p freshcoat-render --example styles -- target/sheets rain wild=1 hue=blue
   cargo run --release -p freshcoat-render --example styles -- target/sheets covers            # the paint card
   cargo run --release -p freshcoat-render --example styles -- target/sheets                   # all pairs
   ```
   Is a pair too busy, or are its lines gone? Then narrow the ranges for that shape under that glass in `held`. There is no list of forbidden pairs.
4. The number in `README.md` and in the first test of `crates/kit/src/styles/tests.rs`, then `cargo test -p freshcoat-kit -p freshcoat-styles -p freshcoat-agent`.

What was made in a style is a recipe like any other and doesn't remember the style. So you can change one, or take it out, and no picture anybody kept looks different.

### Add a shape

1. `crates/kit/src/shapes.rs`: a new variant at the **end** of `ShapeKind`, because its place is its number in the shader. Raise the number of `ALL`, then follow the compiler: raw value, title, sliders (`params`), palettes, effects, weight. The last number of a `param(…)` is its place in the shader: 0 to 3 are `q.a.xyzw`, 4 to 7 are `q.b.xyzw`. The compiler doesn't mention `standard_grain` and `standard_vignette`: a shape on a light ground needs a line there, or its corners go grey.
2. `crates/render/src/shader.metal`: a function beside the others, and its `case` with the new number in `kernel void base`. If other shapes change in `moving.txt` when you record, give it a kernel of its own instead, as Pleats has: `ALONE(name)` in the shader, and a line in `Shapes` in `crates/render/src/gpu.rs`. See "What a shape function gets" below. A shape that doesn't move on purpose is listed in `crates/render/src/moves.rs`.
3. Look at it in the Studio lab, with every slider at both ends and at least three palettes, and then at how it moves:
   ```sh
   scripts/lab.sh studio start
   scripts/lab.sh studio do "use shape.rain" "set length low" "wait 1"     # or high, or a number
   scripts/lab.sh studio snap rain-low
   scripts/lab.sh studio do "use colours.moss" "wait 1"
   cargo run -p freshcoat-motion --example sheet -- target/sheets shapes rain   # target/sheets/shape-rain.jpg
   ```
4. Record, as described in "Record pictures again" below.
5. Raise the number of shapes in `README.md`.

#### What a shape function gets

```metal
// Soft bands that drift. `u` is the place, `q` the numbers of the picture.
static float4 bands(float2 u, constant P &q) {
  float2 p = rot(u, q.a.y);                                         // the second slider, an angle in degrees
  float wave = sin(p.y * q.a.x + q.seed M(+ q.phase));              // the first slider, and one whole turn over the loop
  float t = .5 + .5 * wave + .1 * (fbm(p * 2 + q.seed M(+ ring(q.phase, 0, .1)), 3) - .5);
  return float4(pal(q, t), t);
}
```

- `u.y` goes from -1 at the bottom to 1 at the top. `u.x` has the same scale, so it reaches further on a wide display. The middle is 0, 0.
- `pal(q, t)` mixes the five colours, `t` from 0 (dark) to 1 (light). Colours are linear light, so half of white is brighter than it sounds.
- `q.seed` is the dice. Put it into every noise, or all pictures of the shape look alike.
- `h21`, `h22` (one or two random numbers for a place), `vn` (noise), `fbm` (noise in layers), `rot` (degrees) are there already.
- What stands in `M(…)` exists only on the lock screen and in films. `q.phase` goes from 0 to 2π in 16 seconds and starts over, so it may only appear as whole turns: `q.phase`, `-q.phase`, `2*q.phase` inside a sine, or through `ring(q.phase, a, r)` and `wave(q.phase, a)`. Both are zero at the start, so the film begins with the still picture.
- The fourth value of the result is passed on through the effects. Nothing reads it yet; return `t`.

### Try a shape as a file first

The quickest way to a new shape or effect is a file. No Rust, no build, and it says what is wrong in plain words:

```sh
FRESHCOAT_SUPPORT_DIR="$PWD/target/library" cargo run -p freshcoat     # Studio, Your own: writes target/library/Shapes/my-shape.metal
cargo run -p freshcoat-render --example shape -- target/library/Shapes/my-shape.metal target/my-shape.jpg     # the same without a window
```

The comments at the top of that file explain everything it gets. `crates/kit/src/own/skeleton.rs` writes it, `crates/kit/src/own/rules` says what isn't allowed, and `RULES` in `crates/agent/src/tools/shape_file.rs` is the same in one page.

### Turn a shape file into a real shape

A good one should come with Freshcoat, so please send it back. Files that everybody only passes on drift apart. Pleats came in this way: an agent wrote it with nothing but the tools in `crates/agent`.

1. Follow "Add a shape" (or "Add an effect"). The head of the file has what `shapes.rs` asks for: `// slider:` lines are the `params` in the same order, `shuffle a to b` is the range the dice take, `// colours:` are its palettes, `// ground: light` and `// grain:` go into `standard_vignette` and `standard_grain`.
2. The function goes into `shader.metal` as it is, and so do its helpers, under names nothing else there has. A test reads the functions from there, so each begins with `static`, and what a struct held goes into a `float2` to `float4`. `q.a.x` to `q.b.w`, `pal`, `fbm`, `M(…)` mean the same in both. Loops need no counting there, so take care yourself that they end.
3. An effect becomes a `case` in `kernel void fx`: call the function with the same arguments.
4. Compare the two in the Studio lab: put the file into the library's `Shapes` folder and `use shape.own:<file name>`, then `use shape.<id>`, with the same sliders.
5. Pictures people made with the file keep using the file. Put it into `crates/render/tests/data`, its stamp into `CAME_IN` in `crates/kit/src/own/came_in.rs` and both into `what_came_in_draws_what_its_file_draws` in `crates/render/tests/own.rs`. Then the shape is in every list once, also for those who have the file, and a `.freshcoat` that brings it asks nothing. The stamp is the first 8 bytes of `shasum -a 256`.
6. Say in the pull request that you wrote it, or who did (`// by:`).

### Add an effect

1. `crates/kit/src/effects.rs`: a new variant, `ALL`, raw value, title, the tray it lies in, its sliders, and its number in the shader, which is the next free one.
2. `crates/render/src/shader.metal`: a `case` with that number in `kernel void fx`. `am`, `sz`, `an` and `ex` are its four sliders, `p` is the pixel, `uv` the place in the picture, `c` the colour so far.
3. `crates/render/src/easel.rs`, `reach`: how far from its own pixel the effect reads. When in doubt take `EVERYWHERE`. Too small a number shows as seams.
4. Look at it in the Studio lab on a shape, on a photo (`state photo`) and with text (`state text-centre`). `tell` prints what is on the desk, and `use` with a wrong name prints all there are.
5. Record, and raise the number of effects in `README.md`.

### Record pictures again

Needed after a new shape, effect or starter. The recorded pictures are only compared on the kind of Mac named in the first line of `crates/render/tests/data/stills.txt`; on others the tests say "not compared" and pass.

1. If `shader.metal` changed, `cargo test -p freshcoat-render --test stills` prints the new hash. Put it into `the_stills_are_drawn_by_the_shader_they_always_had` in `crates/render/tests/stills.rs`.
2. After a new shape or effect also `FRESHCOAT_RECORD_SEEDS=1 cargo test -p freshcoat-kit --test kit reference`.
3. ```sh
   FRESHCOAT_RECORD_STILLS=1 FRESHCOAT_RECORD_MOVING=1 cargo test -p freshcoat-render --test stills --test moving
   git diff crates/render/tests/data
   ```
4. The diff may only show **added** lines. A changed line means that a picture people already have looks different now: find out why.
5. On another kind of Mac every line changes, so do this instead: record once before your change, copy both files somewhere, record after it and compare the two. Leave the files out of the pull request and say so in it.
6. `cargo test -p freshcoat-motion --test moves` checks that every shape visibly moves and never jumps.

If an existing picture changes on purpose, raise `VERSION` in `crates/render/src/renderer.rs`, so libraries draw it again, and say so in the pull request.

### Add a starter picture or collection

These are what a new library begins with. Starters are drawn from shapes, never from photos.

1. Make the picture in the Studio lab and keep it (or in your own copy of the app). It lies as `pictures/<id>.json` in the library; in a lab, `ls -t target/lab/<name>-studio/support/*/pictures/*.json | head -1` finds the newest.
2. Add it:
   ```sh
   scripts/starter.py "Daylight" path/to/<id>.json="Sea Fog"            # one more in a collection
   scripts/starter.py "Low Tide" a.json b.json c.json d.json e.json f.json   # a new collection of 6 to 9
   ```
3. Update the numbers and names in `crates/kit/tests/kit/starters.rs` and the numbers in `README.md`, then record the pictures as above and run `cargo test -p freshcoat-kit -p freshcoat-motion --test kit --test moves`.
4. Look: `FRESHCOAT_LAB_STARTERS=1 scripts/lab.sh stage start`, `do "open starter-low-tide"`, `snap`.

Libraries that exist already get the new pictures and new collections, but a collection they have is not rewritten.

Without `FRESHCOAT_LAB_STARTERS` labs and tests open the library Freshcoat 0.3 began with (`crates/kit/src/samples.json`). It never changes, so no test breaks because a starter was sorted out.

### Change a page

1. Each page is a crate. Start with the comment at the top of its `src/lib.rs`, then `src/page.rs`. Settings is in `crates/app/src/settings`.
2. Take a `snap` before you start, then change, `start` again (it rebuilds and replaces the old window) and `snap` again.
3. Look at both pictures. Then try a small window (`start 1060x700`), long names, an empty library and what happens while something is loading.
4. `cargo test -p freshcoat-<page>`.

### Add a setting

1. `crates/model/src/settings.rs`: a field with a default.
2. `crates/model/src/model/mod.rs`: a getter. `crates/model/src/model/desktop.rs`: a setter through `change_settings`, and the line that carries the value over when the file was edited by hand (`next.… = self.settings.…`).
3. `crates/app/src/settings/this_mac.rs` or the file of another section: a `row(…)` with a `toggle(…)`.
4. A test beside the others in `crates/model/tests/model/setting.rs`, also named in its `tests!` list: `cargo test -p freshcoat-model --test model -- setting`.
5. Look: `scripts/lab.sh app start`, `do "go settings"`, `snap`.

### Change Shuffle

1. `crates/shuffle/src/deal.rs` is what Shuffle knows: which picture comes, what was said about it, what is held, the way back. It has no window, so its tests don't either (`tests/shuffle/deal.rs`).
2. `src/one` is the page: `swipe.rs` hears hands, `leaf.rs` and `table.rs` say where each picture lies, `drums` are the three drums. A new shape, effect or palette is on its drum by itself.
3. `crates/kit/src/taste.rs` is what it learns. A photo or a video still gets a wall of twelve: `src/photo_page.rs`.
4. `scripts/lab.sh shuffle start`, `do "open shuffle" "key right" "wait 1"`, `snap`. `do "teach"` gives it a taste, `pace 1 "swipe 500 0 0.3 flick"` prints how even the frames were.

### Change Home or the Library

1. Home is `crates/home`: `src/tools` are the three tools at the top (`stage.rs` draws them, `aim.rs` decides which one opens), `src/pane.rs` is the wall under them. A tool is drawn from how wide it is, so every movement can turn round half way.
2. The Library is `crates/library`: `src/top` is the picture with its settings, `src/shown.rs` what it shows and says, `src/sections.rs` where everything under it hangs.
3. What both walls do with a picture or a collection is in `crates/wall`: tiles, menus, dragging, choosing, filters. Change it there and both have it.
4. `scripts/lab.sh home start 1728x1080`, `do "move 150 300"` points at the Studio, `snap`. `scripts/lab.sh library start`, `do "scene sun" "displays 3" "each 1"`, `snap`. All scenes are in the first lines of their `examples/lab.rs`.
5. `cargo test -p freshcoat-wall -p freshcoat-home -p freshcoat-library`.

### Change New collection

1. The page is `crates/styles`: `src/page.rs` holds what is picked and `src/view.rs` draws a frame from it. `strips.rs` and `band.rs` are the paint card, `roll.rs` and `tiles.rs` the wall, `tray.rs` the collection at the bottom, `desk.rs` the mix of one's own.
2. What is taken goes into the library at once, each click one step for ⌘Z: `src/takes.rs` and `src/keeping.rs`, and in the model `crates/model/src/model/made.rs`.
3. `scripts/lab.sh styles start 1728x1080`, `do "style rain" "wait 1" "more 2"`, `snap`. `pace 3 "key space"` prints how even the frames were. All commands are in the first lines of its `examples/lab.rs`.
4. `cargo test -p freshcoat-styles`.

### Change what files do

1. Every way in ends in `Root::bring_in` (`crates/app/src/root.rs`): the panel, a drop, the Dock, a double click. Photos, videos and folders go to `crates/model/src/model/photos.rs`, `.freshcoat` files to the question in `crates/app/src/import`.
2. Every way out is a row of `Leaving` (`crates/model/src/view/out.rs`): Copy image, Image…, For Freshcoat…. A page that shows a picture puts these rows into its menu and is done.
3. `scripts/lab.sh app start`, `do "pack /tmp/a.freshcoat|starter-posters"` writes a file, `do "files /tmp/a.freshcoat"` opens it. If it brings a shape along, the question about that comes on the same card. A lab never opens a panel and never touches the clipboard: what it copies lies as `copied.png` in its library.

### Change what agents can do

1. `crates/agent/src/tools/mod.rs` is the list: names, descriptions, and what each tool takes. An agent knows nothing but these texts and the short one in `src/about.rs`. So whatever it gets wrong twice is a text to make better, or an answer that should say what to do instead.
2. What a tool does is beside it: `look.rs` and `easel.rs` draw, `style.rs` makes pictures in a style, `library.rs` lists, `keep.rs` changes, `shape_file.rs` tries and saves. `src/spec.rs` reads a picture as an agent writes it.
3. These stay as they are: only the running app writes, never the process an agent starts. No port, nothing without the switch in Settings. Nothing deletes for good, changes a setting or touches updates. Own photos aren't sent. Everything goes through the model and is one step for ⌘Z.
4. Try it as an agent, in a lab. Never add a lab to the settings of a real agent:
   ```sh
   scripts/lab.sh app start && scripts/lab.sh app do "agents on" "wait 1"
   export FRESHCOAT_SUPPORT_DIR="$PWD/$(ls -td target/lab/$FRESHCOAT_LAB_NAME-app/support/fixture-* | head -1)"
   echo '{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"look_around","arguments":{"what":"palettes"}}}' \
     | target/lab/$FRESHCOAT_LAB_NAME-app/lab --agent
   ```
5. `cargo test -p freshcoat-agent`.

### Take the pictures in the README again

They lie in `docs/pictures`, 1800 pixels wide, and show the app in a lab: a day in Lisbon that never was, with the library a new Mac has.

```sh
FRESHCOAT_LAB_STARTERS=1 FRESHCOAT_LAB_DAY=lisbon scripts/lab.sh app start 1440x900
scripts/lab.sh app do "act NewByStyle" "wait 1.5" "click 200 500" "wait 3"
sips -s format jpeg -s formatOptions 82 -Z 1800 "$(scripts/lab.sh app snap wall)" --out docs/pictures/new-collection.jpg
```

Look at them as somebody who has never seen Freshcoat. No real names, places or photos of anybody.

### Change the introduction

1. Each of the six scenes has a file in `crates/welcome/src/scenes`, with its words in it (how titles are drawn is in `src/words.rs`). The order is in `scenes/mod.rs`, the number of scenes and the ways between them in `src/scene.rs`.
2. `scripts/lab.sh welcome start 1200x750`, `do "to 5" "wait 6"`, `snap day`. A scene shows itself for a few seconds until somebody takes over, so wait before you take the picture, and try it with `drag`, `click` and `key` too.
3. `cargo test -p freshcoat-welcome`.

## What is hard

**The lock screen.** macOS has no official way for an app to play a wallpaper there. Freshcoat uses the extension point `com.apple.wallpaper`, which Apple doesn't document, and any macOS update can break it. Read these first:

- `crates/desktop/src/lock_screen/mod.rs`: how the app writes the scene, makes itself macOS's chosen wallpaper and goes back when something fails
- `crates/desktop/src/lock_screen/ahead.rs`: which films are made next, and what the three settings about them allow
- `live/Bridging.h` and `live/Sources`: the private interfaces and the extension that plays the films
- `live/NOTICE.md`: whose findings it builds on

`live/build.sh "$(mktemp -d)" -` compiles the extension and registers nothing. `live/tests/run.sh pure playback` runs its logic. `cargo run -p freshcoat-desktop --example lock_screen` only reads and says what macOS thinks at the moment. Whether it really moves can only be seen by a person, in the finished app in the Applications folder. An agent shouldn't try that on a Mac somebody is using: it restarts the system's wallpaper process.

**Setting the desktop** on several displays and Spaces (`crates/desktop/src/engine`) has many cases that only show up with real hardware. Its tests use a made-up Mac; describe in the pull request which real setup you tried.

**Shapes from strangers** (`crates/kit/src/own`, `crates/render/src/own`). A shape file is a program from somewhere else that runs on somebody's graphics chip, and macOS never stops one that takes too long. So:

- Only a small part of Metal is allowed, checked word by word in `rules`. No pointer, no `#`, no name that belongs to the compiler. What isn't known is refused, never let through. A file is two texts, with and without what stands in `M(…)`, and both are read.
- `bounded` writes the text the chip really gets. Every loop and every call counts, and a place that used up its budget is done. What a word costs (`rules/weights.rs`) was measured: a copied struct or a scattered look at the picture can cost a hundred times what it seems to. `nothing_is_much_dearer_than_it_says` in `crates/render/tests/own.rs` measures the dearest ones again.
- A new text is first drawn small in a process of its own, which is killed after 12 seconds (`elsewhere`). Only then the app draws it, with a limit taken from that try.
- The app draws it in pieces (`care`), so the window gets its turn in between. One that takes more than five times as long as at its try, for more than a second in all, is put aside until its file changes. A busy chip is no fault: an included shape is measured right then to compare.
- What came inside a `.freshcoat` file lies in `Shapes/.waiting` and is neither compiled nor drawn until somebody said yes (`crates/model/src/model/shapes/waiting.rs`). A yes needs a click, Return isn't one. Nothing that comes in overwrites, renames or replaces what is here.

What is left: a stutter of a second or two until a slow one is put aside, and mistakes in Apple's compiler and driver. The question somebody gets says so, and it has to stay that way.

If you add a word to what is allowed, add a test that tries to get out with it.

**Updating itself** (`crates/update`) can leave somebody without a working app, or put a stranger's program on their Mac. So:

- Nothing changes places before `proof.rs` has been through all of it: the signature over the file, macOS's seal and who made it, the id, a higher version, the macOS it needs, and one start to the side.
- The two apps change places in a single step, and the old one lies beside the new one until that has its window. If you touch how the app starts, `--are-you-well` and `updating.json` still have to work (`stand_by.rs`).
- A copy that isn't the official one, or isn't in Applications, does none of this. Only a debug build can be told another address and another key, and only one on this Mac.

**Versions on this Mac.** Settings lists them only where `scripts/local.sh` has put a build on the shelf (`crates/update/src/shelf.rs`, a folder beside the library). They change places like an update does, with these differences:

- A build has the version it came from, so `Build` is what tells two apart, never the version alone. An app reads its own once, when it starts: later another one lies in its place.
- What comes from the shelf has no signature over the file. It needs the same certificate and id as the installed app, is checked when it is put there and again when it is taken, and runs once to the side.
- Only from a local build may a release be older than what runs, and then only the newest one GitHub has.
- Before a local build starts, the library is copied (`copies.rs`), and without a copy it doesn't start. The last five copies stay; `scripts/local.sh restore` puts one back.

`scripts/try-update.py` goes the whole way with a copy under a name of its own and made-up releases: a good one, one that closes again, one that hangs, a broken connection, a wrong signature. `shelf` and `use` do the same with local builds. It opens windows, so an agent asks first when somebody is using the Mac. For the pages alone the lab is enough: `scripts/lab.sh app do "update newer" "go settings"`, and the other states, `update shelf 2` and `update local` among them, are listed in `crates/app/examples/lab/updates.rs`.

## Keep it for yourself, or send it back

### A copy of your own

You can change anything and keep it. Give your copy its own id and name, so it can live beside the official Freshcoat:

```sh
FRESHCOAT_ID=org.example.wall FRESHCOAT_NAME="My Wall" scripts/bundle.sh
```

This makes `dist/My Wall.app`. The two variables are the only place: the app, the extension, the log and the library folder (`~/Library/Application Support/My Wall`) follow them. Use an id under a domain or account name of yours, and use the same two values for every build. `scripts/bundle.sh --debug` with the same variables is a quick check that never touches your desktop.

Good to know:

- Run only one of the two at a time, and have the lock screen switched on in only one. Both would set the same desktop.
- Some sentences inside the app still say Freshcoat, and the icon is the same (`crates/app/icon/make.sh` draws it). If you hand your copy to others, change both, say that it isn't the official one, and pass on your source, as the GPL asks. The button for it in Settings takes its address from `repository` in `Cargo.toml`.
- Move your library over with Settings > Export in one and by opening the file in the other.

### Sending a change back

Freshcoat gets better when good ideas land in this one app, so please send yours back, also small ones.

1. Make a branch from the newest `main` with only that one thing. Your id, name and private taste stay out of it.
2. Run the three commands above, and look at the result in the lab or the running app. A person has to have looked, not only an agent.
3. Open a pull request from a fork, with a sentence on what it is good for and a picture or short recording of anything visible. [CONTRIBUTING.md](CONTRIBUTING.md#sending-it) has the commands.

Not sure whether it fits? Open an issue with a picture before you spend a weekend on it.
