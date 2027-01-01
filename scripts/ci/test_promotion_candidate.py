"""Fixtures for promotion event and immutable candidate validation."""

import unittest

from promotion_candidate import CandidateError, validate_candidate

REPO = "Densetsu152637/Farwake-Engine"
HEAD = "1" * 40
BASE = "2" * 40
MERGE = "3" * 40
TREE = "4" * 40


def fixture():
    pr = {
        "number": 42, "state": "open", "draft": False, "merge_commit_sha": MERGE,
        "head": {"ref": "experimental", "sha": HEAD, "repo": {"full_name": REPO}},
        "base": {"ref": "main", "sha": BASE, "repo": {"full_name": REPO}},
    }
    inputs = {"promotion_pr": "42", "promotion_head": HEAD,
              "promotion_base": BASE, "promotion_tree": TREE, "promotion_merge_sha": MERGE}
    branches = {"experimental": HEAD, "main": BASE}
    commit = {"sha": MERGE, "tree": {"sha": TREE}}
    return inputs, pr, branches, commit


class PromotionCandidateTests(unittest.TestCase):
    def test_exact_live_candidate_returns_immutable_merge_sha(self):
        inputs, pr, branches, commit = fixture()
        self.assertEqual(validate_candidate(inputs, REPO, "refs/heads/main",
                                            BASE, pr, branches, commit), MERGE)

    def test_wrong_dispatch_identity_or_branch_tips_fails_closed(self):
        inputs, pr, branches, commit = fixture()
        for bad_ref, bad_sha in (("refs/heads/experimental", HEAD), ("refs/heads/main", HEAD)):
            with self.subTest(ref=bad_ref, sha=bad_sha), self.assertRaises(CandidateError):
                validate_candidate(inputs, REPO, bad_ref, bad_sha, pr, branches, commit)
        for branch, value in (("experimental", BASE), ("main", HEAD)):
            stale = {**branches, branch: value}
            with self.subTest(branch=branch), self.assertRaises(CandidateError):
                validate_candidate(inputs, REPO, "refs/heads/main", BASE, pr, stale, commit)

    def test_pr_identity_base_draft_and_candidate_tree_are_bound(self):
        inputs, pr, branches, commit = fixture()
        mutations = (
            {"head": {**pr["head"], "repo": {"full_name": "fork/engine"}}},
            {"base": {**pr["base"], "sha": HEAD}},
            {"draft": True},
            {"head": {**pr["head"], "sha": BASE}},
        )
        for patch in mutations:
            with self.subTest(patch=patch), self.assertRaises(CandidateError):
                validate_candidate(inputs, REPO, "refs/heads/main", BASE,
                                   {**pr, **patch}, branches, commit)
        with self.assertRaises(CandidateError):
            validate_candidate({**inputs, "promotion_tree": BASE}, REPO,
                               "refs/heads/main", BASE, pr, branches, commit)
        with self.assertRaises(CandidateError):
            validate_candidate({**inputs, "promotion_merge_sha": TREE}, REPO,
                               "refs/heads/main", BASE, pr, branches, commit)
        changed_merge = {**pr, "merge_commit_sha": TREE}
        changed_merge_commit = {"sha": TREE, "tree": {"sha": TREE}}
        with self.assertRaises(CandidateError):
            validate_candidate(inputs, REPO, "refs/heads/main", BASE,
                               changed_merge, branches, changed_merge_commit)


if __name__ == "__main__":
    unittest.main()
