# Making a release

Every Freshcoat asks GitHub once a day for the latest release. It takes the new version only if two things fit: the file is signed with the **key for releases**, and the app in it with the same **certificate** as the one before. Whoever has both can put a program on every Mac with Freshcoat, so neither is ever in this repository, in a log or in a chat.

## Once

This has been done: `KEY` and `CERTIFICATE` in `crates/update/src/source.rs` are the public halves. It stands here for the day one of them has to be made anew, and for a fork with releases of its own.

Do this together, in a folder that isn't in the repository and isn't synced: `mkdir ~/freshcoat-keys && cd ~/freshcoat-keys`. Each password below is a new one that the password manager makes. `SOURCE` is the folder of the repository.

1. **The certificate.** It gives the app its identity on every Mac. Leave this out if you go on with one you have.

   ```sh
   /usr/bin/openssl req -x509 -newkey rsa:2048 -days 7300 -subj "/CN=Freshcoat" -keyout draft.key -out draft.crt \
     -addext "keyUsage=critical,digitalSignature" -addext "extendedKeyUsage=critical,codeSigning"
   /usr/bin/openssl pkcs12 -export -inkey draft.key -in draft.crt -out freshcoat-certificate.p12
   security import freshcoat-certificate.p12 -k ~/Library/Keychains/login.keychain-db -T /usr/bin/codesign
   security find-certificate -c Freshcoat -Z | awk '/SHA-1/ { print tolower($3) }'
   rm draft.key draft.crt
   ```

   The first two ask for a password (use the same one), the third asks for it again. The fourth prints forty characters. They aren't secret, and go into `CERTIFICATE` in `crates/update/src/source.rs`.
2. **The key for releases.** It says that a file is ours.

   ```sh
   cargo run -q --manifest-path SOURCE/Cargo.toml -p freshcoat-update --example sign -- new freshcoat-release.key
   ```

   It asks for a second password twice, and prints one line that begins with `RW`. That is the public half, and goes into `KEY` beside the certificate. Until both are there, no copy ever asks or updates.
3. **Copies.** The two files and the two passwords go into the password manager. The two files alone go onto a USB stick that lies somewhere else.
4. **Try the copy from the stick** before the first release, with any file:

   ```sh
   cargo run -q --manifest-path SOURCE/Cargo.toml -p freshcoat-update --example sign -- file /Volumes/STICK/freshcoat-release.key some-file
   cargo run -q --manifest-path SOURCE/Cargo.toml -p freshcoat-update --example sign -- check RW… some-file
   ```

   The second one has to say `signed with this key`. Then delete the folder. For a release the key comes from the stick or the password manager.

What is lost when something is lost:

| | What happens | What to do |
|---|---|---|
| The key or its password | Nobody's Freshcoat takes another version. All of them go on working | A new key, a new version with it, and everybody loads that one by hand, once |
| The certificate | The same. macOS also takes the next version for another app, so "Open at login" has to be switched on again | The same with a new certificate |
| Somebody else has the key | They still need the certificate, and a way to put files on the release page | A new key right away, a version by hand, and a word about it on the page |
| Somebody else has both | They can put a program on every Mac once they also get into the GitHub account | The same, and take the releases offline until then |

Another Mac needs the same certificate: import the `.p12` there. A new one with the same name is another one. The certificate above is good for twenty years; the last release before it runs out has to say what to do.

## Every time

1. The version in `Cargo.toml` is higher than the last one. `cargo test --workspace` passes, and everything is committed.
2. `FRESHCOAT_SIGN_ID="<certificate>" scripts/release.sh <key file>`. It builds the `.dmg` and the `.zip` with the same app, checks both signatures as a Freshcoat out there would, and publishes nothing.
3. Open the `.dmg`, put that Freshcoat into Applications and use it for a while.
4. Try the way there: `scripts/try-update.py build`, then `serve good` and `serve closes`. The second one has to come back by itself.
5. On GitHub, a **draft** with the tag `v<version>`. Its text is what people read in Settings: `## New` and `## Fixed`, and lines that begin with `- `. No links and no pictures, they aren't shown there.
6. Upload all three files, the `.dmg`, the `.zip` and the `.zip.minisig`. Only then publish it: from that moment on it is the latest.
7. On a Mac with the version before: Settings > Check now > Install and restart.

If it turns out to be bad: delete the release on GitHub, and nobody else gets it. Whoever has it already needs a higher version, because Freshcoat never goes back to an older one.

## Three promises to every version out there

- The app answers `--are-you-well` with `Freshcoat <version>` and ends. The version before asks that before it makes room.
- After an update it removes `updating.json` from its library once it is up. Without that the version before comes back after a minute.
- Until then it writes nothing into the library that the version before can't read, and throws nothing away. If the new one doesn't start, the old one comes back and has to find its library as it was.

The first two are in `crates/update/src/stand_by.rs`. A release that breaks one of them can only be loaded by hand.

The third one is `begin_trial` and `end_trial` in `crates/model/src/model/life.rs`: new starters, which may have a shape the version before doesn't know, come in and old things are cleared out only once the new version is up. Whatever else a release writes as soon as it starts belongs there too, or it is a new key beside the ones that are there. Afterwards it may write what it likes. Somebody who goes back by hand later sees what the old version can read, and nothing is lost: what it can't read it leaves alone or puts aside (`state-unreadable.json`, `draft-unreadable.json`).
