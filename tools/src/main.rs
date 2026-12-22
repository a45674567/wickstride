//! Build the single desktop executable and prepare verified release archives.
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    env, fs,
    io::{self, Cursor, Write},
    path::Path,
    process::Command,
};
use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const TARGETS: [&str; 3] = ["linux-x64", "macos-arm64", "windows-x64"];
const DOCS: [&str; 7] = [
    "LICENSE",
    "OpenBar-LICENSE",
    "README.md",
    "THIRD_PARTY.md",
    "DEPENDENCY-LICENSES.txt",
    "DEPENDENCIES.txt",
    "OFL.txt",
];
const MAC_BIN: &str = "Wickstride.app/Contents/MacOS/wickstride";

fn checked(cmd: &mut Command) -> Result<()> {
    if !cmd.status()?.success() {
        return Err(format!("Command failed: {cmd:?}").into());
    }
    Ok(())
}
fn output(cmd: &mut Command) -> Result<Vec<u8>> {
    let out = cmd.output()?;
    if !out.status.success() {
        return Err(format!("{cmd:?} failed: {}", String::from_utf8_lossy(&out.stderr)).into());
    }
    Ok(out.stdout)
}

fn notices(meta: &Value, dest: &Path) -> Result<()> {
    let mut deps = fs::File::create(dest.join("DEPENDENCIES.txt"))?;
    let mut licenses = fs::File::create(dest.join("DEPENDENCY-LICENSES.txt"))?;
    for pkg in meta["packages"].as_array().ok_or("Missing package list")? {
        let field = |key: &str| pkg[key].as_str().unwrap_or("-");
        writeln!(
            deps,
            "{} {} {} {}",
            field("name"),
            field("version"),
            field("license"),
            field("repository")
        )?;
        let dir = Path::new(field("manifest_path"))
            .parent()
            .ok_or("Missing manifest")?;
        let mut paths = fs::read_dir(dir)?.collect::<io::Result<Vec<_>>>()?;
        paths.sort_by_key(|entry| entry.file_name());
        for file in paths {
            let name = file.file_name().to_string_lossy().into_owned();
            if file.path().is_file()
                && ["LICENSE", "COPYING", "NOTICE"]
                    .iter()
                    .any(|p| name.to_uppercase().starts_with(p))
            {
                writeln!(
                    licenses,
                    "{} {} {}\n{}",
                    field("name"),
                    field("version"),
                    name,
                    String::from_utf8_lossy(&fs::read(file.path())?)
                )?;
            }
        }
    }
    Ok(())
}

fn package(debug: bool) -> Result<()> {
    let flags: &[&str] = if debug { &[] } else { &["--release"] };
    checked(
        Command::new("cargo")
            .args(["test", "--locked", "--workspace"])
            .args(flags),
    )?;
    checked(
        Command::new("cargo")
            .args(["build", "--locked", "-p", "wickstride"])
            .args(flags),
    )?;
    let meta: Value = serde_json::from_slice(&output(Command::new("cargo").args([
        "metadata",
        "--locked",
        "--format-version",
        "1",
    ]))?)?;
    let name = if cfg!(windows) {
        "wickstride.exe"
    } else {
        "wickstride"
    };
    let bin = Path::new(
        meta["target_directory"]
            .as_str()
            .ok_or("Missing target directory")?,
    )
    .join(if debug { "debug" } else { "release" })
    .join(name);
    let dest = Path::new("dist/desktop");
    fs::create_dir_all(dest)?;
    let target = dest.join(if cfg!(target_os = "macos") {
        MAC_BIN
    } else {
        name
    });
    fs::create_dir_all(target.parent().unwrap())?;
    fs::copy(bin, &target)?;
    for file in ["README.md", "LICENSE", "THIRD_PARTY.md"] {
        fs::copy(file, dest.join(file))?;
    }
    fs::copy("assets/OFL.txt", dest.join("OFL.txt"))?;
    fs::copy("indicators/LICENSE", dest.join("OpenBar-LICENSE"))?;
    notices(&meta, dest)?;
    if cfg!(target_os = "macos") {
        let bundle = dest.join("Wickstride.app");
        fs::write(
            bundle.join("Contents/Info.plist"),
            include_str!("../Info.plist"),
        )?;
        checked(
            Command::new("codesign")
                .args(["--force", "--sign", "-"])
                .arg(&bundle),
        )?;
        checked(
            Command::new("codesign")
                .args(["--verify", "--deep", "--strict"])
                .arg(&bundle),
        )?;
    }
    let verification = output(Command::new(&target).arg("--verify"))?;
    print!("{}", String::from_utf8(verification)?);
    let version = String::from_utf8(output(Command::new(target).arg("--version"))?)?;
    if !version.starts_with(concat!("Wickstride ", env!("CARGO_PKG_VERSION"))) {
        return Err("Unexpected binary version".into());
    }
    Ok(())
}

