"""Report workspace-drive free space and the size of each target* directory."""
import ctypes
import os

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))


def free_space(drive):
    k = ctypes.WinDLL("kernel32", use_last_error=True)
    avail = ctypes.c_ulonglong(0)
    total = ctypes.c_ulonglong(0)
    free = ctypes.c_ulonglong(0)
    ok = k.GetDiskFreeSpaceExW(
        ctypes.c_wchar_p(drive),
        ctypes.byref(avail),
        ctypes.byref(total),
        ctypes.byref(free),
    )
    if not ok:
        raise ctypes.WinError(ctypes.get_last_error())
    return total.value, avail.value


def dir_size(path):
    total = 0
    for dirpath, _dirnames, filenames in os.walk(path):
        for name in filenames:
            fp = os.path.join(dirpath, name)
            try:
                total += os.path.getsize(fp)
            except OSError:
                pass
    return total


def main():
    drive = os.path.splitdrive(ROOT)[0] + "\\"
    total, avail = free_space(drive)
    print("%s total %.1f GB  free %.1f GB" % (drive, total / 1e9, avail / 1e9))
    print("--- target dirs under %s ---" % ROOT)
    grand = 0
    for name in sorted(os.listdir(ROOT)):
        full = os.path.join(ROOT, name)
        if not os.path.isdir(full):
            continue
        if not (name.startswith("target") or name.startswith("Downloads")):
            continue
        size = dir_size(full)
        grand += size
        print("  %-40s %8.2f GB" % (name, size / 1e9))
    print("  %-40s %8.2f GB" % ("TOTAL reclaimable", grand / 1e9))


if __name__ == "__main__":
    main()
