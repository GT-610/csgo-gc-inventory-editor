#!/usr/bin/env python3
"""Subset the OFL-licensed JetBrains Maple Mono Regular for the editor."""

import argparse
import itertools
from pathlib import Path

from fontTools import subset
from fontTools.ttLib import TTFont

ROOT = Path(__file__).resolve().parents[1]
FAMILY = "GC Editor Mono"


def repertoire():
    characters = set(range(32, 0x250)) | set(range(0x2000, 0x2070))
    characters.update(range(0x3000, 0x3040))
    characters.update(range(0xFF00, 0xFFF0))
    # All common Simplified Chinese glyphs, including names outside the UI.
    for first, second in itertools.product(range(0xA1, 0xF8), range(0xA1, 0xFF)):
        decoded = bytes((first, second)).decode("gb2312", errors="ignore")
        characters.update(map(ord, decoded))
    for locale in ("en-US", "zh-Hans"):
        source = ROOT / "csgo_gc" / "editor" / "languages" / f"{locale}.ftl"
        characters.update(map(ord, source.read_text(encoding="utf-8")))
    return characters


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path, help="Original JetBrainsMapleMono-Regular.ttf")
    parser.add_argument("--output", type=Path, default=ROOT / "assets" / "GCEditorMono-Regular.ttf")
    args = parser.parse_args()

    options = subset.Options()
    options.name_IDs = [0, 1, 2, 3, 4, 5, 6, 8, 11, 13, 14]
    options.hinting = False
    options.recalc_timestamp = False
    with TTFont(args.source, recalcTimestamp=False) as font:
        subsetter = subset.Subsetter(options=options)
        subsetter.populate(unicodes=repertoire())
        subsetter.subset(font)
        replacement_names = {
            1: FAMILY,
            3: "GCEditorMono-Regular;Subset",
            4: f"{FAMILY} Regular",
            6: "GCEditorMono-Regular",
        }
        for record in font["name"].names:
            if record.nameID in replacement_names:
                record.string = replacement_names[record.nameID]
        args.output.parent.mkdir(exist_ok=True, parents=True)
        font.save(args.output)


if __name__ == "__main__":
    main()
