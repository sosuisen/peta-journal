// swift-tools-version:5.9
import PackageDescription

// generate.sh copies the package under generated/ from the dist/ of the bridge (ADR 101). The
// types of the border are read from the dist/ of client-native-bridge.
let package = Package(
    name: "PetaBorder",
    platforms: [
        .macOS(.v13)
    ],
    products: [
        .library(name: "PetaBorder", targets: ["PetaBorder"]),
        .library(name: "PetaScreens", targets: ["PetaScreens"]),
    ],
    dependencies: [
        .package(path: "generated/PetaCore"),
        // The types of the border, from the same place as swift-shared: SwiftPM takes a package of
        // one name from one place only
        .package(path: "../../../libs/client-native-bridge/dist/apple/swift/PetaTypes"),
        .package(path: "../swift-shared"),
    ],
    targets: [
        .target(
            name: "PetaBorder",
            dependencies: [
                .product(name: "PetaCore", package: "PetaCore"),
                .product(name: "PetaTypes", package: "PetaTypes"),
                .product(name: "PetaShared", package: "swift-shared"),
            ]
        ),
        // The views. They are a library so that a test can put them in a window
        .target(
            name: "PetaScreens",
            dependencies: [
                "PetaBorder",
                .product(name: "PetaCore", package: "PetaCore"),
                .product(name: "PetaTypes", package: "PetaTypes"),
            ]
        ),
        .testTarget(
            name: "PetaBorderTests",
            dependencies: [
                "PetaBorder", "PetaScreens", .product(name: "PetaCore", package: "PetaCore"),
                .product(name: "PetaShared", package: "swift-shared"),
            ]
        ),
    ]
)
