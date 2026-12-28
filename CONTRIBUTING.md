# Contributing

You changed something in Freshcoat and like it? Please send it back. The wish behind this repository is one app that keeps getting better, not many copies that drift apart. Small things count: a palette, a better sentence, a fixed corner.

[AGENTS.md](AGENTS.md) says where things are and how to try them.

## What fits

- New palettes, shapes, effects, starter pictures and collections. A shape that began as [a file of your own](AGENTS.md#turn-a-shape-file-into-a-real-shape), written by you or by an agent, is welcome too
- Fixes, also for Macs, displays and macOS versions I don't have
- Anything that makes a page calmer, quicker or clearer
- Bigger ideas: open an issue with a picture or a few sentences first, so you don't build something that can't go in

What doesn't fit: accounts, statistics, anything that tells somebody about the people who use it, anything that needs a permission prompt, and pictures you don't have the rights to. If it's only for your own taste, keep [a copy of your own](AGENTS.md#a-copy-of-your-own). That's just as welcome.

## A good pull request

- does one thing, and says in a sentence or two what it is good for
- shows a picture or a short recording of anything visible, before and after if something changed
- has a test for logic
- leaves out your own id and name, reformatted files and changes nobody asked for

Run these first:

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace                # about 10 minutes
live/tests/run.sh pure playback      # only if you changed something in live/
```

The rules that matter most are in [AGENTS.md](AGENTS.md#rules): tests never touch the real desktop, no permission prompts, and libraries people have stay readable and look the same.

## Sending it

With [gh](https://cli.github.com), from your checkout:

```sh
gh repo fork --remote --remote-name fork                   # your copy on GitHub, once
git fetch origin && git switch -c rain origin/main         # a branch with only this one thing
git add crates/kit/src/shapes.rs crates/render/src/shader.metal
git commit -m "feat: a shape that rains"
git push -u fork rain
gh pr create --web                                         # opens the page: write a sentence, drag the picture in
```

Without gh, press Fork on [github.com/gavg0/freshcoat](https://github.com/gavg0/freshcoat), push the branch to your fork, and GitHub offers to open the pull request.

If the recorded files conflict (`reference.json`, `stills.txt`, `moving.txt`, the hash in `stills.rs`), somebody else's shape or palette went in first. Take the version from `main` and [record again](AGENTS.md#record-pictures-again), never merge them by hand.

## Agents

Changes written with an AI agent are welcome. One condition: a person has looked at the result in the running app or the lab before it is sent, and can say what it does. Please mention in the pull request what you tried yourself.

## Licence

Freshcoat is under the GPL, version 3 or later. What you send is under the same licence (GPL-3.0-or-later), and you confirm that you may give it. If something comes from another project, say from where and under which licence, and add it to `THIRD_PARTY_NOTICES.md`.

One person looks after this in their free time, so an answer can take a while.
