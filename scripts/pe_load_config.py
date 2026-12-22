#!/usr/bin/env python3
"""Point voltray.exe's load configuration directory at `_load_config_used`.

The app defines `_load_config_used` (app/src/main.rs) with DependentLoadFlags =
LOAD_LIBRARY_SEARCH_SYSTEM32, so Windows takes the DLLs the exe imports from
System32 only, never from the folder the exe was started from (often Downloads).
MSVC's linker and lld fill in the PE header entry for it; GNU ld (MinGW) does
not, so after `cargo build --release --target x86_64-pc-windows-gnu` run:

    python3 scripts/pe_load_config.py app/target/x86_64-pc-windows-gnu/release/voltray.exe

It finds the structure in .rdata, sets data directory 10 to it, and updates the
PE checksum. Running it again changes nothing. `--check` only verifies.
"""

import struct
import sys

SIZE = 0x70
DEPENDENT_LOAD_FLAGS = 0x4E
SYSTEM32 = 0x0800
LOAD_CONFIG = 10


def expected() -> bytes:
    b = bytearray(SIZE)
    struct.pack_into("<I", b, 0, SIZE)
    struct.pack_into("<H", b, DEPENDENT_LOAD_FLAGS, SYSTEM32)
    return bytes(b)


def checksum(data: bytes, checksum_offset: int) -> int:
    """The PE checksum (as in imagehlp's CheckSumMappedFile)."""
    total = 0
    padded = data + b"\0" * (len(data) % 2)
    for i in range(0, len(padded), 2):
        if checksum_offset <= i < checksum_offset + 4:
            continue
        total += padded[i] | (padded[i + 1] << 8)
        total = (total & 0xFFFF) + (total >> 16)
    total = (total & 0xFFFF) + (total >> 16)
    return (total + len(data)) & 0xFFFFFFFF


def main() -> int:
    args = [a for a in sys.argv[1:] if a != "--check"]
    check_only = "--check" in sys.argv[1:]
    if len(args) != 1:
        print(__doc__)
        return 2
    path = args[0]
    data = bytearray(open(path, "rb").read())

    pe = struct.unpack_from("<I", data, 0x3C)[0]
    if data[pe : pe + 4] != b"PE\0\0":
        sys.exit("not a PE file")
    machine, nsections = struct.unpack_from("<HH", data, pe + 4)
    opt_size = struct.unpack_from("<H", data, pe + 20)[0]
    opt = pe + 24
    if machine != 0x8664 or struct.unpack_from("<H", data, opt)[0] != 0x20B:
        sys.exit("expected a 64-bit (x86_64) exe")
    checksum_at = opt + 64
    ndirs = struct.unpack_from("<I", data, opt + 108)[0]
    if ndirs <= LOAD_CONFIG:
        sys.exit("no room for a load configuration entry")
    entry = opt + 112 + LOAD_CONFIG * 8

    sections = []
    for i in range(nsections):
        s = opt + opt_size + i * 40
        name = data[s : s + 8].rstrip(b"\0").decode("ascii", "replace")
        vsize, va, raw_size, raw_ptr = struct.unpack_from("<IIII", data, s + 8)
        sections.append((name, va, vsize, raw_ptr, raw_size))

    want = expected()
    found = []
    for name, va, vsize, raw_ptr, raw_size in sections:
        if name != ".rdata":
            continue
        start = 0
        blob = bytes(data[raw_ptr : raw_ptr + min(vsize, raw_size)])
        while True:
            i = blob.find(want, start)
            if i < 0:
                break
            if (va + i) % 8 == 0:
                found.append(va + i)
            start = i + 1
    if len(found) != 1:
        sys.exit(f"expected exactly one _load_config_used in .rdata, found {len(found)}")
    rva = found[0]

    current = struct.unpack_from("<II", data, entry)
    if current == (rva, SIZE):
        print(f"ok: load configuration at RVA {rva:#x}, DependentLoadFlags {SYSTEM32:#06x} (System32 only)")
        return 0
    if check_only:
        print(f"not set: data directory 10 is {current[0]:#x}/{current[1]:#x}, structure is at {rva:#x}")
        return 1
    if current != (0, 0):
        sys.exit(f"data directory 10 already points elsewhere ({current[0]:#x}/{current[1]:#x}); not touching it")
    struct.pack_into("<II", data, entry, rva, SIZE)
    struct.pack_into("<I", data, checksum_at, checksum(bytes(data), checksum_at))
    open(path, "wb").write(data)
    print(f"set: load configuration at RVA {rva:#x}, DependentLoadFlags {SYSTEM32:#06x} (System32 only)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
