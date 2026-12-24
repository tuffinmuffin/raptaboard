"""Tests for windows_dlls.py: python3 -m unittest discover -s scripts -p 'test_*.py'

Tests written by Claude.
"""

import struct
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import windows_dlls as wd  # noqa: E402


def program(loaded, delayed=()):
    """A made-up 64-bit Windows program: just the headers, one part, and in
    it the lists of the DLLs it loads at the start and on first use."""
    address, offset = 0x1000, 0x400
    lists_size = 20 * (len(loaded) + 1) + 32 * (len(delayed) + 1)
    names, where = b"", {}
    for name in [*loaded, *delayed]:
        where[name] = address + lists_size + len(names)
        names += name.encode() + b"\0"
    part = b"".join(struct.pack("<12xII", where[n], 0) for n in loaded) + bytes(20)
    delay_address = address + len(part) if delayed else 0
    part += b"".join(struct.pack("<II24x", 1, where[n]) for n in delayed) + bytes(32)
    part += names

    header = bytearray(240)
    struct.pack_into("<H", header, 0, 0x20B)
    struct.pack_into("<I", header, 112 + 8 * 1, address)
    struct.pack_into("<I", header, 112 + 8 * 13, delay_address)
    exe = bytearray(offset) + part
    exe[:2] = b"MZ"
    struct.pack_into("<I", exe, 0x3C, 0x80)
    exe[0x80:0x84] = b"PE\0\0"
    struct.pack_into("<HH12xHH", exe, 0x84, 0x8664, 1, len(header), 0)
    exe[0x98 : 0x98 + len(header)] = header
    struct.pack_into("<4I", exe, 0x98 + len(header) + 8, len(part), address, len(part), offset)
    return bytes(exe)


class Dlls(unittest.TestCase):
    def check(self, exe):
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "raptaboard.exe"
            path.write_bytes(exe)
            wd.check(path)

    def test_it_reads_both_lists(self):
        exe = program(["KERNEL32.dll", "user32.dll"], ["dxgi.dll"])
        self.assertEqual(wd.needed(exe), ["kernel32.dll", "user32.dll", "dxgi.dll"])

    def test_windows_own_dlls_pass(self):
        self.check(program(["KERNEL32.dll", "api-ms-win-core-synch-l1-2-0.dll"]))

    def test_the_visual_cpp_dll_stops_it(self):
        # What 0.5.0 needed.
        with self.assertRaisesRegex(SystemExit, "raptaboard.exe needs vcruntime140.dll"):
            self.check(program(["KERNEL32.dll", "VCRUNTIME140.dll"]))
        with self.assertRaisesRegex(SystemExit, "msvcp140.dll"):
            self.check(program(["KERNEL32.dll"], ["MSVCP140.dll"]))

    def test_a_list_it_cannot_read_stops_it(self):
        with self.assertRaisesRegex(SystemExit, "couldn't read"):
            self.check(program(["user32.dll"]))
        with self.assertRaises(ValueError):
            wd.needed(b"\x7fELF" + bytes(200))


if __name__ == "__main__":
    unittest.main()
