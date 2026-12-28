# Third-party notices

Freshcoat is Copyright (C) 2026 gavg0 and free software under the GNU General Public License, version 3 or (at your option) any later version. The full text is in [LICENSE](LICENSE).

That covers Freshcoat's own code. What is listed here was made by others and stays under its own licence, in this repository and in the finished app.

## Fonts

All under the SIL Open Font License 1.1, also as part of the program. The licence lies beside the fonts.

| Font | Files | Licence text |
|---|---|---|
| [Anybody](https://github.com/Etcetera-Type-Co/Anybody), Copyright 2020 The Anybody Project Authors | `crates/ui/assets/fonts/Anybody-Variable.ttf`, unchanged | [OFL-Anybody.txt](crates/ui/assets/fonts/OFL-Anybody.txt) |
| Freshcoat Poster, cut from Anybody by `scripts/cuts.py`: one file for each width, fewer characters, a name of its own | `crates/ui/assets/fonts/poster/*.ttf` | [OFL.txt](crates/ui/assets/fonts/poster/OFL.txt) |
| [IBM Plex](https://github.com/IBM/plex) Sans and Mono, Copyright 2017 IBM Corp. with Reserved Font Name "Plex" | `crates/ui/assets/fonts/IBMPlex*.ttf`, unchanged | [OFL-IBMPlex.txt](crates/ui/assets/fonts/OFL-IBMPlex.txt) |

If you change a Plex file, the licence asks you to give it another name.

## Icons

[Lucide](https://lucide.dev) 1.45.0, ISC, with some icons from [Feather](https://github.com/feathericons/feather), MIT. The drawings come with the crate `bezel-icons` and don't lie in this repository. Both texts: [lucide.txt](crates/app/licences/lucide.txt).

## Functions in the shaders

### Hash without Sine, by David Hoskins

https://www.shadertoy.com/view/4djSRW, MIT: [hoskins.txt](crates/app/licences/hoskins.txt)

`hash12` and `hash22` are `h21` and `h22` in `crates/render/src/shader.metal`, and `h21` in `crates/render/src/film.metal`. All noise and grain is made with them.

### From the articles of Inigo Quilez

https://iquilezles.org/articles, where he puts the technical code snippets under the MIT licence: [quilez.txt](crates/app/licences/quilez.txt). His finished shader art is not under it. If you recognise any in here, please open an issue.

- [Smooth minimum](https://iquilezles.org/articles/smin): `smin` in `crates/render/src/shader.metal` is the polynomial version from an earlier state of the article
- [Domain warping](https://iquilezles.org/articles/warp): `foldH` in the same file feeds noise with noise as shown there, with the same offsets

## Oklab, by Björn Ottosson

https://bottosson.github.io/posts/oklab

`oklab` and `linear_rgb` in `crates/kit/src/palette.rs` use his matrices, rounded to four places. He gives the code away as public domain, or under the MIT licence for those who prefer it: https://bottosson.github.io/misc/License.txt

## The live wallpaper extension

Parts of `live/` come from or follow two projects, both MIT:

- [LiveWall](https://github.com/olchu/livewall), Copyright (c) 2026 Oleg Churkin
- [Phosphene](https://github.com/kageroumado/phosphene), Copyright (c) 2026 kageroumado

Which files, and both licence texts: [live/NOTICE.md](live/NOTICE.md).

## What is linked in

The finished app also contains [bezel](https://github.com/crabtalk/bezel), a modified [gpui](https://github.com/zed-industries/zed) and some three hundred other crates. `crates/app/assets/licences.json` holds each of them with its version and licence text, and the app shows the same list under Settings, Licences. After a dependency changed, `python3 crates/app/licences/make.py` writes it again.
