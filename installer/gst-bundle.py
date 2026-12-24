"""Copia accanto a renvo.exe il minimo di GStreamer che serve ad audio e video.

Uso: python tools/gst-bundle.py <cartella GStreamer MSVC x86_64> <cartella di destinazione> [renvo.exe]

Prende i plugin elencati sotto e renvo.exe (che usa direttamente alcune librerie di GStreamer,
come gstplay) e, leggendo le tabelle di import dei file PE, tutte le DLL di
GStreamer da cui dipendono (le DLL di Windows restano fuori). Così l'installer porta solo il
necessario invece dei 2 GB del pacchetto completo.

Copia anche il runtime di Visual C++, che su un PC pulito non c'è: senza, Renvo non si apre.
Alla fine controlla che ogni DLL richiesta sia inclusa o faccia parte di Windows; altrimenti
esce con errore e la release si ferma.
"""
import os
import shutil
import struct
import sys
from pathlib import Path

# Plugin caricati da Servo (servo/gstreamer_plugin_lists) ridotti a quelli che servono alla
# riproduzione nel browser, più dav1d per AV1 (YouTube).
PLUGINS = [
    "gstcoreelements", "gstapp", "gstaudioconvert", "gstaudioresample", "gstogg", "gstopengl",
    "gstopus", "gstplayback", "gsttheora", "gsttypefindfunctions", "gstvideoconvertscale",
    "gstvolume", "gstvorbis", "gstaudioparsers", "gstautodetect", "gstdeinterlace",
    "gstid3demux", "gstinterleave", "gstisomp4", "gstmatroska", "gstvideofilter", "gstvpx",
    "gstwavparse", "gstaudiobuffersplit", "gstid3tag", "gstproxy", "gstvideoparsersbad",
    "gstlibav", "gstaudiofx", "gstnice", "gstrtp", "gstrtpmanager", "gstwebrtc", "gstdtls", "gstwasapi", "gstwasapi2", "gstdav1d", "gstd3d11", "gstgio",
]

# DLL che fanno parte di ogni Windows 10/11: tutto il resto deve stare nell'installer.
WINDOWS = set("""advapi32 avrt bcrypt bcryptprimitives combase crypt32 d2d1 d3d11 d3d9 dbghelp dnsapi dwmapi
dxgi gdi32 imm32 iphlpapi kernel32 mmdevapi ntdll ole32 oleaut32 opengl32 shell32 shlwapi user32
uxtheme winmm ws2_32""".split())


def vc_runtime() -> list[Path]:
    """DLL del runtime di Visual C++ (cartella ridistribuibile più recente di Visual Studio)."""
    found = []
    for base in (os.environ.get("ProgramFiles", ""), os.environ.get("ProgramFiles(x86)", "")):
        found += Path(base, "Microsoft Visual Studio").glob("*/*/VC/Redist/MSVC/*/x64/Microsoft.VC*.CRT")
    if not found:
        sys.exit("runtime di Visual C++ non trovato: installa Visual Studio Build Tools (C++)")

    def version(d):
        return [int(n) if n.isdigit() else 0 for n in d.parent.parent.name.split(".")]

    return sorted(max(found, key=version).glob("*.dll"))


def angle(exe: Path) -> list[Path]:
    """libEGL e libGLESv2 (ANGLE) compilate da mozangle insieme a renvo.exe.

    Renvo le carica a programma avviato, quindi non compaiono fra le dipendenze dell'eseguibile:
    senza, funziona solo sui PC dove un altro programma ne ha messa una nel PATH.
    """
    build = exe.parent / "build"
    dirs = [p.parent for pat in ("mozangle/*/out/libEGL.dll", "mozangle-*/out/libEGL.dll") for p in build.glob(pat)]
    if not dirs:
        sys.exit(f"libEGL.dll non trovata in {build}")
    out = max(dirs, key=lambda d: (d / "libEGL.dll").stat().st_mtime)
    return [out / "libEGL.dll", out / "libGLESv2.dll"]


def imports(path: Path) -> list[str]:
    """Nomi delle DLL importate da un file PE (tabella import normale e ritardata)."""
    data = path.read_bytes()
    pe = struct.unpack_from("<I", data, 0x3C)[0]
    nsec = struct.unpack_from("<H", data, pe + 6)[0]
    opt_size = struct.unpack_from("<H", data, pe + 20)[0]
    opt = pe + 24
    magic = struct.unpack_from("<H", data, opt)[0]
    dirs = opt + (112 if magic == 0x20B else 96)
    secs = opt + opt_size
    sections = []
    for i in range(nsec):
        off = secs + i * 40
        vsize, va, rsize, raw = struct.unpack_from("<IIII", data, off + 8)
        sections.append((va, max(vsize, rsize), raw))

    def rva(r):
        for va, size, raw in sections:
            if va <= r < va + size:
                return r - va + raw
        return None

    def cstr(o):
        return data[o:data.index(b"\0", o)].decode("ascii", "replace")

    names = []
    for index, stride, name_at in ((1, 20, 12), (13, 32, 4)):  # import, delay import
        r, size = struct.unpack_from("<II", data, dirs + index * 8)
        o = rva(r) if r else None
        while o is not None:
            entry = data[o:o + stride]
            if len(entry) < stride or not any(entry):
                break
            n = rva(struct.unpack_from("<I", entry, name_at)[0])
            if n:
                names.append(cstr(n))
            o += stride
    return names


def main():
    root, dest = Path(sys.argv[1]), Path(sys.argv[2])
    bin_dir, plug_dir = root / "bin", root / "lib" / "gstreamer-1.0"
    available = {p.name.lower(): p for p in bin_dir.glob("*.dll")}
    todo, seen, missing = [], {}, []
    for name in PLUGINS:
        f = plug_dir / f"{name}.dll"
        if f.exists():
            todo.append(f)
        else:
            missing.append(name)
    # renvo.exe è una radice ma non si copia: si cercano solo le DLL di GStreamer che importa
    roots = [Path(a) for a in sys.argv[3:]]
    for exe in roots:
        for dep in imports(exe):
            hit = available.get(dep.lower())
            if hit:
                todo.append(hit)
    while todo:
        f = todo.pop()
        if f.name.lower() in seen:
            continue
        seen[f.name.lower()] = f
        for dep in imports(f):
            hit = available.get(dep.lower())
            if hit and dep.lower() not in seen:
                todo.append(hit)
    for f in vc_runtime() + [f for exe in roots for f in angle(exe)]:
        seen[f.name.lower()] = f
    lost = {}
    for f in [*seen.values(), *roots]:
        for dep in map(str.lower, imports(f)):
            if dep not in seen and not dep.startswith(("api-ms-", "ext-ms-")) and dep.removesuffix(".dll") not in WINDOWS:
                lost.setdefault(dep, f.name)
    if lost:
        sys.exit("DLL non incluse nell'installer: " + ", ".join(f"{d} (serve a {f})" for d, f in lost.items()))
    dest.mkdir(parents=True, exist_ok=True)
    total = 0
    for f in sorted(seen.values()):
        shutil.copy2(f, dest / f.name)
        total += f.stat().st_size
    print(f"{len(seen)} file, {total / 1048576:.1f} MB in {dest}")
    if missing:
        print("plugin non trovati:", ", ".join(missing))


if __name__ == "__main__":
    main()
