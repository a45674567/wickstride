"""Check the Desktop workflow's artifacts and package them without executing them."""
import hashlib
import json
from pathlib import Path
import re
import subprocess
import sys
import tempfile
import zipfile


def api(route):
    return json.loads(subprocess.check_output(["gh", "api", "repos/{owner}/{repo}/" + route]))


def package(src, target, out):
    mac = target == "macos-arm64"
    folder = "Wickstride.app/Contents/MacOS/" if mac else ""
    ext = ".exe" if target == "windows-x64" else ""
    commands = {folder + "wickstride" + ext}
    if mac:
        commands.add(folder+"WickstrideNative")
    elif ext:
        commands.add("Wickstride.Native.exe")
    required = commands | {"LICENSE", "OpenBar-LICENSE", "README.md",
                           "THIRD_PARTY.md", "DEPENDENCY-LICENSES.txt", "DEPENDENCIES.txt", "OFL.txt"}
    if ext:
        required.update({"DOTNET-LICENSE.txt","DOTNET-NOTICES.txt"})
    if mac:
        required.update(["Wickstride.app/Contents/Info.plist",
                         "Wickstride.app/Contents/_CodeSignature/CodeResources"])
    with zipfile.ZipFile(src) as source, zipfile.ZipFile(out, "x") as archive:
        names = sorted(f.filename for f in source.infolist() if not f.is_dir())
        if set(names) != required or len(names) != len(required):
            raise ValueError(f"Unexpected files in {target} archive: {names}")
        for name in names:
            data = source.read(name)
            if not data:
                raise ValueError(f"Empty file: {name}")
            entry = zipfile.ZipInfo("Wickstride/" + name)
            entry.external_attr = (0o100755 if name in commands else 0o100644) << 16
            archive.writestr(entry, data, compress_type=zipfile.ZIP_DEFLATED, compresslevel=7)
    with zipfile.ZipFile(out) as archive:
        if archive.testzip():
            raise ValueError(f"Corrupt archive: {out}")
    return hashlib.sha256(out.read_bytes()).hexdigest() + "  " + out.name + "\n"


def prepare(build, tag):
    if not re.fullmatch(r"[0-9]+", build) or not re.fullmatch(r"v[0-9][0-9a-zA-Z.-]*", tag):
        raise ValueError("Invalid run ID or tag")
    run = api("actions/runs/" + build)
    draft, = [r for r in api("releases?per_page=100") if r["tag_name"] == tag and r["draft"]]
    if (run["path"] != ".github/workflows/build.yml" or run["conclusion"] != "success"
            or run["event"] != "push" or run["head_branch"] != "main"
            or draft["target_commitish"] != run["head_sha"] or draft["assets"]):
        raise ValueError("Expected successful main build and empty draft for the same commit")
    artifacts = api(f"actions/runs/{build}/artifacts")["artifacts"]
    dest = Path("dist/releases")
    dest.mkdir(parents=True, exist_ok=True)
    sums = ""
    with tempfile.TemporaryDirectory() as tmp:
        for target in ("linux-x64", "macos-arm64", "windows-x64"):
            artifact, = [a for a in artifacts if a["name"] == "wickstride-" + target]
            src = Path(tmp) / (target + ".zip")
            with src.open("wb") as output:
                route = "repos/{owner}/{repo}/actions/artifacts/" + str(artifact["id"]) + "/zip"
                subprocess.run(["gh", "api", route], stdout=output, check=True)
            if "sha256:" + hashlib.sha256(src.read_bytes()).hexdigest() != artifact["digest"]:
                raise ValueError(f"Checksum failed for {target}")
            sums += package(src, target, dest / f"wickstride-{tag}-{target}.zip")
    print(sums)
    (dest / "SHA256SUMS.txt").write_text(sums, encoding="ascii")


if __name__ == "__main__":
    prepare(*sys.argv[1:])