fn executable(target: &str) -> Result<&'static str> {
    Ok(match target {
        "linux-x64" => "wickstride",
        "macos-arm64" => MAC_BIN,
        "windows-x64" => "wickstride.exe",
        _ => return Err("Unknown platform".into()),
    })
}

fn archive(bytes: Vec<u8>, target: &str, dest: &Path) -> Result<String> {
    let mut src = ZipArchive::new(Cursor::new(bytes))?;
    let bin = executable(target)?;
    let mut required = DOCS.to_vec();
    required.push(bin);
    if target == "macos-arm64" {
        required.extend([
            "Wickstride.app/Contents/Info.plist",
            "Wickstride.app/Contents/_CodeSignature/CodeResources",
        ]);
    }
    required.sort_unstable();
    let mut names = src
        .file_names()
        .filter(|n| !n.ends_with('/'))
        .collect::<Vec<_>>();
    names.sort_unstable();
    if names != required {
        return Err(format!("Unexpected files in {target}: {names:?}").into());
    }
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    for name in required {
        let mut entry = src.by_name(name)?;
        if entry.size() == 0 || entry.size() > 512 * 1024 * 1024 {
            return Err(format!("Invalid file size for {name}").into());
        }
        let options =
            SimpleFileOptions::default().unix_permissions(if name == bin { 0o755 } else { 0o644 });
        zip.start_file(format!("Wickstride/{name}"), options)?;
        io::copy(&mut entry, &mut zip)?;
    }
    let data = zip.finish()?.into_inner();
    let mut check = ZipArchive::new(Cursor::new(&data))?;
    for i in 0..check.len() {
        io::copy(&mut check.by_index(i)?, &mut io::sink())?;
    }
    let filename = format!("wickstride-v{}-{target}.zip", env!("CARGO_PKG_VERSION"));
    fs::File::create_new(dest.join(&filename))?.write_all(&data)?;
    Ok(format!("{:x}  {filename}\n", Sha256::digest(data)))
}

fn gh(route: &str) -> Result<Vec<u8>> {
    output(Command::new("gh").args(["api", &format!("repos/{{owner}}/{{repo}}/{route}")]))
}
fn api(route: &str) -> Result<Value> {
    Ok(serde_json::from_slice(&gh(route)?)?)
}

fn release(build: u64, tag: &str) -> Result<()> {
    let run = api(&format!("actions/runs/{build}"))?;
    let releases = api("releases?per_page=100")?;
    let draft = releases
        .as_array()
        .ok_or("Missing releases")?
        .iter()
        .find(|r| r["draft"] == true && r["tag_name"] == tag)
        .ok_or("Missing draft")?;
    if tag != concat!("v", env!("CARGO_PKG_VERSION"))
        || run["path"] != ".github/workflows/build.yml"
        || run["conclusion"] != "success"
        || run["event"] != "push"
        || run["head_branch"] != "main"
        || draft["target_commitish"] != run["head_sha"]
        || draft["assets"] != serde_json::json!([])
        || run["head_sha"]
            != String::from_utf8(output(Command::new("git").args(["rev-parse", "HEAD"]))?)?.trim()
    {
        return Err("Expected a successful main build and empty draft for this checkout".into());
    }
    let artifacts = api(&format!("actions/runs/{build}/artifacts"))?;
    prepare(Path::new("dist/releases"), |target| {
        let mut matches = artifacts["artifacts"]
            .as_array()
            .ok_or("Missing artifacts")?
            .iter()
            .filter(|a| a["name"] == format!("wickstride-{target}"));
        let artifact = matches.next().ok_or("Missing build")?;
        if matches.next().is_some() {
            return Err("Duplicate artifact".into());
        }
        let id = artifact["id"].as_u64().ok_or("Missing artifact ID")?;
        let bytes = gh(&format!("actions/artifacts/{id}/zip"))?;
        if artifact["digest"] != format!("sha256:{:x}", Sha256::digest(&bytes)) {
            return Err("Artifact checksum failed".into());
        }
        Ok(bytes)
    })
}
fn prepare(dest: &Path, mut get: impl FnMut(&str) -> Result<Vec<u8>>) -> Result<()> {
    fs::create_dir_all(dest)?;
    let mut sums = String::new();
    for target in TARGETS {
        sums += &archive(get(target)?, target, dest)?;
    }
    print!("{sums}");
    fs::File::create_new(dest.join("SHA256SUMS.txt"))?.write_all(sums.as_bytes())?;
    Ok(())
}

