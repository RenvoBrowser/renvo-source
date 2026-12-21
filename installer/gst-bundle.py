"""Copia accanto a renvo.exe il minimo di GStreamer che serve ad audio e video.

Uso: python tools/gst-bundle.py <cartella GStreamer MSVC x86_64> <cartella di destinazione> [renvo.exe]

Prende i plugin elencati sotto e renvo.exe (che usa direttamente alcune librerie di GStreamer,
come gstplay) e, leggendo le tabelle di import dei file PE, tutte le DLL di
GStreamer da cui dipendono (le DLL di Windows restano fuori). Così l'installer porta solo il
necessario invece dei 2 GB del pacchetto completo.
"""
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
