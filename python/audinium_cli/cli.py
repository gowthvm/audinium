from __future__ import annotations

import subprocess
import sys
from pathlib import Path
from typing import Optional, Sequence


NATIVE_CLI = Path(__file__).resolve().parent / "_vendor" / "audinium.exe"


def main(argv: Optional[Sequence[str]] = None) -> int:
    arguments = list(sys.argv[1:] if argv is None else argv)
    if not arguments:
        arguments = ["--help"]

    try:
        return subprocess.run(
            [str(NATIVE_CLI), *arguments],
            stdin=sys.stdin,
            stdout=sys.stdout,
            stderr=sys.stderr,
            check=False,
        ).returncode
    except OSError as error:
        print(f"audinium: could not start the native CLI: {error}", file=sys.stderr)
        return 1
