#!/usr/bin/env python3
"""Builds the world overview map that ships inside the app (ADR 0019).

    python3 tools/maps/world_overview.py https://build.protomaps.com/<date>.pmtiles

Copies zooms 0 to 5 of a Protomaps daily build into
crates/gcs-maps/assets/world.pmtiles. To stay small it leaves out what the
app's map style does not draw at these zooms: the land use and point of
interest layers, and every name except the local and the English one.

Needs only Python 3.9 or newer. Reads about 15 MB from the build.

Data: (c) OpenStreetMap contributors (ODbL), Natural Earth (public domain),
ESA WorldCover (CC BY 4.0, the `landcover` layer).
"""

import gzip
import json
import struct
import sys
import urllib.request
from pathlib import Path

MAX_ZOOM = 5
OUT = Path(__file__).resolve().parents[2] / "crates/gcs-maps/assets/world.pmtiles"
DROP_LAYERS = {"landuse", "pois", "buildings"}
KEEP_KEYS = {
    "kind", "kind_detail", "min_zoom", "sort_key", "population_rank", "capital",
    "name", "name:en", "is_tunnel", "is_bridge", "is_link", "disputed",
}  # fmt: skip
HEADER_BYTES = 127


def fetch(url, start, length):
    """One byte range; anything but that exact range is an error."""
    request = urllib.request.Request(
        url, headers={"Range": f"bytes={start}-{start + length - 1}", "User-Agent": "world-overview"}
    )
    with urllib.request.urlopen(request, timeout=120) as response:
        if response.status != 206:
            sys.exit(f"the server ignored the range request (HTTP {response.status})")
        data = response.read()
    if len(data) != length:
        sys.exit(f"got {len(data)} of {length} bytes")
    return data


def read_varint(data, at):
    shift = value = 0
    while True:
        byte = data[at]
        at += 1
        value |= (byte & 0x7F) << shift
        shift += 7
        if byte < 0x80:
            return value, at


def varint(value):
    out = bytearray()
    while value >= 0x80:
        out.append(value & 0x7F | 0x80)
        value >>= 7
    out.append(value)
    return bytes(out)


def read_directory(raw):
    """PMTiles v3 directory: [(tile id, run length, length, offset)]."""
    data = gzip.decompress(raw)
    count, at = read_varint(data, 0)
    columns = []
    for _ in range(4):
        column = []
        for _ in range(count):
            value, at = read_varint(data, at)
            column.append(value)
        columns.append(column)
    entries, tile_id = [], 0
    for delta, run, length, offset in zip(*columns):
        tile_id += delta
        # 0: right after the entry before it.
        start = entries[-1][3] + entries[-1][2] if offset == 0 and entries else offset - 1
        entries.append((tile_id, run, length, start))
    return entries


def write_directory(entries):
    out = bytearray(varint(len(entries)))
    last = 0
    for tile_id, _, _, _ in entries:
        out += varint(tile_id - last)
        last = tile_id
    for _, run, _, _ in entries:
        out += varint(run)
    for _, _, length, _ in entries:
        out += varint(length)
    for i, (_, _, _, offset) in enumerate(entries):
        follows = i > 0 and offset == entries[i - 1][3] + entries[i - 1][2]
        out += varint(0 if follows else offset + 1)
    return gzip.compress(bytes(out), 9, mtime=0)


def fields(data):
    """Protobuf fields: (number, wire type, value)."""
    at = 0
    while at < len(data):
        key, at = read_varint(data, at)
        wire = key & 7
        if wire == 0:
            value, at = read_varint(data, at)
        else:
            if wire == 2:
                size, at = read_varint(data, at)
            else:
                size = {1: 8, 5: 4}[wire]
            value = data[at : at + size]
            at += size
        yield key >> 3, wire, value


def field(number, wire, value):
    head = varint(number << 3 | wire)
    if wire == 0:
        return head + varint(value)
    return head + (varint(len(value)) if wire == 2 else b"") + value


