from __future__ import annotations

import platform
import re
import sys
from pathlib import Path

from setuptools import find_packages, setup
from setuptools.command.build_py import build_py
from wheel.bdist_wheel import bdist_wheel


ROOT = Path(__file__).resolve().parent
NATIVE_CLI = ROOT / "target" / "release" / "audinium.exe"
README = ROOT / "python" / "README.md"
FONT_LICENSES = {
    "Geist-OFL-1.1.txt": (
        ROOT / "node_modules" / "@fontsource-variable" / "geist" / "LICENSE"
    ),
    "JetBrains-Mono-OFL-1.1.txt": (
        ROOT / "node_modules" / "@fontsource" / "jetbrains-mono" / "LICENSE"
    ),
}


def project_version() -> str:
    cargo_manifest = (ROOT / "Cargo.toml").read_text(encoding="utf-8")
    match = re.search(r'(?m)^version\s*=\s*"([^"]+)"\s*$', cargo_manifest)
    if match is None:
        raise RuntimeError("Could not read the package version from Cargo.toml")
    return match.group(1)


class BundledCliBuildPy(build_py):
    def run(self) -> None:
        super().run()
        if not NATIVE_CLI.is_file():
            raise RuntimeError(
                "The native CLI executable is missing. Build it first with "
                "`npm run build` and `cargo build --locked --release --bin audinium`."
            )
        destination = Path(self.build_lib) / "audinium_cli" / "_vendor" / "audinium.exe"
        destination.parent.mkdir(parents=True, exist_ok=True)
        self.copy_file(str(NATIVE_CLI), str(destination))
        license_dir = Path(self.build_lib) / "audinium_cli" / "_licenses"
        license_dir.mkdir(parents=True, exist_ok=True)
        for filename, source in FONT_LICENSES.items():
            if not source.is_file():
                raise RuntimeError(
                    "Font license file is missing; install frontend dependencies with `npm ci`."
                )
            self.copy_file(str(source), str(license_dir / filename))

    def get_outputs(self, include_bytecode: int = 1) -> list[str]:
        outputs = super().get_outputs(include_bytecode)
        package_dir = Path(self.build_lib) / "audinium_cli"
        bundled_files = [
            package_dir / "_vendor" / "audinium.exe",
            *(package_dir / "_licenses" / filename for filename in FONT_LICENSES),
        ]
        for path in bundled_files:
            output = str(path)
            if output not in outputs:
                outputs.append(output)
        return outputs


class WindowsAmd64Wheel(bdist_wheel):
    def finalize_options(self) -> None:
        super().finalize_options()
        if sys.platform != "win32" or platform.machine().lower() not in {
            "amd64",
            "x86_64",
        }:
            raise RuntimeError("Audinium CLI wheels can only be built on Windows x64")
        self.root_is_pure = False
        self.plat_name = "win_amd64"

    def get_tag(self) -> tuple[str, str, str]:
        return "py3", "none", "win_amd64"


setup(
    name="audinium",
    version=project_version(),
    description="Per-app Windows audio routing CLI",
    long_description=README.read_text(encoding="utf-8"),
    long_description_content_type="text/markdown",
    license="MIT",
    license_files=["LICENSE", "THIRD_PARTY.md"],
    packages=find_packages(where="python"),
    package_dir={"": "python"},
    package_data={
        "audinium_cli": ["_vendor/audinium.exe", "_licenses/*.txt"],
    },
    include_package_data=True,
    python_requires=">=3.9",
    platforms=["Windows x86-64"],
    classifiers=[
        "Operating System :: Microsoft :: Windows",
        "Programming Language :: Python :: 3",
        "Programming Language :: Python :: 3 :: Only",
    ],
    entry_points={"console_scripts": ["audinium=audinium_cli:main"]},
    cmdclass={"build_py": BundledCliBuildPy, "bdist_wheel": WindowsAmd64Wheel},
    zip_safe=False,
)
