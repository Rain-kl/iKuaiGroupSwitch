"""Export suffix rules from a trusted V2Ray geosite.dat to stdout (Python 3)."""
import re
import sys
from pathlib import Path


def fields(data):
    """Read the varint and length-delimited fields used by GeoSiteList."""
    pos = 0

    def varint():
        nonlocal pos
        result = 0
        for shift in range(0, 64, 7):
            byte = data[pos]
            pos += 1
            result |= (byte & 127) << shift
            if byte < 128:
                return result
        raise ValueError("invalid protobuf varint")

    while pos < len(data):
        tag = varint()
        if tag % 8 == 0:
            value = varint()
        elif tag % 8 == 2:
            size = varint()
            if pos + size > len(data):
                raise ValueError("truncated protobuf field")
            value = data[pos:pos + size]
            pos += size
        else:
            raise ValueError(f"unsupported wire type {tag % 8}")
        yield tag >> 3, value


def suffixes(path):
    groups = {"cn": set(), "geolocation-!cn": set()}
    for key, site in fields(path.read_bytes()):
        if key != 1:
            continue
        record = list(fields(site))
        name = next(value for tag, value in record if tag == 1).decode().lower()
        if name not in groups:
            continue
        for tag, value in record:
            if tag != 2:
                continue
            domain = dict(fields(value))
            if domain.get(1) == 2:  # RootDomain, never promote Full or Regex to a suffix
                suffix = domain[2].decode().lower()
                if re.fullmatch(r"[a-z0-9][a-z0-9.-]*", suffix):
                    groups[name].add(suffix)
    if not all(groups.values()):
        raise ValueError("missing cn or geolocation-!cn suffixes")
    return sorted(groups["cn"] - groups["geolocation-!cn"])


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit("usage: python3 export-domestic.py /path/to/geosite.dat > domestic.list.new")
    result = suffixes(Path(sys.argv[1]))
    if not result:
        sys.exit("empty domestic list")
    print("\n".join(result))
