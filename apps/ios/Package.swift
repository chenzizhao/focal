// swift-tools-version: 5.9
import PackageDescription

let package = Package(
    name: "FocalMobile",
    platforms: [
        .iOS(.v16),
        .macOS(.v14),
    ],
    products: [
        .library(
            name: "FocalMobileUI",
            targets: ["FocalMobileUI"]
        ),
        .executable(
            name: "FocalMobilePreview",
            targets: ["FocalMobilePreview"]
        ),
    ],
    dependencies: [
        .package(name: "FocalCore", path: "../../crates/focal-ffi/swift"),
    ],
    targets: [
        .target(
            name: "FocalMobileUI",
            dependencies: [
                .product(name: "FocalCore", package: "FocalCore"),
            ],
            path: "Sources/FocalMobileUI"
        ),
        .executableTarget(
            name: "FocalMobilePreview",
            dependencies: [
                "FocalMobileUI",
                .product(name: "FocalCore", package: "FocalCore"),
            ],
            path: "Sources/FocalMobilePreview"
        ),
        .testTarget(
            name: "FocalMobileUITests",
            dependencies: [
                "FocalMobileUI",
                .product(name: "FocalCore", package: "FocalCore"),
            ],
            path: "Tests/FocalMobileUITests"
        ),
    ]
)
