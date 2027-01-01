"""Enforce the explicitly enabled full main suite for a promotion dispatch."""

import json
import os
import re
import sys

REQUIRED = [
    "scope", "lint", "workspace-tests", "example-tests", "test-count-gate",
    "workspace-check", "linux-tests", "appimage", "macos-tests", "macos-app",
    "wasm-portable-check", "supply-chain",
]


def validate_needs(needs: dict[str, dict[str, str]]) -> list[str]:
    failures = []
    required = [*REQUIRED]
    if os.environ.get("INCLUDE_PROMOTION_GATE") == "true":
        required.append("promotion-gate")
    for name in required:
        job = needs.get(name)
        if job is None:
            failures.append(f"{name}: missing")
        elif job.get("result") != "success":
            failures.append(f"{name}: {job.get('result', 'unknown')}")
    return failures


def main() -> None:
    if re.fullmatch(r"[0-9a-f]{40}", os.environ.get("PROMOTION_MERGE_SHA", "")) is None:
        print("Promotion gate is missing the immutable merge candidate SHA.", file=sys.stderr)
        raise SystemExit(1)
    failures = validate_needs(json.loads(os.environ["NEEDS"]))
    if failures:
        print("Promotion suite did not pass: " + "; ".join(failures), file=sys.stderr)
        raise SystemExit(1)
    print("Every enabled full main suite job completed successfully.")


if __name__ == "__main__":
    main()
