#!/usr/bin/env python3
"""Tries a whole update with a copy of Freshcoat under a name of its own and with releases that are made up. All of it lies in
target/try, nothing asks GitHub, and neither the desktop nor /Applications is touched.

    scripts/try-update.py build          the copy that will update itself. Again after every change to the code.
    scripts/try-update.py serve <kind>   gives out the next version on this Mac until ctrl-C. Then open the copy and click.
    scripts/try-update.py shelf          puts two local builds on the shelf of the copy: "try good" and "try closes"
    scripts/try-update.py use <which>    changes places from outside, as scripts/local.sh does. stable, or good, or closes
    scripts/try-update.py forget         puts the first copy back and empties its library

The kinds: good, slow (it takes ten seconds to load), closes (it ends as soon as it is opened), hangs (it opens no window),
drops (the connection ends halfway), stranger (signed with another key), changed (a file in it is another one), sealed
(another certificate).
"""

import http.server
import json
import os
import pathlib
import plistlib
import shutil
import subprocess
import sys
import time

ROOT = pathlib.Path(__file__).resolve().parent.parent
HOME = ROOT / "target/try"
APP = HOME / "Applications/Update Try Debug.app"
FIRST = HOME / "first/Update Try Debug.app"
LIBRARY = HOME / "support"
SIGN = ROOT / "target/debug/examples/sign"
PORT = 47814
PAGE = f"http://127.0.0.1:{PORT}/"
NEXT = "9.0.1"
NOTES = """## New
- This version is made up, and everything it says about itself too
- It came from this Mac
## Fixed
- Nothing"""

# Stands in for a version that is well when it is asked, and then isn't.
BROKEN = """#include <stdio.h>
#include <string.h>
#include <unistd.h>
int main(int count, char **words) {
    if (count > 1 && !strcmp(words[1], "--are-you-well")) { puts("Freshcoat %s"); return 0; }
    for (;%d;) sleep(1);
    return 1;
}"""


def run(*words, **more):
    return subprocess.run([str(word) for word in words], check=True, text=True, **more)


def ask(*words):
    return run(*words, stdout=subprocess.PIPE).stdout.strip()


def certificate(name):
    """One of its own, in a keychain of its own that no other program looks into."""
    keychain, made = HOME / f"{name}.keychain-db", HOME / f"{name}.hash"
    if not keychain.exists():
        key, cert, both = (HOME / f"{name}.{end}" for end in ("key", "crt", "p12"))
        run("/usr/bin/openssl", "req", "-x509", "-newkey", "rsa:2048", "-nodes", "-days", "30", "-subj", f"/CN=Freshcoat {name}",
            "-addext", "keyUsage=critical,digitalSignature", "-addext", "extendedKeyUsage=critical,codeSigning",
            "-keyout", key, "-out", cert, stderr=subprocess.DEVNULL)
        run("/usr/bin/openssl", "pkcs12", "-export", "-inkey", key, "-in", cert, "-out", both, "-passout", "pass:try")
        run("security", "create-keychain", "-p", "try", keychain)
        run("security", "import", both, "-k", keychain, "-P", "try", "-T", "/usr/bin/codesign", stdout=subprocess.DEVNULL)
        run("security", "set-key-partition-list", "-S", "apple-tool:,apple:,codesign:", "-s", "-k", "try", keychain,
            stdout=subprocess.DEVNULL)
        made.write_text(ask("/usr/bin/openssl", "x509", "-in", cert, "-noout", "-fingerprint", "-sha1").split("=")[1].replace(":", ""))
        for file in (key, cert, both):
            file.unlink()
    run("security", "unlock-keychain", "-p", "try", keychain)
    return keychain, made.read_text()


def seal(app, name="try"):
    keychain, identity = certificate(name)
    run("codesign", "--force", "--timestamp=none", "--keychain", keychain, "--sign", identity, app, stderr=subprocess.DEVNULL)


def about(app, change):
    file = app / "Contents/Info.plist"
    info = plistlib.loads(file.read_bytes())
    change(info)
    file.write_bytes(plistlib.dumps(info))


def key(name):
    file, public = HOME / f"{name}.minisign", HOME / f"{name}.pub"
    if not file.exists():
        public.write_text(ask(SIGN, "throwaway", file))
    return file, public.read_text()


def told():
    """What the copy is told while it is compiled: who it is and where its releases come from."""
    return {"FRESHCOAT_ID": "org.example.freshcoat-try", "FRESHCOAT_NAME": "Update Try", "FRESHCOAT_TRY_FROM": PAGE + "latest",
            "FRESHCOAT_TRY_KEY": key("ours")[1]}


def shelf(*words):
    there = {"FRESHCOAT_APP": str(APP), "FRESHCOAT_SUPPORT_DIR": str(LIBRARY)}
    words = ["cargo", "run", "-q", "-p", "freshcoat-update", "--example", "shelf", "--", *map(str, words)]
    # That one closes again is an answer too, and it says so itself.
    if subprocess.run(words, cwd=ROOT, env=os.environ | told() | there).returncode:
        sys.exit(1)


