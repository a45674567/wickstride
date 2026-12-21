"""Build, verify and package the standalone Rust desktop."""
import json
from pathlib import Path
import shutil
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]
EXT = ".exe" if sys.platform == "win32" else ""
PROFILE = "debug" if "--debug" in sys.argv else "release"
BIN = ROOT / "target" / PROFILE


def run(*args, cwd=ROOT):
    subprocess.run(args, cwd=cwd, check=True)


if __name__ == "__main__":
    flags = [] if PROFILE == "debug" else ["--release"]
    run("cargo", "test", "--locked", "--workspace", *flags)
    run("cargo", "build", "--locked", *flags)
    run(BIN / ("wickstride" + EXT), "--verify")
    dest = ROOT / "dist" / "desktop"
    dest.mkdir(parents=True, exist_ok=True)
    shutil.copy2(BIN / ("wickstride" + EXT), dest)
    for name in ["LICENSE", "README.md", "THIRD_PARTY.md"]:
        shutil.copy2(ROOT / name, dest)
    shutil.copy2(ROOT / "indicators/LICENSE", dest / "OpenBar-LICENSE")
    shutil.copy2(ROOT / "assets/OFL.txt", dest)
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
        (dest / "wickstride").replace(mac / "wickstride")
        with (contents / "Info.plist").open("wb") as f:
            plistlib.dump(dict(CFBundleName="Wickstride", CFBundleExecutable="wickstride",
                               CFBundleIdentifier="org.wickstride.desktop",
                               CFBundlePackageType="APPL", CFBundleVersion="4",
                               CFBundleShortVersionString="0.1.0", NSHighResolutionCapable=True), f)
        run("codesign", "--force", "--deep", "--sign", "-", contents.parent)
    for file in dest.rglob("*"):
        if file.is_file():
            file.chmod(0o755 if file.stem == "wickstride" else 0o644)
