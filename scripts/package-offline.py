"""将通过测试的 npm 离线包原样合并为一个 GitHub Release 附件。"""
import argparse
import io
import json
import tarfile
from pathlib import Path
from tempfile import TemporaryDirectory
from zipfile import ZipFile, ZipInfo

ROOT = Path(__file__).resolve().parents[1]


def check_package(data: bytes, name: str, project: dict) -> None:
    with tarfile.open(fileobj=io.BytesIO(data), mode="r:gz") as archive:
        files = {member.name for member in archive if member.isfile() and member.size}
        if "package/package.json" not in files:
            raise ValueError(f"Missing package.json in {name}")
        manifest = json.load(archive.extractfile("package/package.json"))

    if manifest.get("name") != name or manifest.get("version") != project["version"]:
        raise ValueError(f"Unexpected package name or version in {name}")
    if name == project["name"]:
        # 注册表启动器使用 Windows 别名，离线安装必须使用原始包名和精确版本。
        if manifest.get("optionalDependencies") != project["optionalDependencies"]:
            raise ValueError("Expected the offline launcher without registry aliases")
        binary = project["bin"][name]
    else:
        _, platform, cpu = name.rsplit("-", 2)
        if manifest.get("os") != [platform] or manifest.get("cpu") != [cpu]:
            raise ValueError(f"Unexpected platform in {name}")
        binary = "bin/pinrefs.exe" if platform == "win32" else "bin/pinrefs"
    if f"package/{binary}" not in files:
        raise ValueError(f"Missing {binary} in {name}")


def build(source: Path, output: Path) -> Path:
    project = json.loads((ROOT / "package.json").read_text(encoding="utf-8"))
    version = project["version"]
    platforms = project["optionalDependencies"]
    if (len(platforms) != 5 or "pinrefs-win32-x64" not in platforms
            or set(platforms.values()) != {version}):
        raise ValueError("Expected five offline platform packages pinned to the project version")
    packages = {f"{name}-{version}.tgz": name for name in [project["name"], *sorted(platforms)]}
    expected = packages.keys()
    actual = {path.name for path in source.glob("*.tgz")}
    if actual != expected:
        raise ValueError(
            f"Missing tarballs: {sorted(expected - actual)}, unexpected: {sorted(actual - expected)}"
        )

    output.mkdir(parents=True, exist_ok=True)
    target = output / f"{project['name']}-{version}-npm-offline.zip"
    with TemporaryDirectory(dir=output) as temp:
        staged = Path(temp) / target.name
        with ZipFile(staged, "w") as archive:
            for filename, name in packages.items():
                data = (source / filename).read_bytes()
                check_package(data, name, project)
                # tgz 已压缩，固定时间与权限，避免本机环境影响校验值。
                info = ZipInfo(filename)
                info.create_system = 3
                info.external_attr = 0o100644 << 16
                archive.writestr(info, data)
        staged.replace(target)
    return target


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description="Bundle the six offline npm tarballs.")
    parser.add_argument("input_dir", type=Path)
    parser.add_argument("output_dir", type=Path)
    args = parser.parse_args()
    print(build(args.input_dir, args.output_dir))
