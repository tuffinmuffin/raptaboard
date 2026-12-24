#!/usr/bin/env python3
"""Check that a Windows program needs only DLLs every Windows has.

    python scripts/windows_dlls.py raptaboard.exe raptaboard-cli.exe

If a DLL a program needs is missing, Windows won't start it at all, so
raptaboard can't show a message of its own. raptaboard 0.5.0 needed
VCRUNTIME140.dll, which only computers with Microsoft's Visual C++
Redistributable have; it's built in since 0.6.0 (.cargo/config.toml).
A new crate could bring back a DLL like it, and the computers we build
and test on have them all, so scripts/package.py runs this check on every
Windows package.

It reads the list of DLLs in the .exe itself, so it runs on any system.

Written by Claude.
"""

import struct
import sys
from pathlib import Path

# DLLs that come with Windows 10 and 11. If the check stops on a DLL that's
# also part of Windows (Microsoft's documentation of its functions says
# so), add it here. Never add vcruntime*, msvcp* or concrt*: those are the
# Visual C++ Redistributable's.
WINDOWS_DLLS = {
    "advapi32.dll",
    "bcrypt.dll",
    "bcryptprimitives.dll",
    "combase.dll",
    "crypt32.dll",
    "dwmapi.dll",
    "dwrite.dll",
    "dxgi.dll",
    "gdi32.dll",
    "imm32.dll",
    "kernel32.dll",
    "mmdevapi.dll",
    "ntdll.dll",
    "ole32.dll",
    "oleaut32.dll",
    "opengl32.dll",
    "pdh.dll",
    "powrprof.dll",
    "psapi.dll",
    "setupapi.dll",
    "shell32.dll",
    "shlwapi.dll",
    "uiautomationcore.dll",
    "user32.dll",
    "userenv.dll",
    "uxtheme.dll",
    "ws2_32.dll",
}
# Windows' own names for parts of the DLLs above.
WINDOWS_PREFIXES = ("api-ms-win-", "ext-ms-win-")


def needed(exe: bytes) -> list[str]:
    """The DLLs a Windows program names, in lower case: those Windows loads
    as it starts, and those it loads on first use (delay-loaded)."""
    (pe,) = struct.unpack_from("<I", exe, 0x3C)
    if exe[:2] != b"MZ" or exe[pe : pe + 4] != b"PE\0\0":
        raise ValueError("not a Windows program")
    sections, header_size = struct.unpack_from("<H12xH", exe, pe + 6)
    header = pe + 24
    if struct.unpack_from("<H", exe, header) != (0x20B,):
        raise ValueError("not a 64-bit Windows program")
    # Where each part of the file goes in memory: (address, size, offset).
    parts = []
    for i in range(sections):
        size, address, stored, offset = struct.unpack_from("<4I", exe, header + header_size + 40 * i + 8)
        parts.append((address, max(size, stored), offset))

    def in_file(address: int) -> int:
        for start, size, offset in parts:
            if start <= address < start + size:
                return address - start + offset
        raise ValueError(f"nothing in the file at address {address:#x}")

    names = []
    # (which table in the header, size of an entry, where its name is)
    for table, entry_size, name_at in ((1, 20, 12), (13, 32, 4)):
        (address,) = struct.unpack_from("<I", exe, header + 112 + 8 * table)
        if address == 0:
            continue
        entry = in_file(address)
        # An entry with no name ends the table.
        while name := struct.unpack_from("<I", exe, entry + name_at)[0]:
            start = in_file(name)
            names.append(exe[start : exe.index(b"\0", start)].decode("ascii").lower())
            entry += entry_size
    return names


def not_windows(names: list[str]) -> list[str]:
    """The DLLs in `names` that don't come with Windows."""
    return [n for n in names if n not in WINDOWS_DLLS and not n.startswith(WINDOWS_PREFIXES)]


def check(program: Path) -> None:
    """Stop, naming them, if `program` needs DLLs Windows doesn't have."""
    names = needed(program.read_bytes())
    # Every Windows program needs this one: without it the list was misread.
    if "kernel32.dll" not in names:
        sys.exit(f"{program.name}: couldn't read its list of DLLs (got {names})")
    if missing := not_windows(names):
        sys.exit(
            f"{program.name} needs {', '.join(missing)}, which not every Windows computer has: "
            "it wouldn't start there. See scripts/windows_dlls.py."
        )
    print(f"{program.name}: its {len(names)} DLLs all come with Windows")


if __name__ == "__main__":
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    for path in sys.argv[1:]:
        check(Path(path))
