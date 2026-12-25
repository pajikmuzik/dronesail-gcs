#!/usr/bin/env python3
"""A second, independent reader for DataFlash logs, to test `gcs-log` against.

    bin_reference.py expect LOG.BIN > expected.json   every field: count, sum, min, max
    bin_reference.py cut LOG.BIN OUT.bin              a small fixture for the tests

`cut` keeps a few messages and only harmless texts: a simulator log holds the
name of the computer it ran on. Standard library only.
"""
import json
import math
import struct
import sys

HEAD = b"\xa3\x95"
CODES = {
    "b": "b", "B": "B", "M": "B", "h": "h", "H": "H", "c": "h", "C": "H", "g": "e",
    "i": "i", "I": "I", "e": "i", "E": "I", "L": "i", "f": "f", "d": "d", "q": "q", "Q": "Q",
    "n": "4s", "N": "16s", "Z": "64s", "a": "64s",
}
OWN_SCALE = {"c": 0.01, "C": 0.01, "e": 0.01, "E": 0.01, "L": 1e-7}
KEEP = {"FMT", "FMTU", "UNIT", "MULT", "ATT", "RATE", "POS", "GPS", "MODE", "EV", "ERR", "ARM", "MSG", "BAT", "XKF4"}
KEEP_FIRST = {"IMU": 200}
TEXTS = ("ArduCopter", "Frame", "Arming", "Disarming", "EKF3", "SIM Hit")


def text(raw):
    return raw.split(b"\0")[0].decode("latin1")


def messages(data):
    """Yields (name, start, end, {label: value}) and the final formats."""
    formats = {128: ("FMT", 89, "BBnNZ", ["Type", "Length", "Name", "Format", "Columns"])}
    pos = 0
    while pos + 3 <= len(data):
        kind = data[pos + 2]
        if data[pos:pos + 2] != HEAD or kind not in formats:
            pos += 1
            continue
        name, length, form, labels = formats[kind]
        if pos + length > len(data):
            return
        values = struct.unpack("<" + "".join(CODES[c] for c in form), data[pos + 3:pos + length])
        fields = dict(zip(labels, values))
        if name == "FMT":
            columns = [c.strip() for c in text(fields["Columns"]).split(",")]
            formats[fields["Type"]] = (text(fields["Name"]), fields["Length"], text(fields["Format"]), columns)
        yield name, pos, pos + length, fields, formats
        pos += length


def expect(path):
    data = open(path, "rb").read()
    rows, units, mults, fmtu, formats = {}, {}, {}, {}, {}
    for name, _, _, fields, formats in messages(data):
        if name == "UNIT":
            units[fields["Id"]] = text(fields["Label"])
        elif name == "MULT":
            mults[fields["Id"]] = fields["Mult"]
        elif name == "FMTU":
            fmtu[formats[fields["FmtType"]][0]] = (text(fields["UnitIds"]), text(fields["MultIds"]))
        if "TimeUS" in fields:
            rows.setdefault(name, []).append(fields)
    by_name = {f[0]: f for f in formats.values()}
    start = min(r["TimeUS"] for found in rows.values() for r in found)
    end = max(r["TimeUS"] for found in rows.values() for r in found)
    out = {"duration_s": (end - start) / 1e6, "fields": {}, "counts": {}}
    for name, found in rows.items():
        _, _, form, labels = by_name[name]
        unit_ids, mult_ids = fmtu.get(name, ("", ""))
        sensor = next((l for l, u in zip(labels, unit_ids) if u == "#"), None)
        groups = {}
        for row in found:
            groups.setdefault(row[sensor] if sensor else None, []).append(row)
        for key, group in groups.items():
            if isinstance(key, bytes):
                key = text(key)
            title = name if sensor is None else f"{name}[{key}]"
            out["counts"][title] = len(group)
            for i, (char, label) in enumerate(zip(form, labels)):
                if char in "nNZa" or label in ("TimeUS", sensor):
                    continue
                mult = mults.get(ord(mult_ids[i])) if i < len(mult_ids) else None
                scale = mult if mult not in (None, 0.0, 1.0) else OWN_SCALE.get(char, 1.0)
                unit = units.get(ord(unit_ids[i]), "") if i < len(unit_ids) else ""
                values = [r[label] * scale for r in group if math.isfinite(r[label])]
                out["fields"][f"{title}.{label}"] = {
                    "unit": None if unit in ("", "UNKNOWN") else unit,
                    "n": len(values),
                    "sum": math.fsum(values),
                    "min": min(values, default=None),
                    "max": max(values, default=None),
                }
    json.dump(out, sys.stdout, indent=0, sort_keys=True)
    print()


def cut(path, target):
    data = open(path, "rb").read()
    seen, out = {}, bytearray()
    kinds = {}
    for name, start, end, fields, formats in messages(data):
        seen[name] = seen.get(name, 0) + 1
        keep = name in KEEP or seen[name] <= KEEP_FIRST.get(name, 0)
        if name == "MSG":
            keep = text(fields["Message"]).startswith(TEXTS)
        elif name == "FMT":
            kinds[fields["Type"]] = text(fields["Name"])
            keep = kinds[fields["Type"]] in KEEP | set(KEEP_FIRST)
        elif name == "FMTU":
            keep = kinds.get(fields["FmtType"]) in KEEP | set(KEEP_FIRST)
        if keep:
            out += data[start:end]
    open(target, "wb").write(out)


if __name__ == "__main__":
    {"expect": expect, "cut": cut}[sys.argv[1]](*sys.argv[2:])
