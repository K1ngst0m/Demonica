#!/usr/bin/env python3
"""Package the host executable, launcher manifest, documentation and license notices."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import tarfile
import tempfile
import tomllib
import zipfile

ROOT = Path(__file__).resolve().parents[1]
VERSION = tomllib.loads((ROOT / "Cargo.toml").read_text())["package"]["version"]


def notices(tree, target):
    cargo = json.loads(subprocess.check_output([
        "cargo", "metadata", "--locked", "--format-version", "1",
        "--filter-platform", target, "--features", "bundled-sdl"
    ], cwd=ROOT))
    with (tree / "NOTICES.txt").open("w", encoding="utf-8") as out:
        print((ROOT / "engine/vendor/zakuro-gpu/shaders/NOTICES.txt").read_text(), file=out)
        print((ROOT / "engine/vendor/LICENSE-menu-font").read_text(), file=out)
        for pkg in sorted(cargo["packages"], key=lambda p: (p["name"], p["version"])):
            if not pkg["source"]:
                continue
            print(pkg["name"], pkg["version"], pkg["license"] or "", file=out)
            if pkg["source"].startswith("registry+"):
                print(f"https://crates.io/api/v1/crates/{pkg['name']}/{pkg['version']}/download", file=out)
            home = Path(pkg["manifest_path"]).parent
            for file in sorted(home.iterdir()):
                if file.is_file() and file.name.upper().startswith(("LICENSE", "LICENCE", "COPYING", "NOTICE")):
                    print(file.name, file.read_text(errors="replace"), file=out)
            if pkg["name"] == "sdl3-src":
                print((home / "SDL/LICENSE.txt").read_text(), file=out)


def checksum(path):
    with path.open("rb") as stream:
        sha = hashlib.file_digest(stream, "sha256").hexdigest()
    line = f"{sha}  {path.name}\n"
    path.with_suffix(path.suffix + ".sha256").write_text(line)
    print(line, end="")


def manifest(tree, program):
    # The catalog may read only one asset. Every copy must also launch the
    # other platforms, including the unpacked AppImage and the tar fallback.
    source = ROOT / "recomplauncher.json"
    data = json.loads(source.read_bytes())
    for step in ("start", "prepare"):
        if program not in data[step]["program"]:
            raise ValueError(f"{step}.program must include {program}")
    shutil.copyfile(source, tree / source.name)


def archive_member(info):
    info.uid = info.gid = 0
    info.uname = info.gname = ""
    return info


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("platform", choices=("linux", "windows"))
    p.add_argument("binary", type=Path)
    p.add_argument("--appimage", action="store_true")
    p.add_argument("--out", type=Path, default=ROOT / "dist")
    args = p.parse_args()
    win = args.platform == "windows"
    if win and args.appimage:
        p.error("AppImage requires the Linux build")
    with args.binary.open("rb") as f:
        if not f.read(6).startswith(b"MZ" if win else b"\x7fELF\x02\x01"):
            p.error("Unexpected executable format")
    target = "x86_64-pc-windows-gnu" if win else "x86_64-unknown-linux-gnu"
    stem = f"Demonica-{VERSION}-{'Windows' if win else 'Linux'}-x64"
    out = args.out.resolve()
    out.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=out) as tmp:
        tree = Path(tmp) / stem
        tree.mkdir()
        exe = tree / ("demonica.exe" if win else "demonica")
        shutil.copy2(args.binary, exe)
        exe.chmod(0o755)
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
        notices(tree, target)
        manifest(tree, exe.name)
        if not win:
            for icon in ("demonica.svg", "demonica.png"):
                shutil.copyfile(ROOT / "scripts" / icon, tree / icon)
        if win:
            bundle = out / (stem + ".zip")
            with zipfile.ZipFile(bundle, "w", compression=zipfile.ZIP_DEFLATED) as z:
                for child in sorted(tree.rglob("*")):
                    if child.is_file():
                        z.write(child, child.relative_to(tree))
        else:
            bundle = out / (stem + ".tar.gz")
            with tarfile.open(bundle, "w:gz") as tar:
                tar.add(tree, arcname=stem, filter=archive_member)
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
