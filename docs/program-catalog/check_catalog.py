#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.11"
# dependencies = ["pyyaml", "jsonschema"]
# ///
"""Checks a program catalog: check_catalog.py [--uncatalogued] FILE.catalog.yaml

Errors break a rule of catalog-format.md (exit code 1); warnings name what an entry could still get.
"""
import os
import re
import sys
from pathlib import Path

import jsonschema
import yaml

CATALOGUED_SUFFIXES = {".asm", ".bas", ".bbas", ".bbin", ".bin", ".pdf"}


class Loader(yaml.SafeLoader):
    """SafeLoader that refuses a key given twice."""


def _mapping(loader, node):
    seen = set()
    for key, _ in node.value:
        if key.value in seen:
            raise yaml.constructor.ConstructorError(None, None, f"key given twice: {key.value}", key.start_mark)
        seen.add(key.value)
    return yaml.SafeLoader.construct_mapping(loader, node, deep=True)


Loader.add_constructor("tag:yaml.org,2002:map", _mapping)


def pc1600_header(data):
    """(type, length, load, start) of the PC-1600's 16-byte header, or None."""
    if len(data) < 16 or data[:4] != b"\xff\x10\x00\x00" or data[15] != 0x0F:
        return None
    number = lambda at: int.from_bytes(data[at:at + 3], "little")
    return data[4], number(5), number(8), number(11)


class Check:
    def __init__(self, catalog):
        self.root = catalog.resolve().parent
        self.errors, self.warnings, self.used = [], [], set()

    def file(self, where, name):
        """The path of a file the catalog names; its spelling must match on disk, also on macOS and Windows."""
        path = Path(name).expanduser()
        path = Path(os.path.normpath(self.root / path))
        if not path.is_file():
            self.errors.append(f"{where}: no such file: {name}")
            return None
        for part in [path, *path.parents]:
            if part in (self.root, part.parent):
                break
            if part.name not in {p.name for p in part.parent.iterdir()}:
                self.errors.append(f"{where}: upper and lower case differ on disk: {name}")
                break
        self.used.add(path.resolve())
        return path

    def step(self, where, step, requires):
        if "basic" in step:
            path = self.file(where, step["basic"])
            header = path and pc1600_header(path.read_bytes())
            if header and header[0] != 0x21:
                self.errors.append(f"{where}: {step['basic']} is not BASIC, its header says type {header[0]:#04x}")
        for kind in ("assembly", "store"):
            if kind in step:
                self.file(where, step[kind])
        if "machine-code" not in step:
            return 0
        path = self.file(where, step["machine-code"])
        if not path:
            return 0
        data, address, start = path.read_bytes(), step["address"], step.get("start")
        header, length = pc1600_header(data), len(data)
        if header:
            kind, length, load, run = header
            run = None if run in (0, 0xFFFF, 0xFFFFFF) else run
            if run and start and load >> 16 and not run >> 16:
                run |= start >> 16 << 16  # a header without the bank of its start address
            if kind != 0x10:
                self.errors.append(f"{where}: {path.name} is not machine code, its header says type {kind:#04x}")
            if load != address:
                self.errors.append(f"{where}: address is {address:#x}, the header of {path.name} says {load:#x}")
            if run != start:
                say = lambda n: "none" if n is None else f"{n:#x}"
                self.errors.append(f"{where}: start is {say(start)}, the header of {path.name} says {say(run)}")
        bank, low = address >> 16, address & 0xFFFF
        if requires["machines"] == ["PC-1600"] and 0x8000 <= low < 0xC000:
            slot = 1 if bank < 2 else 2
            if not {f"slot-{slot}-ram", f"slot-{slot}"} & requires.keys():
                self.errors.append(f"{where}: {path.name} loads at {address:#x}, in slot {slot}; "
                                   f"requires has no slot-{slot}-ram")
        return address + length

    def load(self, where, item, requires):
        reserved, end = None, 0
        for step in item["load"]:
            found = re.match(r'NEW\s*"S0:"\s*,\s*&([0-9A-F]+)$', step.get("type", ""))
            if found and not end:
                reserved = 0xC000 + int(found[1], 16)
            end = max(end, self.step(where, step, requires))
        modules = {"ram", "slot-1", "slot-2", "slot-1-ram", "slot-2-ram"} & requires.keys()
        if reserved and not modules and end > reserved:
            self.errors.append(f"{where}: the code ends at {end:#x}, NEW reserves only up to {reserved:#x}")

    def instructions(self, where, name):
        path = self.file(where, name)
        for link in re.findall(r"\]\(([^)#\s]+)[^)]*\)", path.read_text("utf-8")) if path else []:
            if not re.match(r"[a-z]+:", link) and not (path.parent / link).exists():
                self.warnings.append(f"{where}: {name} links to a missing file: {link}")

    def material(self, where, item):
        """The files that describe a program or one variant."""
        for key in ("screenshots", "outputs", "documents"):
            for entry in item.get(key, []):
                self.file(where, entry["file"])
        if "instructions" in item:
            self.instructions(where, item["instructions"])

    def program(self, program, categories):
        name = program["id"]
        if program["category"] not in categories:
            self.errors.append(f"{name}: unknown category: {program['category']}")
        variants = program.get("variants", [])
        if len({v["id"] for v in variants}) != len(variants):
            self.errors.append(f"{name}: two variants with one id")
        if variants:
            self.material(name, program)
        for item in variants or [program]:
            where = name if item is program else f"{name}.{item['id']}"
            self.material(where, item)
            for preset in item.get("presets", []):
                self.file(where, preset)
            requires = item.get("requires", program.get("requires"))
            if not requires:
                self.errors.append(f"{where}: no requires, neither here nor in the program")
                continue
            self.load(where, item, requires)
            has = item.keys() | program.keys()
            if "tested" not in item:
                self.warnings.append(f"{where}: untested")
            if not {"instructions", "documents"} & has:
                self.warnings.append(f"{where}: neither instructions nor a manual")
            if not {"screenshots", "outputs"} & has:
                self.warnings.append(f"{where}: no picture")


