"""Check experimental release tags or print the next tag from Cargo.toml."""

from __future__ import annotations

import argparse
import re
from pathlib import Path

_NUMBER = r"(0|[1-9][0-9]*)"
_VERSION = re.compile(rf"{_NUMBER}\.{_NUMBER}\.{_NUMBER}-experimental")


def experimental_tag(version: str, increment: str | None = None) -> str:
    """Format a workspace version as a tag, raising ValueError on invalid input."""
    match = _VERSION.fullmatch(version)
    if not match:
        raise ValueError("expected MAJOR.MINOR.PATCH-experimental in [workspace.package]")
    major, minor, patch = map(int, match.groups())
    if increment == "minor":
        minor, patch = minor + 1, 0
    elif increment == "patch":
        patch += 1
    elif increment is not None:
        raise ValueError("choose a patch or minor increment")
    return f"v{major}.{minor}.{patch}-experimental"


def _workspace_version() -> str:
    # Non-experimental builds do not need a TOML parser.
    import tomllib

    with (Path(__file__).resolve().parents[2] / "Cargo.toml").open("rb") as manifest:
        version = tomllib.load(manifest)["workspace"]["package"]["version"]
    if not isinstance(version, str):
        raise ValueError("[workspace.package].version must be a string")
    return version


def _main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    action = parser.add_mutually_exclusive_group(required=True)
    action.add_argument("--check-tag", help="check an experimental tag against Cargo.toml")
    action.add_argument("--next", choices=("patch", "minor"), help="print the next tag")
    args = parser.parse_args()

    if args.check_tag is not None:
        # Reserve the channel even with a misplaced counter or separator.
        name = args.check_tag.removeprefix("v")
        if not re.search(r"(?<![a-z])experimental(?![a-z])", name, re.ASCII | re.I):
            return
    try:
        expected = experimental_tag(_workspace_version(), args.next)
    except ModuleNotFoundError:
        parser.error("experimental tags require Python 3.11 or newer")
    except (OSError, KeyError, TypeError, ValueError) as error:
        parser.error(f"cannot derive experimental tag from Cargo.toml ({error})")
    if args.check_tag is None:
        print(expected)
    elif args.check_tag != expected:
        parser.error(f"expected experimental tag {expected} for this workspace")


if __name__ == "__main__":
    _main()
