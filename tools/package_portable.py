"""Package the checked Renode 1.17.0 Windows x64 release with Redge Studio."""
import argparse
import hashlib
from pathlib import Path, PurePosixPath
import shutil
from zipfile import ZIP_DEFLATED, ZipFile

RENODE_SHA256 = "18bcf145422039e8702c3e5f9864c7787561bfd5deb7a3ee6e168ecf19e2b9db"
UPSTREAM_ROOT = "renode_1.17.0-portable"
PACKAGE_ROOT = "Redge Studio Portable"
PROJECT = Path(__file__).resolve().parents[1]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("renode_archive", type=Path)
    parser.add_argument("redge_executable", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    with args.renode_archive.open("rb") as upstream:
        if hashlib.file_digest(upstream, "sha256").hexdigest() != RENODE_SHA256:
            parser.error("Renode ZIP does not match the official 1.17.0 Windows portable release")
    with ZipFile(args.renode_archive) as upstream, ZipFile(
        args.output, "w", ZIP_DEFLATED, compresslevel=6
    ) as package:
        for entry in upstream.infolist():
            if entry.is_dir():
                continue
            path = PurePosixPath(entry.filename).relative_to(UPSTREAM_ROOT)
            destination = f"{PACKAGE_ROOT}/runtime/renode/{path.as_posix()}"
            with upstream.open(entry) as src, package.open(destination, "w") as dst:
                shutil.copyfileobj(src, dst)
        package.write(args.redge_executable, f"{PACKAGE_ROOT}/Redge Studio.exe")
        package.write(PROJECT / "README.md", f"{PACKAGE_ROOT}/README.md")
        for file in sorted((PROJECT / "examples").rglob("*")):
            if file.is_file():
                package.write(file, f"{PACKAGE_ROOT}/{file.relative_to(PROJECT).as_posix()}")
        for name in ("Cargo.toml", "Cargo.lock", "README.md", "LICENSE", ".gitignore"):
            package.write(PROJECT / name, f"{PACKAGE_ROOT}/source/{name}")
        for directory in ("crates", "assets", "tools"):
            for file in sorted((PROJECT / directory).rglob("*")):
                if file.is_file():
                    name = file.relative_to(PROJECT).as_posix()
                    package.write(file, f"{PACKAGE_ROOT}/source/{name}")
        for file in sorted((PROJECT / "examples").rglob("*")):
            if file.is_file():
                package.write(file, f"{PACKAGE_ROOT}/source/{file.relative_to(PROJECT).as_posix()}")


if __name__ == "__main__":
    main()
