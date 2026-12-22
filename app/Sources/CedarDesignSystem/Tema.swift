import AppKit
import SwiftUI

/// Colores de la marca (brand/README.md). El cedro es acento, con moderación; alrededor de la foto, sólo grises (§4.6).
public enum Tema {
    public static let cedro = Color(.sRGB, red: 0x92 / 255, green: 0x55 / 255, blue: 0x2F / 255)
    public static let marfil = Color(.sRGB, red: 0xF5 / 255, green: 0xEB / 255, blue: 0xDD / 255)
    public static let carbon = Color(.sRGB, red: 0x22 / 255, green: 0x22 / 255, blue: 0x22 / 255)
    /// Fondo del visor: gris neutro medio-oscuro, sin tinte, para no sesgar cómo se ve el color de la foto.
    public static let fondoVisor = Color(.sRGB, white: 0.16)
    public static let fondoVisorNS = NSColor(srgbRed: 0.16, green: 0.16, blue: 0.16, alpha: 1)
}

/// El símbolo de la marca, de los PDF maestros de `brand/` (no se redibuja aquí: una sola geometría, DT012). Sobre fondo
/// oscuro, la variante invertida: el pez carbón se pierde sobre el gris del visor (mirado en la app el 15-dic). En la app
/// empaquetada los PDF van en Resources (`scripts/empaquetar.sh`); con `swift run`, se leen del repo.
public struct Simbolo: View {
    public enum Fondo: Sendable { case segunSistema, oscuro }
    let fondo: Fondo
    @Environment(\.colorScheme) private var esquema
    public init(fondo: Fondo = .segunSistema) { self.fondo = fondo }

    public var body: some View {
        let invertido = fondo == .oscuro || esquema == .dark
        if let img = invertido ? Simbolo.invertido : Simbolo.normal {
            Image(nsImage: img).resizable().aspectRatio(contentMode: .fit)
                .accessibilityLabel("CedarLabs")
        } else {
            Text("CedarLabs").font(.headline)
        }
    }

    public static let normal = cargar("simbolo")
    public static let invertido = cargar("simbolo_invertido")

    static func cargar(_ nombre: String) -> NSImage? {
        if let url = Bundle.main.url(forResource: nombre, withExtension: "pdf") { return NSImage(contentsOf: url) }
        #if DEBUG  // sin empaquetar; en la app, `#filePath` dejaría dentro la ruta de quien la compila (T058)
        let repo = URL(fileURLWithPath: #filePath).deletingLastPathComponent().deletingLastPathComponent()
            .deletingLastPathComponent().deletingLastPathComponent().appendingPathComponent("brand/pdf/\(nombre).pdf")
        return NSImage(contentsOf: repo)
        #else
        return nil
        #endif
    }
}
