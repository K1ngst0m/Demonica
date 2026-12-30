#!/usr/bin/env python3
"""Package the host executable, launcher manifest, documentation and license notices."""
import argparse
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import tomllib
import zipfile

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "engine/scripts"))
import linux_package
from package_common import notices, checksum

VERSION = tomllib.loads((ROOT / "Cargo.toml").read_text())["package"]["version"]


def manifest(tree, program):
    # The catalog may read only one asset. Every copy must also launch the
    # other platforms, including the unpacked AppImage and the tar fallback.
    source = ROOT / "recomplauncher.json"
    data = json.loads(source.read_bytes())
    for step in ("start", "prepare"):
        if program not in data[step]["program"]:
            raise ValueError(f"{step}.program must include {program}")
    shutil.copyfile(source, tree / source.name)


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("platform", choices=("linux", "windows"))
    p.add_argument("binary", type=Path)
    p.add_argument("--arm64", action="store_true", help="Package an ARM64 Linux binary")
    p.add_argument("--appimage", action="store_true")
    p.add_argument("--out", type=Path, default=ROOT / "dist")
    args = p.parse_args()
    win = args.platform == "windows"
    if win and args.appimage:
        p.error("AppImage requires the Linux build")
    linux = linux_package.target(p, args)
    if win:
        with args.binary.open("rb") as f:
            if f.read(2) != b"MZ":
                p.error("Unexpected executable format")
    target, suffix = linux or ("x86_64-pc-windows-gnu", "Windows-x64")
    stem = f"Demonica-{VERSION}-{suffix}"
    out = args.out.resolve()
    out.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=out) as tmp:
        tree = Path(tmp) / stem
        tree.mkdir()
        exe = tree / ("demonica.exe" if win else "demonica")
        shutil.copy2(args.binary, exe)
        exe.chmod(0o755)
        if args.arm64:
            linux_package.strip_debug(exe, True)
        # Omit source build steps and the repository's screenshot gallery.
        readme = (ROOT / "README.md").read_text(encoding="utf-8")
        intro, play = readme.split("## Play", 1)
        player = intro.partition("\n|")[0] + "## Play" + play.partition("## Build on Linux")[0]
        # Ship the editable source and a ready-to-install example in the same tree.
        sample = Path("examples/load-prompt/mod.toml")
        source = tree / sample
        source.parent.mkdir(parents=True)
        shutil.copyfile(ROOT / sample, source)
        source.chmod(0o644)
        archive = tree / "examples/load-prompt.zip"
        # Package identity is a digest. Keep timestamps independent of build time.
        entry = zipfile.ZipInfo("mod.toml")
        entry.create_system = 3
        entry.external_attr = 0o100644 << 16
        with zipfile.ZipFile(archive, "w") as z:
            z.writestr(entry, source.read_bytes())
        archive.chmod(0o644)
        (tree / "README.md").write_text(player.rstrip() + "\n", encoding="utf-8")
        for doc in ("LICENSE", "CLASSIC.md", "assets/OFL.txt", "engine/vendor/LICENSE-zakuro",
                    "engine/vendor/LICENSE-uprising"):
            shutil.copyfile(ROOT / doc, tree / Path(doc).name)
        if win:
            shutil.copyfile(ROOT / "engine/vendor/LICENSE-winpthreads", tree / "LICENSE-winpthreads")
        sdk = ROOT / "vendor/recomp-achievements"
        notices(ROOT, tree, target, tuple(item for path in (".", "third_party/cjson", "third_party/rcheevos") for item in (f"Recomp Achievements {path}", (sdk / path / "LICENSE").read_text(encoding="utf-8"))))
        manifest(tree, exe.name)
        if not win:
            helper = tree / "ra-login.sh"
            shutil.copyfile(ROOT / "scripts/ra-login.sh", helper)
            helper.chmod(0o755)
            for icon in ("demonica.svg", "demonica.png"):
                shutil.copyfile(ROOT / "scripts" / icon, tree / icon)
        if win:
            bundle = out / (stem + ".zip")
            with zipfile.ZipFile(bundle, "w", compression=zipfile.ZIP_DEFLATED) as z:
                for child in sorted(tree.rglob("*")):
                    if child.is_file():
                        z.write(child, child.relative_to(tree))
        else:
            bundle = linux_package.archive(out, tree)
        checksum(bundle)
        if args.appimage:
            image = out / "Demonica-x86_64.AppImage"
            manifest(tree, image.name)
            (tree / "AppRun").symlink_to(exe.name)
            (tree / ".DirIcon").symlink_to("demonica.png")
            (tree / "demonica.desktop").write_text(
                "[Desktop Entry]\nType=Application\nName=Demonica\nExec=demonica\n"
                "Icon=demonica\nCategories=Game;RolePlaying;\nTerminal=false\n")
            subprocess.run(["appimagetool", "--no-appstream", tree, image],
                           check=True, env=dict(os.environ, ARCH="x86_64"))
            checksum(image)


if __name__ == "__main__":
    main()