def local_builds():
    folder = HOME / "local"
    for minute, kind in enumerate(("closes", "good")):
        shutil.rmtree(folder, ignore_errors=True)
        folder.mkdir()
        app = folder / APP.name
        run("cp", "-Rc", FIRST, app)
        about(app, lambda info: info.update(FreshcoatLocal=f"try {kind}", FreshcoatBuilt=time.strftime(f"%Y-%m-%dT%H:%M:0{minute}Z", time.gmtime())))
        if kind == "closes":
            program = app / "Contents/MacOS/Freshcoat"
            program.unlink()
            version = plistlib.loads((app / "Contents/Info.plist").read_bytes())["CFBundleShortVersionString"]
            run("cc", "-x", "c", "-", "-o", program, input=BROKEN % (version, 0))
        seal(app)
        shelf("put", app)
    shutil.rmtree(folder)


def build():
    HOME.mkdir(parents=True, exist_ok=True)
    run("cargo", "build", "-q", "-p", "freshcoat-update", "--example", "sign", cwd=ROOT)
    words = told()
    made = pathlib.Path(run(ROOT / "scripts/bundle.sh", "--debug", stdout=subprocess.PIPE, env=os.environ | words).stdout.split("\n")[-2])
    shutil.rmtree(FIRST.parent, ignore_errors=True)
    FIRST.parent.mkdir()
    made.rename(FIRST)

    def change(info):
        info["LSEnvironment"]["FRESHCOAT_SUPPORT_DIR"] = str(LIBRARY)
        # The made-up GitHub has no certificate.
        info["NSAppTransportSecurity"] = {"NSAllowsLocalNetworking": True}

    about(FIRST, change)
    seal(FIRST)
    forget()


def forget():
    for folder in (APP.parent, LIBRARY, HOME / "support Versions", HOME / "support Copies"):
        shutil.rmtree(folder, ignore_errors=True)
    APP.parent.mkdir()
    run("cp", "-Rc", FIRST, APP)
    print(f"open \"{APP}\"")


def next_version(kind):
    """The .zip and its signature."""
    folder = HOME / "next"
    shutil.rmtree(folder, ignore_errors=True)
    folder.mkdir()
    app, packed = folder / APP.name, folder / f"Freshcoat-{NEXT}.zip"
    run("cp", "-Rc", FIRST, app)
    about(app, lambda info: info.update(CFBundleShortVersionString=NEXT, CFBundleVersion="90001"))
    if kind in ("closes", "hangs"):
        program = app / "Contents/MacOS/Freshcoat"
        program.unlink()
        run("cc", "-x", "c", "-", "-o", program, input=BROKEN % (NEXT, kind == "hangs"))
    seal(app, "other" if kind == "sealed" else "try")
    if kind == "changed":
        with open(app / "Contents/Resources/LICENSE", "a") as text:
            text.write("changed\n")
    run("ditto", "-c", "-k", "--keepParent", "--norsrc", "--noextattr", "--noacl", app, packed)
    run(SIGN, "file", key("other" if kind == "stranger" else "ours")[0], packed, stdout=subprocess.DEVNULL)
    shutil.rmtree(app)
    return packed


def serve(kind):
    packed = next_version(kind)
    names = [packed.name, packed.name + ".minisig"]
    size = {name: (packed.parent / name).stat().st_size for name in names}
    files = [{"name": name, "size": size[name], "browser_download_url": PAGE + name} for name in names]
    latest = {"tag_name": f"v{NEXT}", "name": NEXT, "draft": False, "prerelease": False, "body": NOTES, "assets": files}

    class GitHub(http.server.BaseHTTPRequestHandler):
        def do_GET(self):
            name = self.path.lstrip("/")
            if name != "latest" and name not in names:
                return self.send_error(404)
            data = json.dumps(latest).encode() if name == "latest" else (packed.parent / name).read_bytes()
            self.send_response(200)
            self.send_header("Content-Length", str(len(data)))
            self.end_headers()
            if name != names[0]:
                self.wfile.write(data)
            elif kind == "drops":
                self.wfile.write(data[: len(data) // 2])
            else:
                part = len(data) // 100 + 1
                for at in range(0, len(data), part):
                    self.wfile.write(data[at : at + part])
                    time.sleep(0.1 if kind == "slow" else 0)

    print(f"{NEXT} is out, {size[names[0]] / 1e6:.0f} MB: \"{kind}\". ctrl-C ends it.", flush=True)
    try:
        http.server.ThreadingHTTPServer(("127.0.0.1", PORT), GitHub).serve_forever()
    except KeyboardInterrupt:
        print()


KINDS = ("good", "slow", "closes", "hangs", "drops", "stranger", "changed", "sealed")
match sys.argv[1:]:
    case ["build"]:
        build()
    case ["forget"]:
        forget()
    case ["shelf"]:
        local_builds()
    case ["use", which]:
        shelf("use", which)
    case ["serve", kind] if kind in KINDS:
        serve(kind)
    case _:
        sys.exit(__doc__)
