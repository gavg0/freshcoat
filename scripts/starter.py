#!/usr/bin/env python3
"""Puts pictures from a library into crates/kit/src/starters.json, what every new library begins with.

    scripts/starter.py "Daylight" path/to/pictures/<id>.json="Sea Fog"    one more at the end of a collection
    scripts/starter.py "Low Tide" a.json b.json c.json d.json e.json f.json  a new collection of 6 to 9 pictures

The name behind = is the picture's, else it keeps the one it has. The file is written in the exact form the app writes.
"""
import datetime
import json
import pathlib
import re
import sys

FILE = pathlib.Path(__file__).resolve().parent.parent / "crates/kit/src/starters.json"
MINUTES = [180, 60, 120, 240, 480, 720, 30, 15, 2880]


def slug(name: str) -> str:
    return "starter-" + re.sub(r"[^a-z0-9]+", "-", name.lower()).strip("-")


def number(text: str) -> "int | float":
    value = float(text)
    return int(value) if value.is_integer() else value


def picture(word: str, date: str) -> dict:
    path, _, name = word.partition("=")
    own = json.loads(pathlib.Path(path).read_text(), parse_float=number)
    recipe = own["recipe"]
    if "shape" not in recipe:
        sys.exit(f"{path} stands on a photo. Starters are drawn from a shape, so nobody's photo has to come along.")
    for place, layer in enumerate(recipe["layers"], 1):
        layer["id"] = f"00000000-0000-0000-0000-{place:012}"
    name = name or own["name"]
    return {"createdAt": date, "id": slug(name), "name": name, "recipe": recipe, "updatedAt": date}


def main() -> None:
    if len(sys.argv) < 3:
        sys.exit(__doc__)
    title, words = sys.argv[1], sys.argv[2:]
    all_of_it = json.loads(FILE.read_text())
    collections, pictures = all_of_it["collections"], all_of_it["pictures"]
    collection = next((one for one in collections if one["name"] == title), None)
    if collection is None:
        date = datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%S.000Z")
        used = {one["interval"]["minutes"] for one in collections if one["mode"] == "interval"}
        interval = {"dayStart": 540, "minutes": next((step for step in MINUTES if step not in used), MINUTES[0]), "random": False}
        collection = {"createdAt": date, "darkOnly": True, "focus": [], "id": slug(title), "interval": interval, "mode": "interval",
                      "name": title, "pictures": [], "sun": {"starts": {}, "swaps": {}}, "updatedAt": date}
        collections.append(collection)
    new = [picture(word, collection["createdAt"]) for word in words]
    # The pictures lie in the file in the order of their collections.
    place = 0
    for one in collections:
        place += len(one["pictures"])
        if one is collection:
            break
    pictures[place:place] = new
    collection["pictures"] += [one["id"] for one in new]
    if not 6 <= len(collection["pictures"]) <= 9:
        sys.exit(f"{title} would have {len(collection['pictures'])} pictures. A collection here has 6 to 9.")
    for kind in (collections, pictures):
        for key in ("id", "name"):
            values = [one[key] for one in kind]
            if len(set(values)) < len(values):
                sys.exit(f"this {key} is there already: {next(value for value in values if values.count(value) > 1)}")
    FILE.write_text(json.dumps(all_of_it, separators=(",", ":"), ensure_ascii=False, sort_keys=True))
    print(f"{len(pictures)} pictures in {len(collections)} collections")


main()
