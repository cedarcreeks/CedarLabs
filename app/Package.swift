// swift-tools-version: 6.0
// La app de CedarLabs como paquete SwiftPM (DT001: sin Xcode). El motor se enlaza como biblioteca estática de Rust:
// `bash scripts/compilar_motor.sh` antes de `swift build` (lo hacen scripts/verificar.sh y scripts/empaquetar.sh).
import Foundation
import PackageDescription

let raiz = URL(fileURLWithPath: #filePath).deletingLastPathComponent().deletingLastPathComponent().path
let motor = "\(raiz)/engine/target/release"

let package = Package(
    name: "CedarLabs",
    platforms: [.macOS(.v15)],  // DT014
    products: [.executable(name: "CedarLabs", targets: ["CedarLabs"])],
    // El escáner (B2, DT063): la ventana de CedarScan (antes V100Scan), del mismo autor, sobre el driver ICA de Epson.
    dependencies: [.package(url: "https://github.com/cedarcreeks/CedarScan.git", exact: "0.5.1")],
    targets: [
        .systemLibrary(name: "CCedarBridge", path: "Sources/CCedarBridge"),
        .target(
            name: "CedarKit",
            dependencies: ["CCedarBridge"],
            linkerSettings: [.unsafeFlags(["-L", motor]), .linkedLibrary("iconv")]
        ),
        .target(name: "CedarDesignSystem"),
        .executableTarget(
            name: "CedarLabs",
            dependencies: [
                "CedarKit", "CedarDesignSystem",
                .product(name: "CedarScanKit", package: "CedarScan"), .product(name: "CedarScanUI", package: "CedarScan"),
            ]
        ),
        .executableTarget(name: "CedarChecks", dependencies: ["CedarKit"]),
    ]
)
