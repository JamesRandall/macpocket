// swift-tools-version: 6.2
import PackageDescription

// The core is Rust: scripts/build-core.sh makes build/lib/libpocket.a first
// (scripts/build-app.sh does everything).
let package = Package(
    name: "MacPocket",
    platforms: [.macOS(.v26)],
    products: [
        .executable(name: "macpocket-mcp", targets: ["macpocket-mcp"]),
        .executable(name: "MacPocket", targets: ["MacPocket"]),
    ],
    dependencies: [
        .package(url: "https://github.com/sparkle-project/Sparkle", from: "2.6.0"),
    ],
    targets: [
        .systemLibrary(name: "CPocket", path: "ffi/include"),
        .target(name: "PocketKit", dependencies: ["CPocket"], path: "Apps/PocketKit",
                linkerSettings: [.unsafeFlags(["-L\(Context.packageDirectory)/build/lib"])]),
        .target(name: "PocketAgent", dependencies: ["PocketKit"], path: "Tools/PocketAgent"),
        .executableTarget(name: "macpocket-mcp", dependencies: ["PocketAgent"], path: "Tools/macpocket-mcp"),
        .executableTarget(
            name: "MacPocket",
            dependencies: ["PocketKit", "PocketAgent", .product(name: "Sparkle", package: "Sparkle")],
            path: "Apps/MacPocket",
            exclude: ["Info.plist", "Resources"],
            // Sparkle.framework is embedded in Contents/Frameworks.
            linkerSettings: [.unsafeFlags(["-Xlinker", "-rpath", "-Xlinker", "@executable_path/../Frameworks"])]
        ),
        .testTarget(name: "PocketAgentTests", dependencies: ["PocketAgent"], path: "Tests/PocketAgentTests"),
    ],
    swiftLanguageModes: [.v5]
)
