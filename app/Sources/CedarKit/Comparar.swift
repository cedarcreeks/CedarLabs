import CoreGraphics
import Foundation

/// Comparar (T087, DT118): una foto fija a la izquierda y la activa a la derecha. Nunca son la misma.
public struct Pareja: Equatable, Sendable {
    public var fija: Int64
    public var activa: Int64
    public init(fija: Int64, activa: Int64) {
        self.fija = fija
        self.activa = activa
    }

    /// Al empezar: la activa se fija, y a su derecha va la siguiente de las elegidas (o, si es la última, la anterior); sin más
    /// elegidas, su vecina a la vista. `nil` si no hay con qué comparar.
    public static func empezar(activa: Int64, elegidas: Set<Int64>, orden: [Foto], filtro: FiltroFotos) -> Pareja? {
        let otras = elegidas.subtracting([activa])
        let entre = otras.isEmpty ? orden : orden.filter { $0.id == activa || otras.contains($0.id) }
        // Las elegidas valen aunque el filtro las tape: están elegidas.
        let f = otras.isEmpty ? filtro : FiltroFotos()
        return (Eleccion.vecina(de: activa, orden: entre, filtro: f) ?? Eleccion.vecina(de: activa, atras: true, orden: entre, filtro: f))
            .map { Pareja(fija: activa, activa: $0) }
    }

    /// La siguiente o la anterior a la derecha, sin pararse en la fija; en el extremo se queda.
    public func moviendo(atras: Bool, orden: [Foto], filtro: FiltroFotos) -> Pareja {
        let suyas = orden.filter { $0.id != fija }
        return Pareja(fija: fija, activa: Eleccion(activa: activa, elegidas: []).moviendo(atras: atras, orden: suyas, filtro: filtro) ?? activa)
    }

    /// La de la derecha es mejor: pasa a la izquierda, y a la derecha va la que le sigue (o, si es la última, la anterior).
    public func quedarseConLaActiva(orden: [Foto], filtro: FiltroFotos) -> Pareja {
        Pareja.empezar(activa: activa, elegidas: [], orden: orden, filtro: filtro) ?? alReves
    }

    public var alReves: Pareja { Pareja(fija: activa, activa: fija) }
}

/// Lo que se ve de una foto en un visor: el centro, de 0 a 1 en la foto, y el aumento (1, un píxel suyo por píxel de pantalla;
/// `nil`, entera).
public struct EncuadreVisor: Equatable, Sendable {
    public var centro: CGPoint
    public var aumento: CGFloat?
    public init(centro: CGPoint, aumento: CGFloat?) {
        self.centro = centro
        self.aumento = aumento
    }

    /// El que hay: `visible`, lo que se ve en las medidas del documento; `ajustado`, el aumento con el que cabe entera.
    public init(visible: CGRect, documento: CGSize, aumento a: CGFloat, ajustado: CGFloat) {
        centro = CGPoint(x: visible.midX / max(documento.width, 1), y: visible.midY / max(documento.height, 1))
        aumento = abs(a / max(ajustado, 1e-9) - 1) < 1e-3 ? nil : a
    }

    /// Dónde empieza de verdad lo visible si se pide `o`: sin pasar del borde, y centrado si cabe.
    static func empieza(_ o: CGFloat, largo: CGFloat, hueco v: CGFloat) -> CGFloat { v >= largo ? (largo - v) / 2 : min(max(o, 0), largo - v) }

    /// Dónde empieza lo visible en otra foto para ver lo mismo. Una foto que cabe va centrada, y no se enseña más allá del borde.
    public func origen(documento d: CGSize, hueco: CGSize, aumento a: CGFloat) -> CGPoint {
        func eje(_ c: CGFloat, _ largo: CGFloat, _ hueco: CGFloat) -> CGFloat { Self.empieza(c * largo - hueco / a / 2, largo: largo, hueco: hueco / a) }
        return CGPoint(x: eje(centro.x, d.width, hueco.width), y: eje(centro.y, d.height, hueco.height))
    }
}

/// «Ver las elegidas» (T087): dónde va cada foto. El reparto es el de Lightcraft (`survey.rs`): casillas iguales, con el número de
/// columnas que más foto enseña, y la última fila centrada.
public enum Teselas {
    /// Las que caben sin que cada una sea poco más que una miniatura.
    public static let maximo = 12
    /// Lo que se guarda debajo de cada foto para su nombre, y alrededor.
    public static let pie: CGFloat = 26
    public static let margen: CGFloat = 6

    private static func sirve(_ p: CGFloat) -> CGFloat { p.isFinite && p > 0 ? p : 1 }

    /// Las casillas de unas fotos con esas proporciones (ancho entre alto), en su orden.
    public static func reparto(_ proporciones: [CGFloat], en area: CGSize) -> [CGRect] {
        let n = proporciones.count
        guard n > 0 else { return [] }
        func celda(_ columnas: Int) -> CGSize { CGSize(width: area.width / CGFloat(columnas), height: area.height / CGFloat((n + columnas - 1) / columnas)) }
        func enseña(_ columnas: Int) -> CGFloat {
            proporciones.reduce(0) { let r = foto(en: CGRect(origin: .zero, size: celda(columnas)), proporcion: $1).size; return $0 + r.width * r.height }
        }
        var (columnas, mejor) = (1, -CGFloat.infinity)
        for c in 1...n { let e = enseña(c); if e > mejor { (columnas, mejor) = (c, e) } }
        let filas = (n + columnas - 1) / columnas, t = celda(columnas), ultima = n - (filas - 1) * columnas
        return (0..<n).map { i in
            let sangria = i / columnas == filas - 1 ? CGFloat(columnas - ultima) * t.width / 2 : 0
            return CGRect(x: sangria + CGFloat(i % columnas) * t.width, y: CGFloat(i / columnas) * t.height, width: t.width, height: t.height)
        }
    }

    /// La foto dentro de su casilla: tan grande como quepa sobre su nombre, y centrada.
    public static func foto(en c: CGRect, proporcion: CGFloat) -> CGRect {
        let p = sirve(proporcion), w = c.width - 2 * margen, h = c.height - 2 * margen - pie
        guard w > 0, h > 0 else { return CGRect(x: c.midX, y: c.midY, width: 0, height: 0) }
        let ancho = min(w, h * p), alto = ancho / p
        return CGRect(x: c.minX + margen + (w - ancho) / 2, y: c.minY + margen + (h - alto) / 2, width: ancho, height: alto)
    }
}
