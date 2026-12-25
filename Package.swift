// swift-tools-version: 6.2
import PackageDescription

// The core is Rust: scripts/build-core.sh makes build/lib/libamiga.a first
// (scripts/build-app.sh does everything).
let package = Package(
    name: "MacAmiga",
    platforms: [.macOS(.v26)],
    products: [
        .executable(name: "macamiga-mcp", targets: ["macamiga-mcp"]),
        .executable(name: "MacAmiga", targets: ["MacAmiga"]),
    ],
    dependencies: [
        .package(url: "https://github.com/sparkle-project/Sparkle", from: "2.6.0"),
    ],
    targets: [
        .systemLibrary(name: "CAmiga", path: "ffi/include"),
        .target(name: "AmigaKit", dependencies: ["CAmiga"], path: "Apps/AmigaKit",
                linkerSettings: [.unsafeFlags(["-L\(Context.packageDirectory)/build/lib"])]),
        .target(name: "AmigaAgent", dependencies: ["AmigaKit"], path: "Tools/AmigaAgent"),
        .executableTarget(name: "macamiga-mcp", dependencies: ["AmigaAgent"], path: "Tools/macamiga-mcp"),
        .executableTarget(
            name: "MacAmiga",
            dependencies: ["AmigaKit", "AmigaAgent", .product(name: "Sparkle", package: "Sparkle")],
            path: "Apps/MacAmiga",
            exclude: ["Info.plist", "Resources"],
            // Sparkle.framework is embedded in Contents/Frameworks.
            linkerSettings: [.unsafeFlags(["-Xlinker", "-rpath", "-Xlinker", "@executable_path/../Frameworks"])]
        ),
        .testTarget(name: "AmigaAgentTests", dependencies: ["AmigaAgent"], path: "Tests/AmigaAgentTests"),
    ],
    swiftLanguageModes: [.v5]
)
