"""Checks of the pure parts of the macOS packaging; run on any system:

    python3 -I -m unittest discover -s packaging/macos
"""

import plistlib
import re
import unittest
from pathlib import Path

import info_plist

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent.parent


def normalise(line):
    """A line of the instruction as plain text: no Markdown emphasis, code ticks or list bullets."""
    return line.replace("`", "").replace("**", "").strip()


def instruction_blocks():
    """(russian lines, english lines) of how-to-open.txt, without the headings."""
    text = (HERE / "how-to-open.txt").read_text(encoding="utf-8")
    ru, en = text.split("\nHow to open PuLinTo\n")
    ru = ru.split("\n", 1)[1]
    lines = lambda block: [line for line in block.splitlines() if line.strip()]
    return lines(ru), lines(en)


class DeploymentTargets(unittest.TestCase):
    def test_intel_slice_targets_10_15_and_arm_slice_11_0(self):
        script = (HERE / "make-dmg.sh").read_text(encoding="utf-8")
        self.assertIn("x86_64-apple-darwin) export MACOSX_DEPLOYMENT_TARGET=10.15 ;;", script)
        self.assertIn("aarch64-apple-darwin) export MACOSX_DEPLOYMENT_TARGET=11.0 ;;", script)
        self.assertNotIn("MACOSX_DEPLOYMENT_TARGET=13", script)


class InfoPlist(unittest.TestCase):
    def test_keys_the_task_requires(self):
        info = plistlib.loads(info_plist.build("1.0.1"))
        self.assertEqual(info["CFBundleExecutable"], "pulintod")
        self.assertEqual(info["CFBundleIdentifier"], "ru.pulinto.app")
        self.assertEqual(info["CFBundleShortVersionString"], "1.0.1")
        self.assertEqual(info["CFBundleLocalizations"], ["en", "ru", "it"])
        self.assertEqual(info["LSMinimumSystemVersion"], "10.15")
        self.assertIs(info["LSUIElement"], True)

    def test_prerelease_suffix_stays_out_of_the_build_number(self):
        info = plistlib.loads(info_plist.build("1.1.0-rc1"))
        self.assertEqual(info["CFBundleShortVersionString"], "1.1.0-rc1")
        self.assertEqual(info["CFBundleVersion"], "1.1.0")

    def test_bad_version_is_refused(self):
        with self.assertRaises(ValueError):
            info_plist.build("v1")

    def test_version_matches_the_workspace(self):
        cargo = (ROOT / "Cargo.toml").read_text(encoding="utf-8")
        version = re.search(r'^version\s*=\s*"([^"]+)"', cargo, re.M).group(1)
        self.assertEqual(plistlib.loads(info_plist.build(version))["CFBundleShortVersionString"], version)


class Instruction(unittest.TestCase):
    """The Gatekeeper text is the same in the DMG file, both READMEs and docs/MACOS.md."""

    def lines_of(self, relative):
        text = (ROOT / relative).read_text(encoding="utf-8")
        return {normalise(line) for line in text.splitlines()}

    def test_the_text_covers_what_the_task_requires(self):
        ru, en = instruction_blocks()
        for needed in ("правой кнопкой", "Всё равно открыть", "xattr -dr com.apple.quarantine /Applications/PuLinTo.app",
                       "Универсальный доступ", "Мониторинг ввода", "заново", "ru.pulinto.agent.plist"):
            self.assertTrue(any(needed in line for line in ru), needed)
        for needed in ("right-click", "Open Anyway", "xattr -dr com.apple.quarantine /Applications/PuLinTo.app",
                       "Accessibility", "Input Monitoring", "again after every update", "ru.pulinto.agent.plist"):
            self.assertTrue(any(needed in line for line in en), needed)

    def test_a_missing_open_button_has_a_retry_step(self):
        """Catalina 10.15.7: the first right-click -> Open shows a window without Open; the second one has it."""
        ru, en = instruction_blocks()
        ru_step = next(line for line in ru if line.startswith("2."))
        en_step = next(line for line in en if line.startswith("2."))
        for needed in ("не будет кнопки «Открыть»", "«OK»", "ещё раз щёлкните правой кнопкой", "can't be opened because Apple cannot check it"):
            self.assertIn(needed, ru_step)
        for needed in ("no Open button", "click OK", "once more", "can't be opened because Apple cannot check it"):
            self.assertIn(needed, en_step)

    def test_every_line_is_in_the_readmes_and_the_manual(self):
        ru, en = instruction_blocks()
        targets = {
            "README.md": ru, "README_EN.md": en,
            "docs/MACOS.md": ru + en,
        }
        for relative, expected in targets.items():
            present = self.lines_of(relative)
            for line in expected:
                self.assertTrue(normalise(line) in present, f"{relative} lacks: {line[:60]}")


if __name__ == "__main__":
    unittest.main()
