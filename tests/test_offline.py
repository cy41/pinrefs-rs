"""离线安装包必须保留原始归档和 Windows 模块名。"""
import io
import json
import runpy
import tarfile
import unittest
from pathlib import Path
from tempfile import TemporaryDirectory
from zipfile import ZipFile

ROOT = Path(__file__).resolve().parents[1]
BUILD = runpy.run_path(str(ROOT / "scripts/package-offline.py"))["build"]
PROJECT = json.loads((ROOT / "package.json").read_text(encoding="utf-8"))
VERSION = PROJECT["version"]


class OfflineBundle(unittest.TestCase):
    def setUp(self):
        temp = TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.source = Path(temp.name)
        self.output = self.source / "release"
        self.main = self.pack(PROJECT, PROJECT["bin"]["pinrefs"])
        for name in PROJECT["optionalDependencies"]:
            _, platform, cpu = name.rsplit("-", 2)
            self.pack(dict(name=name, version=VERSION, os=[platform], cpu=[cpu]),
                      "bin/pinrefs.exe" if platform == "win32" else "bin/pinrefs")

    def pack(self, manifest, binary):
        path = self.source / f"{manifest['name']}-{VERSION}.tgz"
        with tarfile.open(path, "w:gz") as tar:
            for name, data in [("package.json", json.dumps(manifest).encode()), (binary, b"test")]:
                member = tarfile.TarInfo(f"package/{name}")
                member.size = len(data)
                tar.addfile(member, io.BytesIO(data))
        return path

    def test_reproducible_flat_archive(self):
        (self.source / "native.zip").write_bytes(b"unrelated")
        archive = BUILD(self.source, self.output)
        self.assertEqual(archive.name, f"pinrefs-{VERSION}-npm-offline.zip")
        expected = {path.name: path.read_bytes() for path in self.source.glob("*.tgz")}
        with ZipFile(archive) as bundle:
            self.assertCountEqual(bundle.namelist(), expected.keys())
            for name, data in expected.items():
                self.assertEqual(bundle.read(name), data)
        self.assertEqual(archive.read_bytes(), BUILD(self.source, self.output).read_bytes())

    def test_rejects_renamed_registry_package(self):
        registry = self.pack(dict(name="pinrefs-windows-x64", version=VERSION,
                                  os=["win32"], cpu=["x64"]), "bin/pinrefs.exe")
        registry.replace(self.source / f"pinrefs-win32-x64-{VERSION}.tgz")
        with self.assertRaisesRegex(ValueError, "package name"):
            BUILD(self.source, self.output)

    def test_bad_packages_leave_previous_archive_intact(self):
        archive = BUILD(self.source, self.output)
        previous = archive.read_bytes()
        deps = dict(PROJECT["optionalDependencies"])
        deps["pinrefs-win32-x64"] = f"npm:pinrefs-windows-x64@{VERSION}"
        for change in [{"optionalDependencies": deps}, {"version": "wrong"}]:
            self.pack({**PROJECT, **change}, PROJECT["bin"]["pinrefs"])
            with self.assertRaises(ValueError):
                BUILD(self.source, self.output)
            self.assertEqual(archive.read_bytes(), previous)
        self.main.unlink()
        with self.assertRaises(ValueError):
            BUILD(self.source, self.output)


if __name__ == "__main__":
    unittest.main()
