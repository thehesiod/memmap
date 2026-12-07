// swift-tools-version:6.0
import PackageDescription

// The shared Rust core, built first with:
//   cargo build --release --manifest-path core/Cargo.toml
// scripts/bundle.sh and CI do this for you. The static library is linked by path so the
// dylib cargo also builds is never picked up instead.
let coreLibrary = "\(Context.packageDirectory)/core/target/release/libmemmap_core.a"

let package = Package(
  name: "Memmap",
  platforms: [.macOS(.v14)],
  targets: [
    .systemLibrary(name: "CMemmapCore", path: "Sources/CMemmapCore"),
    .target(
      name: "MemmapKit",
      dependencies: ["CMemmapCore"],
      linkerSettings: [.unsafeFlags([coreLibrary]), .linkedLibrary("iconv")]
    ),
    .executableTarget(name: "Memmap", dependencies: ["MemmapKit"]),
    .testTarget(name: "MemmapKitTests", dependencies: ["MemmapKit"]),
  ]
)
