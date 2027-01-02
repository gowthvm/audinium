import io
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import patch

import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from audinium_cli import cli


class CliLauncherTests(unittest.TestCase):
    def test_no_arguments_shows_native_help(self):
        with patch.object(cli, "NATIVE_CLI", Path("audinium.exe")):
            with patch.object(
                cli.subprocess, "run", return_value=SimpleNamespace(returncode=0)
            ) as run:
                self.assertEqual(cli.main([]), 0)

        self.assertEqual(run.call_args.args[0], ["audinium.exe", "--help"])

    def test_forwards_arguments_and_exit_code(self):
        arguments = ["--json", "list", "all"]
        with patch.object(cli, "NATIVE_CLI", Path("audinium.exe")):
            with patch.object(
                cli.subprocess, "run", return_value=SimpleNamespace(returncode=2)
            ) as run:
                self.assertEqual(cli.main(arguments), 2)

        self.assertEqual(run.call_args.args[0], ["audinium.exe", *arguments])
        self.assertFalse(run.call_args.kwargs["check"])
        self.assertIs(run.call_args.kwargs["stdin"], cli.sys.stdin)
        self.assertIs(run.call_args.kwargs["stdout"], cli.sys.stdout)
        self.assertIs(run.call_args.kwargs["stderr"], cli.sys.stderr)

    def test_native_launch_errors_are_reported(self):
        error_output = io.StringIO()
        with patch.object(cli, "NATIVE_CLI", Path("missing.exe")):
            with patch.object(
                cli.subprocess, "run", side_effect=OSError("executable missing")
            ):
                with patch.object(cli.sys, "stderr", error_output):
                    self.assertEqual(cli.main(["--help"]), 1)

        self.assertIn("could not start the native CLI", error_output.getvalue())


if __name__ == "__main__":
    unittest.main()