fn main() -> Result<()> {
    let args = env::args().skip(1).collect::<Vec<_>>();
    match args.as_slice() {
        [cmd] if cmd == "package" => package(false),
        [cmd, opt] if cmd == "package" && opt == "--debug" => package(true),
        [cmd, build, tag] if cmd == "release" => release(build.parse()?, tag),
        [cmd, src, dest] if cmd == "archive" => prepare(Path::new(dest), |target| {
            Ok(fs::read(
                Path::new(src).join(format!("wickstride-{target}.zip")),
            )?)
        }),
        _ => Err(
            "Usage: wickstride-tools package [--debug] | archive INPUT OUTPUT | release BUILD TAG"
                .into(),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(target: &str, extra: Option<&str>) -> Vec<u8> {
        let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
        let mut files = DOCS.to_vec();
        files.push(executable(target).unwrap());
        if target == "macos-arm64" {
            files.extend([
                "Wickstride.app/Contents/Info.plist",
                "Wickstride.app/Contents/_CodeSignature/CodeResources",
            ]);
        }
        files.extend(extra);
        for path in files {
            zip.start_file(path, SimpleFileOptions::default()).unwrap();
            zip.write_all(b"fixture").unwrap();
        }
        zip.finish().unwrap().into_inner()
    }

    #[test]
    fn rejects_leftover_clients_and_unexpected_files() {
        let out = Path::new("no-output-expected");
        for (target, extra) in [
            ("windows-x64", "Wickstride.Native.exe"),
            (
                "macos-arm64",
                "Wickstride.app/Contents/MacOS/WickstrideNative",
            ),
            ("linux-x64", "unexpected.txt"),
        ] {
            let err = archive(fixture(target, Some(extra)), target, out).unwrap_err();
            assert!(err.to_string().contains("Unexpected files"));
        }
    }

    #[test]
    fn one_executable_and_correct_checksums() {
        let temp = env::temp_dir().join(format!("wickstride-pack-{}", std::process::id()));
        fs::create_dir(&temp).unwrap();
        prepare(&temp, |target| Ok(fixture(target, None))).unwrap();
        let sums = fs::read_to_string(temp.join("SHA256SUMS.txt")).unwrap();
        assert_eq!(sums.lines().count(), 3);
        for (target, line) in TARGETS.iter().zip(sums.lines()) {
            let (digest, name) = line.split_once("  ").unwrap();
            let path = temp.join(name);
            let bytes = fs::read(&path).unwrap();
            assert_eq!(format!("{:x}", Sha256::digest(&bytes)), digest);
            let mut src = ZipArchive::new(Cursor::new(bytes)).unwrap();
            let mut commands = vec![];
            for i in 0..src.len() {
                let f = src.by_index(i).unwrap();
                if f.unix_mode().unwrap() & 0o111 != 0 {
                    commands.push(f.name().to_owned());
                }
            }
            assert_eq!(
                commands,
                [format!("Wickstride/{}", executable(target).unwrap())]
            );
            fs::remove_file(path).unwrap();
        }
        fs::remove_file(temp.join("SHA256SUMS.txt")).unwrap();
        fs::remove_dir(temp).unwrap();
    }
}
