#!/usr/bin/env python3
"""Package an existing release binary as an extract-in-place ZIP."""

import argparse
import os
from pathlib import Path
import tempfile
from zipfile import ZIP_DEFLATED, ZipFile, ZipInfo


ROOT = Path(__file__).resolve().parents[1]
APP = "csgo-inventory-editor"
TARGETS = (
    "x86_64-pc-windows-msvc",
    "x86_64-apple-darwin",
    "aarch64-apple-darwin",
    "x86_64-unknown-linux-gnu",
)
LICENSES = (
    ("LICENSE", "csgo_gc/editor/licenses/MIT.txt"),
    ("assets/OFL.txt", "csgo_gc/editor/licenses/GCEditorMono-OFL.txt"),
)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--target", choices=TARGETS, required=True)
    parser.add_argument("--binary", type=Path, help="Existing release binary")
    parser.add_argument("--output", type=Path, help="Destination ZIP path")
    args = parser.parse_args()

    executable = APP + ".exe" if args.target.endswith("-windows-msvc") else APP
    binary = args.binary or ROOT / "target" / "release" / executable
    output = args.output or ROOT / "dist" / f"{APP}-{args.target}.zip"
    files = [(binary, executable, 0o100755)]
    files.extend((ROOT / source, destination, 0o100644) for source, destination in LICENSES)

    if output.suffix.lower() != ".zip":
        parser.error(f"Output must have a .zip extension: {output}")
    for source, _, _ in files:
        if not source.is_file():
            parser.error(f"Required file missing: {source}")
        if source.resolve() == output.resolve():
            parser.error(f"Output would overwrite an input: {source}")

    try:
        output.parent.mkdir(parents=True, exist_ok=True)
        with tempfile.TemporaryDirectory(dir=output.parent) as temp_dir:
            temporary_zip = Path(temp_dir) / "package.zip"
            with ZipFile(temporary_zip, "w") as archive:
                for source, destination, mode in files:
                    entry = ZipInfo(destination)
                    entry.create_system = 3  # Unix modes, including execute permission.
                    entry.external_attr = mode << 16
                    archive.writestr(entry, source.read_bytes(), ZIP_DEFLATED, compresslevel=9)
            os.replace(temporary_zip, output)
    except OSError as error:
        parser.exit(1, f"Packaging failed: {error}\n")

    print(f"{output.resolve()} ({output.stat().st_size:,} bytes)")


if __name__ == "__main__":
    main()
