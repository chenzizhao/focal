// swift-tools-version: 5.9
import Foundation
import PackageDescription

let packageDir = URL(fileURLWithPath: #filePath).deletingLastPathComponent().path
let staticLibPath = "\(packageDir)/Generated/libfocal_ffi.a"

let package = Package(
    name: "FocalCore",
    platforms: [
        .macOS(.v14),
        .iOS(.v16),
    ],
    products: [
        .library(
            name: "FocalCore",
            targets: ["FocalCore"]
        ),
    ],
    targets: [
        .target(
            name: "focal_ffiFFI",
            path: "Sources/focal_ffiFFI",
            publicHeadersPath: "include",
            linkerSettings: [
                .unsafeFlags([staticLibPath]),
            ]
        ),
        .target(
            name: "FocalCore",
            dependencies: ["focal_ffiFFI"],
            path: "Sources/FocalCore"
        ),
        .testTarget(
            name: "FocalCoreTests",
            dependencies: ["FocalCore"],
            path: "Tests/FocalCoreTests"
        ),
    ]
)
