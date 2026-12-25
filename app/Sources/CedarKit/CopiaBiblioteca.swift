import Foundation

/// Una copia de la biblioteca que se puede recuperar (T090).
public struct CopiaBiblioteca: Decodable, Equatable, Identifiable, Sendable {
    public let path: String
    /// `2026-12-24 17:55:03`, en la hora de aquí.
    public let when: String
    public let kind: String
    public let photos: Int
    public let schema: Int
    public var id: String { path }

    /// «24 dic 2026, 17:55 · 312 fotos».
    public var titulo: String {
        let f = photos == 1 ? "1 foto" : "\(photos) fotos"
        return "\(fecha) · \(f)"
    }

    var fecha: String {
        let meses = ["ene", "feb", "mar", "abr", "may", "jun", "jul", "ago", "sep", "oct", "nov", "dic"]
        let n = when.split(whereSeparator: { "- :".contains($0) }).compactMap { Int($0) }
        guard n.count == 6, (1...12).contains(n[1]) else { return when }
        return "\(n[2]) \(meses[n[1] - 1]) \(n[0]), \(n[3]):\(String(format: "%02d", n[4]))"
    }
}
