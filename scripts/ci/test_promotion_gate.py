"""Fixtures for missing, failed, skipped and successful promotion suite gates."""

import unittest
from unittest.mock import patch

from promotion_gate import REQUIRED, validate_needs


def passed():
    return {name: {"result": "success"} for name in REQUIRED}


class PromotionGateTests(unittest.TestCase):
    def test_all_enabled_suite_jobs_must_succeed(self):
        self.assertEqual(validate_needs(passed()), [])

    def test_missing_failed_and_skipped_jobs_fail_closed(self):
        for outcome in ("failure", "skipped", "cancelled"):
            with self.subTest(outcome=outcome):
                needs = passed()
                needs["macos-tests"]["result"] = outcome
                self.assertEqual(validate_needs(needs), [f"macos-tests: {outcome}"])
        needs = passed()
        del needs["appimage"]
        self.assertEqual(validate_needs(needs), ["appimage: missing"])

    def test_proof_also_requires_the_promotion_gate(self):
        with patch.dict("os.environ", {"INCLUDE_PROMOTION_GATE": "true"}):
            needs = passed()
            self.assertEqual(validate_needs(needs), ["promotion-gate: missing"])
            needs["promotion-gate"] = {"result": "success"}
            self.assertEqual(validate_needs(needs), [])
            needs["promotion-gate"] = {"result": "skipped"}
            self.assertEqual(validate_needs(needs), ["promotion-gate: skipped"])


if __name__ == "__main__":
    unittest.main()
