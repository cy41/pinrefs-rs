"""从一份正文生成两种上传目录结构、单文件 Skill 和纯文本指令。"""
from pathlib import Path
from zipfile import ZIP_DEFLATED, ZipFile, ZipInfo
import re

ROOT = Path(__file__).resolve().parents[1]
NAME = "pinterest-research"
SOURCE = ROOT / "skills" / NAME / "SKILL.md"
OUT = ROOT / "target" / "skills"


def build() -> None:
    skill = SOURCE.read_bytes()
    text = skill.decode("utf-8")
    header = re.match(r"\A---\nname: ([a-z0-9-]+)\ndescription: ([^\n]+)\n---\n", text)
    if header is None or header[1] != NAME:
        raise ValueError("Skill name or metadata is invalid")
    if len(header[2].encode("utf-8")) >= 160:
        raise ValueError("Shorten the description to less than 160 UTF-8 bytes")
    instructions = text[header.end():].lstrip()
    if not instructions or len(instructions) > 7500:
        raise ValueError("Expected a concise, nonempty skill body")
    OUT.mkdir(parents=True, exist_ok=True)
    (OUT / "SKILL.md").write_bytes(skill)
    (OUT / "pinrefs-instructions.txt").write_bytes(instructions.encode("utf-8"))

    for name, entry in [
        (f"{NAME}.zip", f"{NAME}/SKILL.md"),
        (f"{NAME}-root.zip", "SKILL.md"),
    ]:
        # 明确白名单，避免把本机路径、客户端数据、二进制或隐藏文件装入上传包。
        info = ZipInfo(entry, (1980, 1, 1, 0, 0, 0))
        info.create_system = 3
        info.external_attr = 0o100644 << 16
        with ZipFile(OUT / name, "w") as archive:
            archive.writestr(info, skill, compress_type=ZIP_DEFLATED)
        with ZipFile(OUT / name) as archive:
            if archive.namelist() != [entry] or archive.read(entry) != skill:
                raise ValueError(f"Invalid archive layout for {name}")
        print(f"{name} -> {entry}")


if __name__ == "__main__":
    build()
