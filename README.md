# Freshcoat

Freshcoat draws wallpapers for your Mac and changes them during the day: every few minutes, every few hours, or with the light of the day where you are.

A picture in Freshcoat isn't an image file but a small recipe: a shape or a photo of yours, colours, effects and text. Your Mac's graphics chip draws it at the real size of each display, so nothing is stretched.

It is free, it has no account and no statistics, and its source is here for you to change.

**[Download Freshcoat](https://github.com/gavg0/freshcoat/releases/latest)** (Apple silicon, macOS 26 or newer)

![Home: a new picture to shuffle, the Studio and the Library beside it, and your pictures below](docs/pictures/home.jpg)

- **Library**: everything you have on one page. Click a picture to see it large with its settings, and put it on when you like it
- **Collections**: pictures that take turns, from every 5 minutes to once a week, or by the sun
- **New collection**: pick a style, like wet paint, ribbed glass or northern light, and Freshcoat makes new pictures in it for as long as you like. The ones you click become your collection. Two styles go together, and any collection or picture you have can be the style
- **Shuffle**: one new picture after the other. Throw it away, keep it, or hold its shape, effect or colours and change the rest. It learns what you like, and makes twelve finishes from a photo or video of yours
- **Studio**: 19 shapes, 23 effects, and text you write on the picture itself. [Shapes and effects of your own](#shapes-of-your-own) are one text file each
- **Several displays**: the same picture everywhere, or another one on each
- **Lock screen**: pictures and your own videos can move there until you unlock
- **Going back**: ⌘Z takes back what you did, on every page. What you delete waits in Settings for 30 days, and **Back to …** puts on what was up before
- **Your photos**: drop photos, videos or a whole folder on the window. Freshcoat copies them once and never changes your files
- **Agents**: [let Claude Code or another AI agent in](#let-an-agent-in), and it makes pictures, collections and new shapes when you ask for them
- **Files**: any picture as a PNG, JPEG or HEIC at the size of your display or larger, by the menu, by copying or by dragging it out. And pictures, collections or the whole library as one `.freshcoat` file to keep or give away

It comes with 107 pictures in 15 collections and 11 styles for new ones. The app is in English.

![New collection: fifteen new pictures in the style Wet paint, and the seven that were taken](docs/pictures/new-collection.jpg)

| | |
|---|---|
| ![A collection that changes with the sun in Lisbon](docs/pictures/stage.jpg) | ![The Library, with another collection on each of three displays](docs/pictures/library.jpg) |
| ![Shuffle, with three pictures kept](docs/pictures/shuffle.jpg) | ![A picture in the Studio, in other colours](docs/pictures/studio.jpg) |

## Install

Freshcoat is made and tested on macOS 27.4 with an M3 Pro. If something is off on another version, [please say so](../../issues).

1. Get the `.dmg` from the [latest release](https://github.com/gavg0/freshcoat/releases/latest), open it and drag Freshcoat to Applications.
2. Open Freshcoat. macOS stops it the first time, because the app isn't notarized: that needs a paid Apple developer account. Click Done.
3. Open System Settings > Privacy & Security, scroll down and click Open Anyway.

If you would rather not trust a download, [build it yourself](#build-it-yourself).

Your desktop stays as it is until you set a picture or a collection. Pictures change while Freshcoat is running. Closing the window or pressing ⌘Q leaves it running in the menu bar, ⌥⌘Q ends it, and in Settings you can have it open at login.

Buttons click and sliders tick, as loud as the alert sounds of your Mac. Settings has a switch for it.

To begin again, **Reset…** at the end of Settings moves everything Freshcoat keeps to the Trash and opens it like on a new Mac.

### New versions

Once a day Freshcoat asks GitHub whether there is a newer version. If so, a dot appears on the gear and a line in the menu bar menu. Settings says what is new, and one click installs it and opens Freshcoat again. It never installs anything by itself. In Settings you can switch the daily question off, and **Check now** is always there.

A new version is only taken when it is signed by Freshcoat's maker. The old one steps aside once the new one was checked, and comes back by itself if the new one doesn't open. Your library, your settings and your desktop stay as they are. A copy you built yourself, or one outside the Applications folder, leaves itself alone.

## The lock screen

macOS has no official way for other apps to put moving pictures on the lock screen. Freshcoat uses a part of macOS that Apple's own moving wallpapers use and doesn't document for others (the extension point `com.apple.wallpaper`). So, honestly:

- Any macOS update can break it. Freshcoat is built to show the same picture as a still one then.
- It is off until you switch it on, and the app has to be in the Applications folder.
- Freshcoat first makes a film of the picture. That takes a few minutes and needs 3 GB of free space while it works.
- Settings decide how far ahead it works: only the next picture or the whole collection, how much space the films may take (1, 3 or 10 GB), and whether it makes them only while the Mac is plugged in.
- Freshcoat then writes itself as the chosen wallpaper into macOS's own settings (`~/Library/Application Support/com.apple.wallpaper/Store/Index.plist`) and restarts the macOS process that draws wallpapers, so the desktop may flicker once.
- What those settings said before is kept as `live/macos-before.plist` in the library folder. When you switch the lock screen off, the same picture stays, only still.

## Shapes of your own

A shape is a small text file: a few lines with its name and its sliders, and one function that gives the colour of a place. You don't need the source of Freshcoat or any tool to write one.

1. In the Studio, click **Your own** at the beginning of the shapes, or in one of the trays with effects. Freshcoat makes a file that already draws something and puts it on the picture.
2. **Show file** opens the folder. Change the text with any editor and save it: the picture follows. If something is wrong, Freshcoat says what and in which line, and keeps the version that worked last.
3. From then on it is in the Studio and in Shuffle, with its sliders.

Throw the file away and your pictures keep the look they had last. Put it back and they are drawn again.

**Shapes from others.** A `.freshcoat` file can bring shapes along. Freshcoat asks before it uses one for the first time, and until you say yes the pictures only show how they looked at the sender's. A shape can only calculate colours: it has no way to your files, the network or other apps. Anything else in its text is refused, and it is first tried in a process of its own that is stopped when it takes too long. One that turns slow later is put aside, and your pictures keep the look they had last. Two things nobody can rule out: that your Mac stutters for a second or two before that happens, and a mistake in macOS's own graphics driver. So say yes to people you know, as with any file.

## Let an agent in

An AI agent on your Mac can use Freshcoat for you: "make me a dark collection for the evening, like wet asphalt". It sees what it draws and tries again until it is good. It knows the styles too, so "nine pictures like Rain, but blue" is one step, and it can write new shapes. Pleats, one of the 19, and the collection After Closing were made that way, with nothing but these tools.

1. In Freshcoat's Settings, switch on **Connect an agent**.
2. For Claude Code, copy the line and paste it into a terminal once. For other agents, choose **Another agent**: the lines go into its list of MCP servers.
3. Ask it for wallpapers. Freshcoat has to be open.

What it did is one notice with **Undo**. It can move things to Recently deleted, but not delete them for good, and it can't change a setting. Before it changes a shape file you wrote, your version goes into `Shapes/Before`. Your own photos are never shown to it.

Good to know: while the switch is on, every program that runs under your name on this Mac can come in the same way. Nothing can come in over the network. Freshcoat sends nothing anywhere for this, but what an agent sees, your pictures and their names, goes to whoever makes that agent. Switch it off and the way in is gone.

## What Freshcoat writes on your Mac

| Where | What |
|---|---|
| `~/Library/Application Support/Freshcoat` | your library, the photos and videos you brought in, your own shapes, what you deleted in the last 30 days, unfinished work from the Studio, which pictures were up last, drawn pictures, films for the lock screen, what GitHub said about the newest version, a log |
| `~/Library/Caches/dev.gavg.freshcoat` | small previews, and the sounds of buttons and sliders |
| `~/Library/Preferences/dev.gavg.freshcoat.plist` | what macOS keeps for every app, like the place of a window |
| `~/Library/Containers/dev.gavg.freshcoat.live` | the lock screen extension's own log and thumbnails |
| `~/Library/Application Scripts/dev.gavg.freshcoat.live` | an empty folder that macOS makes for the extension |

While a new version is loaded it lies in a folder for temporary files that macOS chooses. The old version is thrown away once the new one is open.

The recipes are tiny. Drawn pictures and films are not: Settings shows how much they take and can clear the drawn ones.

The desktop changes when you set something. The accent colour, the login item and the lock screen change only when you switch them on. Freshcoat uses the network for three things. Two of them only when you ask: a city you look up for the sun goes to Apple's map service, and macOS wallpapers you download come from Apple. The third is the question for a newer version, once a day, which goes to GitHub until you switch it off in Settings. GitHub sees what every website sees, your internet address, and the name Freshcoat. It isn't told your version or anything about you. Freshcoat asks for no permission.

### Getting rid of all of it

1. In Freshcoat's Settings, switch off the lock screen, the accent colour and Open at login.
2. Next to My desktop, click **Leave it alone** and then **Put my wallpaper back**. If one of macOS's moving landscapes was on before, only System Settings > Wallpaper can bring it back. The same goes for a Space that still shows a picture from Freshcoat.
3. End Freshcoat with ⌥⌘Q and move it to the Trash.
4. Delete what is left. **This deletes your pictures too**, so export them first if you want to keep them:

   ```sh
   rm -rf ~/Library/Application\ Support/Freshcoat ~/Library/Caches/dev.gavg.freshcoat \
     ~/Library/Preferences/dev.gavg.freshcoat.plist ~/Library/Containers/dev.gavg.freshcoat.live \
     ~/Library/Application\ Scripts/dev.gavg.freshcoat.live
   ```

   If macOS doesn't let your terminal delete the last two, delete them in the Finder.

## Build it yourself

You need [rustup](https://rustup.rs) and Apple's command line tools for macOS 26 or newer (`xcode-select --install`). No Xcode, no developer account. rustup fetches the right Rust version by itself.

```sh
git clone https://github.com/gavg0/freshcoat
cd freshcoat
scripts/bundle.sh          # dist/Freshcoat.app
```

The first build downloads about 300 crates, takes a few minutes (2 on an M3 Pro) and needs 2 GB of space. `cargo clean` gives that back.

Move `Freshcoat.app` to Applications and open it.

A copy you built never updates itself and doesn't ask GitHub: get the newer source and build again.

Without a certificate the app is signed for your Mac only, and macOS takes every new build for a new app: after an update, switch Open at login off and on again. If you build often, make a certificate in Keychain Access (Certificate Assistant > Create a Certificate, type Code Signing) and name it: `FRESHCOAT_SIGN_ID="My Certificate" scripts/bundle.sh`.

## Change it

Freshcoat is meant to be changed. Another palette, a new shape, a page that works the way you like it: with an AI agent or by hand, you don't have to know the whole code. For [a shape or an effect](#shapes-of-your-own) you don't need the code at all.

**[AGENTS.md](AGENTS.md)** is the way in, for people and for agents. It has a map of the code, the quickest way to see a change, and recipes with exact steps for palettes, styles, shapes, effects, starter pictures, pages, settings and the introduction. If you use a coding agent, open this folder with it and say what you want.

```sh
FRESHCOAT_SUPPORT_DIR="$PWD/target/library" cargo run -p freshcoat    # the app with a library of its own

scripts/lab.sh studio start          # one page on made-up data, in a window behind everything else
scripts/lab.sh studio snap first     # writes a picture of it and prints where
scripts/lab.sh studio stop
```

A copy started with `cargo run`, the tests and the lab can't change your desktop, accent or login items. Only the finished app can.

You can keep your version for yourself, with its own name beside the official one:

```sh
FRESHCOAT_ID=org.example.wall FRESHCOAT_NAME="My Wall" scripts/bundle.sh
```

If others might like it too, please **send it back**. One Freshcoat that keeps getting better is more fun than twenty that drift apart. [CONTRIBUTING.md](CONTRIBUTING.md) is short.

## When the lock screen doesn't do what it should

These only read:

```sh
cargo run -p freshcoat-desktop --example lock_screen
log show --last 1h --info --predicate 'subsystem == "dev.gavg.freshcoat.live"'
```

Their output helps in a bug report. It can contain names of your pictures, files and displays, so look through it first.

## Licence

Freshcoat is free software under the [GNU General Public License](LICENSE), version 3 or later. Copyright © 2026 gavg0.

Fonts, icons and code by others keep their own licences, listed in [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) and in the app under Settings. The lock screen extension builds on [LiveWall](https://github.com/olchu/livewall) and Phosphene ([live/NOTICE.md](live/NOTICE.md)).

Freshcoat is an independent project. It isn't made or endorsed by Apple. Mac, macOS and Finder are trademarks of Apple Inc. macOS's own wallpapers belong to Apple, and Freshcoat contains none of them.
