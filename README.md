# memmap

memmap is a native app for macOS and Windows that draws per-process memory as a treemap. Related processes are grouped together, so you can see which app or process tree is using memory right now.

Both apps share one core written in Rust: it collects process memory, groups processes, lays out the treemap and builds the text in the toolbar and details panel. The Mac app draws it with SwiftUI and the Windows app with WinUI 3.

![memmap showing per-process memory as a treemap](docs/screenshot.png)

## Download

Each [release](https://github.com/thehesiod/memmap/releases) has a zip for each platform.

### macOS

Unzip `memmap-<version>-macos.zip` and move `memmap.app` to `/Applications` or `~/Applications`. It is a universal app for Apple silicon and Intel Macs and needs macOS 14 or later.

The app is signed ad hoc and not notarized, so the first time you open it macOS refuses with "Apple could not verify 'memmap' is free of malware". To allow it, open System Settings › Privacy & Security, scroll to the message about memmap, and click Open Anyway. Or remove the quarantine flag from the whole bundle:

```sh
xattr -dr com.apple.quarantine /Applications/memmap.app
```

### Windows

Unzip `memmap-<version>-windows-x64.zip` anywhere and run `memmap.exe`. It needs Windows 10 version 2004 or later, or Windows 11, and installs nothing: the folder holds everything it needs.

The app is not code-signed, so SmartScreen may warn the first time. Click More info, then Run anyway.

Windows lets a normal user read only the memory of their own processes. To include services and other system processes, right-click `memmap.exe` and choose Run as administrator.

## Build

### macOS

You need macOS 14 or later, the Swift toolchain from Xcode or the Command Line Tools, and [Rust](https://rustup.rs).

```sh
scripts/bundle.sh            # builds memmap.app at the repository root
scripts/bundle.sh --install  # also copies it to ~/Applications
```

The bundle is signed ad hoc and not notarized.

### Windows

You need [Rust](https://rustup.rs), the [.NET 10 SDK](https://dotnet.microsoft.com/download), and the Visual Studio C++ build tools (the "Desktop development with C++" workload).

```powershell
scripts\bundle.ps1              # builds dist\memmap-windows-x64 and a zip of it
scripts\bundle.ps1 -Arch arm64  # for Windows on Arm
```

## Using it

Hover a box to see its details, click to pin it, and double-click to zoom into its group. The breadcrumb above the map zooms back out. Hatching marks the compressed part of a process.

There are three modes:

| Mode | Box size |
|-|-|
| RSS | Resident memory: the working set on Windows. On macOS, plus compressed memory if "Include compressed" is checked. |
| Shared split | Private memory plus an even share of each shared region, so shared libraries are not counted once per process. |
| Footprint (macOS) or Commit (Windows) | macOS: the kernel's physical footprint, which already includes compressed memory. Windows: the private memory committed to the process, whether it is in RAM or the page file. |

Shared split reads memory regions only for processes you can open. Other processes, such as root-owned or SYSTEM ones, show RSS and get a dashed outline.

Processes can be grouped by process tree, by app, or by Claude Code session.

### Differences on Windows

- Windows compresses memory into one store owned by the Memory Compression process, and it does not report how much of that belongs to each process. So "Include compressed" is turned off on Windows and there is no hatching. The status bar shows the system's total compressed memory when memmap runs as administrator.
- Swap is the page file.
- Processes are grouped by product name from the executable's version information, for programs outside the Windows folder.

## Python version

The original macOS version is still in the repository. It serves the same view to a browser tab from a local server on `127.0.0.1:8765`, using only the Python standard library:

```sh
./memmap.py
```

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md).

## License

MIT. See [LICENSE](LICENSE).
