"""A small reader and writer for Minecraft's NBT (big-endian, as gzip files and structure blueprints use)."""

import gzip
import struct


def read(path):
    data = gzip.open(path).read()
    value, _ = _named(data, 0)
    return value


def _named(d, i):
    tag = d[i]
    i += 1
    n = struct.unpack_from(">H", d, i)[0]
    i += 2 + n
    return _payload(d, i, tag)


def _payload(d, i, tag):
    if tag == 1:
        return Byte(struct.unpack_from(">b", d, i)[0]), i + 1
    if tag == 2:
        return Short(struct.unpack_from(">h", d, i)[0]), i + 2
    if tag == 3:
        return struct.unpack_from(">i", d, i)[0], i + 4
    if tag == 4:
        return Long(struct.unpack_from(">q", d, i)[0]), i + 8
    if tag == 5:
        return Float(struct.unpack_from(">f", d, i)[0]), i + 4
    if tag == 6:
        return struct.unpack_from(">d", d, i)[0], i + 8
    if tag == 7:
        n = struct.unpack_from(">i", d, i)[0]
        return d[i + 4:i + 4 + n], i + 4 + n
    if tag == 8:
        n = struct.unpack_from(">H", d, i)[0]
        return d[i + 2:i + 2 + n].decode("utf-8", "replace"), i + 2 + n
    if tag == 9:
        sub = d[i]
        n = struct.unpack_from(">i", d, i + 1)[0]
        i += 5
        out = []
        for _ in range(n):
            v, i = _payload(d, i, sub)
            out.append(v)
        return out, i
    if tag == 10:
        out = {}
        while d[i] != 0:
            t = d[i]
            n = struct.unpack_from(">H", d, i + 1)[0]
            name = d[i + 3:i + 3 + n].decode("utf-8", "replace")
            v, i = _payload(d, i + 3 + n, t)
            out[name] = v
        return out, i + 1
    if tag == 11:
        n = struct.unpack_from(">i", d, i)[0]
        return IntArray(struct.unpack_from(f">{n}i", d, i + 4)), i + 4 + 4 * n
    if tag == 12:
        n = struct.unpack_from(">i", d, i)[0]
        return LongArray(struct.unpack_from(f">{n}q", d, i + 4)), i + 4 + 8 * n
    raise ValueError(f"tag {tag} at {i}")


# Typed values: the reader returns these for the tags a plain Python value can't tell apart, so a
# file read and written back keeps every tag's type (an int is TAG_Int, a float TAG_Double, a
# str TAG_String, bytes TAG_Byte_Array, a list TAG_List, a dict TAG_Compound).
class Byte(int):
    pass


class Short(int):
    pass


class Long(int):
    pass


class Float(float):
    pass


class IntArray(list):
    pass


class LongArray(list):
    pass


def _tag_of(v):
    if isinstance(v, bool):
        return 1
    for cls, tag in ((Byte, 1), (Short, 2), (Long, 4), (Float, 5), (IntArray, 11), (LongArray, 12)):
        if isinstance(v, cls):
            return tag
    if isinstance(v, int):
        return 3
    if isinstance(v, float):
        return 6
    if isinstance(v, (bytes, bytearray)):
        return 7
    if isinstance(v, str):
        return 8
    if isinstance(v, list):
        return 9
    if isinstance(v, dict):
        return 10
    raise TypeError(f"no NBT tag for {type(v)}")


def _write_payload(out, tag, v):
    if tag == 1:
        out += struct.pack(">b", int(v))
    elif tag == 2:
        out += struct.pack(">h", v)
    elif tag == 3:
        out += struct.pack(">i", v)
    elif tag == 4:
        out += struct.pack(">q", v)
    elif tag == 5:
        out += struct.pack(">f", v)
    elif tag == 6:
        out += struct.pack(">d", v)
    elif tag == 7:
        out += struct.pack(">i", len(v)) + bytes(v)
    elif tag == 8:
        b = v.encode("utf-8")
        out += struct.pack(">H", len(b)) + b
    elif tag == 9:
        sub = _tag_of(v[0]) if v else 0
        out += struct.pack(">bi", sub, len(v))
        for e in v:
            _write_payload(out, sub, e)
    elif tag == 10:
        for k, e in v.items():
            t = _tag_of(e)
            kb = k.encode("utf-8")
            out += struct.pack(">bH", t, len(kb)) + kb
            _write_payload(out, t, e)
        out += b"\0"
    elif tag == 11:
        out += struct.pack(f">i{len(v)}i", len(v), *v)
    elif tag == 12:
        out += struct.pack(f">i{len(v)}q", len(v), *v)


def dumps(value):
    """`value` (a dict) as an uncompressed named root compound with an empty name."""
    out = bytearray(b"\x0a\x00\x00")
    _write_payload(out, 10, value)
    return bytes(out)


def write(path, value):
    """`value` (a dict) gzipped to `path`, as structure templates are (no timestamp, so the output is stable)."""
    with open(path, "wb") as f:
        with gzip.GzipFile(fileobj=f, mode="wb", mtime=0, filename="") as g:
            g.write(dumps(value))