def main():
    arguments = [a for a in sys.argv[1:] if a != "--uncatalogued"]
    if len(arguments) != 1:
        sys.exit(__doc__)
    catalog = Path(arguments[0])
    try:
        data = yaml.load(catalog.read_text("utf-8"), Loader)
    except yaml.YAMLError as error:
        sys.exit(f"error: {error}")
    schema = yaml.safe_load((Path(__file__).parent / "catalog.schema.json").read_text("utf-8"))
    broken = sorted(jsonschema.Draft202012Validator(schema).iter_errors(data), key=lambda e: list(map(str, e.path)))
    if broken:
        for error in broken:
            message = error.message[:200]
            if error.validator == "oneOf":
                message = ("a program has requires and load, or variants; with variants, load, presets, tested and "
                           "known-problem stand in them" if len(error.path) == 2 else f"no such step: {error.instance}")
            print(f"error: {'/'.join(map(str, error.path)) or 'file'}: {message}")
        sys.exit(1)
    check = Check(catalog)
    ids = [p["id"] for p in data["programs"]]
    check.errors += [f"{i}: id used twice" for i in sorted({i for i in ids if ids.count(i) > 1})]
    for program in data["programs"]:
        check.program(program, data.get("categories", {}))
    for line in check.warnings:
        print("warning:", line)
    for line in check.errors:
        print("error:", line)
    if "--uncatalogued" in sys.argv:
        rest = [p for p in sorted(check.root.rglob("*")) if p.is_file() and p.suffix.lower() in CATALOGUED_SUFFIXES
                and p.resolve() not in check.used and not any(part.startswith(".") for part in p.parts)]
        print(*[f"uncatalogued: {p.relative_to(check.root).as_posix()}" for p in rest], sep="\n")
    print(f"{len(ids)} programs, {len(check.errors)} errors, {len(check.warnings)} warnings")
    sys.exit(bool(check.errors))


if __name__ == "__main__":
    main()
