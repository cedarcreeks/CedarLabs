import Foundation

/// Acercar y alejar por escalones (T088): los de Lightcraft, pero desde el aumento que hay de verdad. Lightcraft toma la foto entera como
/// si estuviera al 25 %, y en una que cabe al 60 % «acercar» la alejaba al 50.
public enum PasosZoom {
    /// 1 es el 100 %: un píxel de la foto por píxel de la pantalla.
    public static let escalones: [Double] = [0.25, 0.5, 1, 2, 4, 8, 16]
    /// Dos aumentos que difieren menos que esto son el mismo: el del visor llega redondeado.
    static let mismo = 1e-3

    public enum Destino: Equatable, Sendable { case aumento(Double), entera }

    /// Adónde se va desde `actual`; `nil`, a ninguna parte. `entera` es el aumento con el que la foto cabe: ahí acaba alejar cuando ya no
    /// quedan escalones, si eso es alejar.
    public static func siguiente(desde actual: Double, acercando: Bool, entera: Double) -> Destino? {
        guard actual.isFinite, actual > 0 else { return nil }
        if acercando { return escalones.first { $0 > actual * (1 + mismo) }.map { .aumento($0) } }
        if let abajo = escalones.last(where: { $0 < actual * (1 - mismo) }) { return .aumento(abajo) }
        return entera < actual * (1 - mismo) ? .entera : nil
    }
}

/// La rejilla de Studio (T088): cuántas columnas caben y qué foto hay encima o debajo de otra, pasando de un carrete al siguiente.
public enum Cuadricula {
    /// Las que pone SwiftUI con `GridItem(.adaptive(minimum:))`: todas las que caben a su ancho mínimo, y al menos una.
    public static func columnas(ancho: Double, minimo: Double, hueco: Double) -> Int {
        guard ancho.isFinite, ancho > 0, minimo > 0 else { return 1 }
        return max(1, Int(((ancho + hueco) / (minimo + hueco)).rounded(.down)))
    }

    /// La de encima o la de debajo. En una fila más corta, la última; al salir de un carrete, la fila de al lado del siguiente que tenga
    /// fotos; en la primera fila hacia arriba o en la última hacia abajo, `nil`.
    public static func vecina(de id: Int64, abajo: Bool, grupos: [[Int64]], columnas: Int) -> Int64? {
        let c = max(1, columnas)
        guard let g = grupos.firstIndex(where: { $0.contains(id) }), let i = grupos[g].firstIndex(of: id) else { return nil }
        let (fila, columna) = (i / c, i % c), ultima = (grupos[g].count - 1) / c
        if abajo ? fila < ultima : fila > 0 { return grupos[g][min((fila + (abajo ? 1 : -1)) * c + columna, grupos[g].count - 1)] }
        guard let otro = abajo ? grupos[(g + 1)...].first(where: { !$0.isEmpty }) : grupos[..<g].last(where: { !$0.isEmpty }) else { return nil }
        let desde = abajo ? 0 : (otro.count - 1) / c * c
        return otro[min(desde + columna, otro.count - 1)]
    }

    /// Los tamaños de las miniaturas, en puntos de ancho mínimo.
    public static let tamanos: [Double] = [120, 160, 200, 240, 280, 320]
    public static let tamanoInicial = 200.0
    /// El siguiente tamaño; en los extremos, el mismo. Uno guardado que ya no existe pasa al más cercano.
    public static func tamano(desde actual: Double, mayor: Bool) -> Double {
        let i = tamanos.indices.min { abs(tamanos[$0] - actual) < abs(tamanos[$1] - actual) } ?? 0
        return tamanos[min(max(i + (mayor ? 1 : -1), 0), tamanos.count - 1)]
    }
}
