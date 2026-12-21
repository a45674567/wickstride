"""Build the pinned, process-isolated Pine compatibility worker and Rust desktop."""
import os
import json
from pathlib import Path
import shutil
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]
REV = "2bb318aa6524b493ceb73a2e2505ec37a30a805b"
EXT = ".exe" if os.name == "nt" else ""
PROFILE = "debug" if "--debug" in sys.argv else "release"
BIN = ROOT / "target" / PROFILE


def run(*args, cwd=ROOT):
    subprocess.run(args, cwd=cwd, check=True)


def worker():
    ref = ROOT / "target" / "openbar"
    if not ref.exists():
        run("git", "init", ref)
    if subprocess.run(["git", "cat-file", "-e", REV], cwd=ref, stderr=subprocess.DEVNULL).returncode:
        run("git", "fetch", "--depth=1", "https://github.com/margbug01/OpenBar.git", REV, cwd=ref)
    run("git", "checkout", REV, "--", "work/pine", "work/lang", cwd=ref)
    build = ROOT / "target" / "pine-build"
    shutil.copytree(ROOT / "tools/pine", build, dirs_exist_ok=True)
    for pkg in ["lang", "pine"]:
        shutil.copytree(ref / "work" / pkg, build / pkg, dirs_exist_ok=True,
                        ignore=shutil.ignore_patterns("*_test.go"))
    BIN.mkdir(parents=True, exist_ok=True)
    run("go", "build", "-trimpath", "-ldflags=-s -w", "-o", BIN / ("wick-pine" + EXT), ".", cwd=build)


if __name__ == "__main__":
    worker()
    if "--worker" not in sys.argv:
        flags = [] if PROFILE == "debug" else ["--release"]
        run("cargo", "test", "--locked", "--workspace", *flags)
        run("cargo", "build", "--locked", *flags)
        run(BIN / ("wickstride" + EXT), "--verify")
        dest = ROOT / "dist"
        dest.mkdir(exist_ok=True)
        for name in ["wickstride", "wick-pine"]:
            shutil.copy2(BIN / (name + EXT), dest)
        for name in ["LICENSE", "README.md", "THIRD_PARTY.md"]:
            shutil.copy2(ROOT / name, dest)
        shutil.copy2(ROOT / "indicators/LICENSE", dest / "OpenBar-LICENSE")
        shutil.copy2(ROOT / "assets/OFL.txt", dest)
        go_root = subprocess.check_output(["go", "env", "GOROOT"], text=True).strip()
        shutil.copy2(Path(go_root) / "LICENSE", dest / "Go-LICENSE")
        meta = json.loads(subprocess.check_output(["cargo", "metadata", "--locked", "--format-version", "1"], cwd=ROOT))
        with (dest / "DEPENDENCIES.txt").open("w", encoding="utf8") as f:
            for pkg in meta["packages"]:
                print(pkg["name"], pkg["version"], pkg["license"], pkg["repository"], file=f)
        with (dest / "DEPENDENCY-LICENSES.txt").open("w", encoding="utf8") as f:
            for pkg in meta["packages"]:
                folder = Path(pkg["manifest_path"]).parent
                for item in sorted(folder.iterdir()):
                    if item.is_file() and item.name.upper().startswith(("LICENSE", "COPYING", "NOTICE")):
                        print(pkg["name"], pkg["version"], item.name, file=f)
                        print(item.read_text(encoding="utf8", errors="replace"), file=f)
        if sys.platform == "darwin":
            import plistlib
            contents = dest / "Wickstride.app/Contents"
            mac = contents / "MacOS"
            mac.mkdir(parents=True, exist_ok=True)
            for name in ["wickstride", "wick-pine"]:
                (dest / name).replace(mac / name)
            with (contents / "Info.plist").open("wb") as f:
                plistlib.dump(dict(CFBundleName="Wickstride", CFBundleExecutable="wickstride",
                                   CFBundleIdentifier="org.wickstride.desktop",
                                   CFBundlePackageType="APPL", CFBundleVersion="1",
                                   CFBundleShortVersionString="0.1.0", NSHighResolutionCapable=True), f)
            run("codesign", "--force", "--deep", "--sign", "-", contents.parent)
        for file in dest.rglob("*"):
            if file.is_file():
                file.chmod(0o755 if file.stem in ("wickstride", "wick-pine") else 0o644)
