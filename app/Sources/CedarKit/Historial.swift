import Foundation

/// Un paso del historial de una versión (T084, DT120), del más viejo al más nuevo.
public struct PasoHistorial: Codable, Equatable, Sendable, Identifiable {
    public let seq: Int64
    public let name: String
    /// Cuándo se hizo, en segundos desde 1970.
    public let created_at: Int64
    /// El que está puesto: su revelado es el de la versión.
    public let current: Bool
    /// Es otro toque del mismo control que el paso de antes, a los pocos segundos.
    public let follows: Bool
    public var id: Int64 { seq }

    public init(seq: Int64, name: String, created_at: Int64, current: Bool, follows: Bool = false) {
        (self.seq, self.name, self.created_at, self.current, self.follows) = (seq, name, created_at, current, follows)
    }

    /// La hora si es de hoy; si no, el día, y el año sólo si es de otro.
    public func cuando(ahora: Date = .now, calendario c: Calendar = .current) -> String {
        let d = Date(timeIntervalSince1970: TimeInterval(created_at)), p = c.dateComponents([.year, .month, .day, .hour, .minute], from: d)
        if c.isDate(d, inSameDayAs: ahora) { return String(format: "%d:%02d", p.hour ?? 0, p.minute ?? 0) }
        let mes = ["ene", "feb", "mar", "abr", "may", "jun", "jul", "ago", "sep", "oct", "nov", "dic"][((p.month ?? 1) - 1) % 12]
        return c.component(.year, from: ahora) == p.year ? "\(p.day ?? 0) \(mes)" : "\(p.day ?? 0) \(mes) \(p.year ?? 0)"
    }
}

/// Una fila de la lista: un paso, o los toques seguidos de un control. Se vuelve al último.
public struct FilaHistorial: Equatable, Sendable, Identifiable {
    public internal(set) var ultimo: PasoHistorial
    public internal(set) var veces = 1
    /// Uno de los suyos está puesto.
    public internal(set) var puesta: Bool
    /// El primero de los suyos: no cambia mientras se sigue tocando.
    public let id: Int64
    public var titulo: String { veces > 1 ? "\(ultimo.name) ×\(veces)" : ultimo.name }
}

public enum Historial {
    /// Las filas de la lista, de la más vieja a la más nueva. Con las flechas cada toque es un paso, y diez «Exposición» seguidas no
    /// dicen nada; siguen estando, y se llega a ellas de una en una con los menús.
    public static func filas(_ pasos: [PasoHistorial]) -> [FilaHistorial] {
        var f: [FilaHistorial] = []
        for p in pasos {
            if p.follows, let k = f.indices.last {
                (f[k].ultimo, f[k].veces, f[k].puesta) = (p, f[k].veces + 1, f[k].puesta || p.current)
            } else {
                f.append(FilaHistorial(ultimo: p, puesta: p.current, id: p.seq))
            }
        }
        return f
    }

    /// El paso de al lado del que está puesto: uno antes (−1) o uno después (+1), si lo hay.
    public static func vecino(_ pasos: [PasoHistorial], _ n: Int) -> PasoHistorial? {
        guard let i = pasos.firstIndex(where: \.current), pasos.indices.contains(i + n) else { return nil }
        return pasos[i + n]
    }
}

extension BibliotecaMotor {
    public func historial(version: Int64) throws -> [PasoHistorial] {
        try decodificar([PasoHistorial].self, pedir("history", ["version": version]))
    }

    /// El revelado de un paso. Volver a él es guardarlo como cualquier otro cambio: la lista no crece.
    public func documentoDelPaso(version: Int64, _ seq: Int64) throws -> Documento {
        try Documento(json: pedir("load_step", ["version": version, "seq": seq]))
    }
}
