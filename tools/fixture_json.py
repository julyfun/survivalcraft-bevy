"""Pack fixture JSON exports or unpack them for tools that read plain JSON."""

import argparse
import gzip
import tempfile
from pathlib import Path

FIXTURES = Path(__file__).resolve().parents[1] / "tests" / "fixtures"


def write_gzip(source, destination):
    raw = source.read_bytes()
    if destination.exists() and gzip.decompress(destination.read_bytes()) == raw:
        return

    with tempfile.NamedTemporaryFile(dir=destination.parent, delete=False) as stream:
        temporary = Path(stream.name)
    try:
        temporary.write_bytes(gzip.compress(raw, compresslevel=9, mtime=0))
        temporary.replace(destination)
    finally:
        temporary.unlink(missing_ok=True)


def unpack_gzip(source, destination):
    raw = gzip.decompress(source.read_bytes())
    try:
        with destination.open("xb") as stream:
            stream.write(raw)
    except FileExistsError:
        if destination.read_bytes() != raw:
            raise ValueError(f"{destination} has local changes. Move it before unpacking.")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("action", choices=("pack", "unpack"))
    parser.add_argument("paths", nargs="*", type=Path)
    args = parser.parse_args()
    packing = args.action == "pack"
    suffix = ".json" if packing else ".json.gz"
    if packing and not args.paths:
        parser.error("pack needs a JSON file or a fixture directory")

    sources = set()
    for path in args.paths or [FIXTURES]:
        path = path.resolve()
        if not path.is_relative_to(FIXTURES):
            parser.error(f"path must be under {FIXTURES}: {path}")
        if path.is_dir():
            sources.update(path.rglob(f"*{suffix}"))
        elif path.is_file() and path.name.endswith(suffix):
            sources.add(path)
        else:
            parser.error(f"expected a fixture directory or {suffix} file: {path}")
    if not sources:
        parser.error(f"no {suffix} files found")

    for source in sorted(sources):
        try:
            if packing:
                write_gzip(source, source.with_suffix(".json.gz"))
            else:
                unpack_gzip(source, source.with_suffix(""))
        except (OSError, ValueError, EOFError) as error:
            parser.exit(1, f"{source}: {error}\n")


if __name__ == "__main__":
    main()