def slim_layer(data):
    """A vector tile layer without the attributes nobody draws."""
    parsed = list(fields(data))
    keys = [v.decode() for n, _, v in parsed if n == 3]
    values = [v for n, _, v in parsed if n == 4]
    new_keys, new_values = {}, {}
    features = []
    for number, _, feature in parsed:
        if number != 2:
            continue
        out = bytearray()
        for n, wire, value in fields(feature):
            if n != 2:
                out += field(n, wire, value)
                continue
            tags, at = [], 0
            while at < len(value):
                tag, at = read_varint(value, at)
                tags.append(tag)
            kept = bytearray()
            for key, val in zip(tags[::2], tags[1::2]):
                if keys[key] in KEEP_KEYS:
                    kept += varint(new_keys.setdefault(keys[key], len(new_keys)))
                    kept += varint(new_values.setdefault(values[val], len(new_values)))
            if kept:
                out += field(2, 2, bytes(kept))
        features.append(field(2, 2, bytes(out)))
    head = b"".join(field(n, w, v) for n, w, v in parsed if n in (1, 5, 15))
    return (
        head
        + b"".join(features)
        + b"".join(field(3, 2, k.encode()) for k in new_keys)
        + b"".join(field(4, 2, v) for v in new_values)
    )


def slim_tile(raw):
    out = bytearray()
    for number, wire, value in fields(gzip.decompress(raw)):
        if number == 3:
            name = next(v.decode() for n, _, v in fields(value) if n == 1)
            if name in DROP_LAYERS:
                continue
            value = slim_layer(value)
        out += field(number, wire, value)
    return gzip.compress(bytes(out), 9, mtime=0)


def main():
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    url = sys.argv[1]
    header = fetch(url, 0, HEADER_BYTES)
    if header[:8] != b"PMTiles\x03" or header[96] != 1 or header[97:100] != b"\x02\x02\x01":
        sys.exit("not a clustered PMTiles 3 file of gzipped vector tiles")
    root_at, root_len, _, _, leaves_at, _, tiles_at, _ = struct.unpack("<8Q", header[8:72])

    # Every tile of zooms 0 to 5 has a smaller id than the first of zoom 6.
    end = sum(4**z for z in range(MAX_ZOOM + 1))
    wanted, pending = [], [read_directory(fetch(url, root_at, root_len))]
    while pending:
        for entry in pending.pop():
            tile_id, run, length, offset = entry
            if tile_id >= end:
                continue
            if run == 0:
                pending.append(read_directory(fetch(url, leaves_at + offset, length)))
            else:
                wanted.append((tile_id, min(run, end - tile_id), length, offset))
    wanted.sort()
    span = max(offset + length for _, _, length, offset in wanted)
    source = fetch(url, tiles_at, span)

    tiles, places, entries = bytearray(), {}, []
    for tile_id, run, length, offset in wanted:
        if offset not in places:
            tile = slim_tile(source[offset : offset + length])
            places[offset] = (len(tiles), len(tile))
            tiles += tile
        start, size = places[offset]
        entries.append((tile_id, run, size, start))

    directory = write_directory(entries)
    metadata = gzip.compress(
        json.dumps(
            {
                "name": "World overview",
                "source": url.rsplit("/", 1)[-1],
                "attribution": "© OpenStreetMap contributors, Protomaps, ESA WorldCover",
            },
            ensure_ascii=False,
        ).encode(),
        9,
        mtime=0,
    )
    tiles_start = HEADER_BYTES + len(directory) + len(metadata)
    if HEADER_BYTES + len(directory) > 16384:
        sys.exit("the directory does not fit; it would need leaves")
    out = b"PMTiles\x03" + struct.pack(
        "<11Q",
        HEADER_BYTES, len(directory),
        HEADER_BYTES + len(directory), len(metadata),
        tiles_start, 0,
        tiles_start, len(tiles),
        sum(run for _, run, _, _ in entries), len(entries), len(places),
    )  # fmt: skip
    out += b"\x01\x02\x02\x01" + bytes([0, MAX_ZOOM])
    out += header[102:118] + bytes([0]) + struct.pack("<2i", 0, 0)
    OUT.parent.mkdir(parents=True, exist_ok=True)
    OUT.write_bytes(out + directory + metadata + tiles)
    print(f"{OUT}: {OUT.stat().st_size:,} bytes, {len(entries)} entries, {len(places)} tiles")


if __name__ == "__main__":
    main()
