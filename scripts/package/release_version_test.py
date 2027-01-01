"""Check the release helper and the Bash entry point without building packages."""

import os
import shutil
import subprocess
import tomllib
import unittest
from pathlib import Path

from release_version import experimental_tag

ROOT = Path(__file__).resolve().parents[2]


def _metadata(
    ref_type: str, name: str, sha: str = ""
) -> subprocess.CompletedProcess[str]:
    env = dict(
        os.environ, REF_TYPE=ref_type, REF_NAME=name, SHA=sha,
        PROJECT="", PROFILE="", GITHUB_OUTPUT="",
    )
    return subprocess.run(
        [shutil.which("bash") or "bash", "scripts/package/release-meta.sh"],
        cwd=ROOT, env=env, capture_output=True, text=True, timeout=15,
    )


class ReleaseVersionTests(unittest.TestCase):
    """Exercise version selection at the same boundary used by Release Prepare."""

    def test_numeric_increments(self) -> None:
        for version, increment, expected in (
            ("0.13.0-experimental", "patch", "v0.13.1-experimental"),
            ("0.13.1-experimental", "minor", "v0.14.0-experimental"),
            ("12.99.99-experimental", "patch", "v12.99.100-experimental"),
            ("12.99.99-experimental", "minor", "v12.100.0-experimental"),
        ):
            with self.subTest(version=version, increment=increment):
                self.assertEqual(experimental_tag(version, increment), expected)
                self.assertEqual(experimental_tag(expected[1:]), expected)

    def test_invalid_workspace_versions(self) -> None:
        for version in (
            "0.13.0-experimental.1", "0.13-experimental.1",
            "0.13.0.1-experimental", "0.13.01-experimental", "0.13.1-beta",
        ):
            with self.subTest(version=version), self.assertRaises(ValueError):
                experimental_tag(version, "patch")

    def test_invalid_tags(self) -> None:
        for tag in (
            "v0.13.0-experimental.1", "v0.13.0.1-experimental",
            "v0.13.0-experimental1", "v0.13.1-experimental-1", "v0.13-experimental.1",
            "v0.13.01-experimental", "0.13.1-experimental",
            "v0.13.1-Experimental", "v0.13.1.experimental",
            "v0.0.0-experimental", "v1.0/unsafe",
        ):
            with self.subTest(tag=tag):
                result = _metadata("tag", tag)
                self.assertNotEqual(result.returncode, 0)
                self.assertNotIn("version=", result.stdout)
                reason = "file name" if "/" in tag else "experimental"
                self.assertIn(reason, result.stderr)

    def test_release_and_dev_names(self) -> None:
        with (ROOT / "Cargo.toml").open("rb") as manifest:
            version = tomllib.load(manifest)["workspace"]["package"]["version"]
        for kind, name, expected in (
            ("tag", f"v{version}", version),
            ("tag", "v2.10.0", "2.10.0"),
            ("tag", "v2.10.0-beta.2", "2.10.0-beta.2"),
            ("branch", "v0.13.0-experimental.1", "dev-abcdef0"),
        ):
            with self.subTest(ref=name):
                result = _metadata(kind, name, "abcdef0123456789")
                self.assertEqual(result.returncode, 0, result.stderr)
                self.assertIn(f"version={expected}", result.stdout.splitlines())
        missing_sha = _metadata("branch", "main")
        self.assertNotEqual(missing_sha.returncode, 0)
        self.assertIn("SHA is required", missing_sha.stderr)


if __name__ == "__main__":
    unittest.main()
