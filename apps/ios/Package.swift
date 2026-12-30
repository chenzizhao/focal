// swift-tools-version: 5.9
import PackageDescription

let package = Package(
    name: "FocalMobile",
    platforms: [
        .iOS(.v16),
    ],
    products: [
        .library(
            name: "FocalMobileUI",
            targets: ["FocalMobileUI"]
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
