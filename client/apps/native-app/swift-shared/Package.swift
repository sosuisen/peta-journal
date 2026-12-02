// swift-tools-version:5.9
import PackageDescription

// What the two Swift apps share: the view model that the changes of the core make (ADR 076),
// and a pasted HEIC image as a browser shows it (ADR 071).
// The types of the border come from the dist/ of client-native-bridge, which its job
// client-native-bridge-apple publishes (ADR 101). Both apps read them from there too: SwiftPM takes
// a package of one name from one place only.
let package = Package(
    name: "PetaShared",
    platforms: [
        .iOS(.v17),
        .macOS(.v13),
    ],
    products: [
        .library(name: "PetaShared", targets: ["PetaShared"])
    ],
    dependencies: [
        .package(path: "../../../libs/client-native-bridge/dist/apple/swift/PetaTypes")
    ],
    targets: [
        .target(name: "PetaShared", dependencies: [.product(name: "PetaTypes", package: "PetaTypes")]),
        .testTarget(
            name: "PetaSharedTests",
            dependencies: ["PetaShared", .product(name: "PetaTypes", package: "PetaTypes")]
        ),
    ]
)
