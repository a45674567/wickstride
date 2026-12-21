"""Compile the native platform clients with their OS toolchains."""
from pathlib import Path
import shutil
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "target" / "native"

def compile_native():
    OUT.mkdir(parents=True, exist_ok=True)
    if sys.platform == "darwin":
        subprocess.run(["xcrun","swiftc","-swift-version","5","-O","-parse-as-library",
                        "-target","arm64-apple-macosx14.0",
                        ROOT / "apps/macos/Wickstride.swift", ROOT / "apps/macos/Desk.swift", "-o", OUT / "WickstrideNative"],check=True)
    if sys.platform == "win32":
        subprocess.run(["dotnet","publish",ROOT / "apps/windows/Wickstride.Native.csproj",
                        "-c","Release","-o",OUT],check=True)
        # Keep the runtime license and third-party notices alongside the self-contained app.
        dotnet=Path(shutil.which("dotnet")).resolve().parent
        runtime=max((dotnet / "shared/Microsoft.NETCore.App").glob("10.0.*"),
                    key=lambda p: int(p.name.split(".")[2].split("-")[0]))
        for src,dest in [("LICENSE.txt","DOTNET-LICENSE.txt"),
                         ("ThirdPartyNotices.txt","DOTNET-NOTICES.txt")]:
            choices = [dotnet / src, runtime / src]
            path=next((p for p in choices if p.is_file()),None)
            if not path:
                raise FileNotFoundError(f"No {src} under {dotnet}")
            shutil.copyfile(path,OUT / dest)

if __name__ == "__main__":
    compile_native()
