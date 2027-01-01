"""Validate the immutable candidate selected for experimental-to-main CI."""

import json
import os
import re
import subprocess
from typing import Any

SHA = re.compile(r"[0-9a-f]{40}")


class CandidateError(ValueError):
    pass


def _sha(value: Any, label: str) -> str:
    if not isinstance(value, str) or SHA.fullmatch(value) is None:
        raise CandidateError(f"{label} must be a full lowercase commit SHA")
    return value


def validate_candidate(inputs: dict[str, str], repo: str, workflow_ref: str,
                       workflow_sha: str, pr: dict[str, Any], branch_heads: dict[str, str],
                       merge_commit: dict[str, Any]) -> str:
    """Return the immutable merge SHA only when all live identities and trees agree."""
    number = inputs.get("promotion_pr", "")
    if not re.fullmatch(r"[1-9][0-9]*", number):
        raise CandidateError("promotion PR number is invalid")
    head = _sha(inputs.get("promotion_head"), "promotion head")
    base = _sha(inputs.get("promotion_base"), "promotion base")
    tree = _sha(inputs.get("promotion_tree"), "promotion tree")
    requested_merge_sha = _sha(inputs.get("promotion_merge_sha"), "promotion merge SHA")
    _sha(workflow_sha, "workflow SHA")
    if workflow_ref != "refs/heads/main" or workflow_sha != base:
        raise CandidateError("trusted CI workflow must run from the exact main base")
    if (pr.get("state") != "open" or pr.get("draft") is not False or
            pr.get("head", {}).get("repo", {}).get("full_name") != repo or
            pr.get("base", {}).get("repo", {}).get("full_name") != repo or
            pr.get("head", {}).get("ref") != "experimental" or
            pr.get("base", {}).get("ref") != "main" or
            pr.get("head", {}).get("sha") != head or pr.get("base", {}).get("sha") != base):
        raise CandidateError("live promotion PR identity or base changed")
    if branch_heads.get("experimental") != head or branch_heads.get("main") != base:
        raise CandidateError("a promotion branch advanced after dispatch")
    merge_sha = _sha(pr.get("merge_commit_sha"), "synthetic merge commit")
    if (merge_sha != requested_merge_sha or merge_commit.get("sha") != merge_sha or
            merge_commit.get("tree", {}).get("sha") != tree):
        raise CandidateError("synthetic merge commit or tree changed")
    return merge_sha


def _api(endpoint: str) -> dict[str, Any]:
    result = subprocess.run(
        ["gh", "api", f"repos/{os.environ['REPO']}/{endpoint}"],
        capture_output=True, check=True, timeout=15,
    )
    return json.loads(result.stdout)


def main() -> None:
    inputs = {name: os.environ.get(name.upper(), "") for name in (
        "promotion_pr", "promotion_head", "promotion_base", "promotion_tree", "promotion_merge_sha")}
    if not re.fullmatch(r"[1-9][0-9]*", inputs["promotion_pr"]):
        raise CandidateError("promotion PR number is invalid")
    for field in ("promotion_head", "promotion_base", "promotion_tree", "promotion_merge_sha"):
        _sha(inputs[field], field.replace("_", " "))
    repo = os.environ["REPO"]
    pr = _api(f"pulls/{inputs['promotion_pr']}")
    branches = {name: _api(f"branches/{name}")["commit"]["sha"] for name in ("experimental", "main")}
    merge_sha = pr.get("merge_commit_sha", "")
    _sha(merge_sha, "synthetic merge commit")
    merge = _api(f"git/commits/{merge_sha}")
    candidate = validate_candidate(inputs, repo, os.environ["PROMOTION_WORKFLOW_REF"],
                                   os.environ["PROMOTION_WORKFLOW_SHA"], pr, branches, merge)
    with open(os.environ["GITHUB_OUTPUT"], "a", encoding="utf-8") as output:
        output.write(f"valid=true\nmerge_sha={candidate}\n")


if __name__ == "__main__":
    try:
        main()
    except (CandidateError, KeyError, OSError, subprocess.SubprocessError, ValueError) as error:
        print(f"promotion validation failed: {error}", file=__import__("sys").stderr)
        raise SystemExit(1)
