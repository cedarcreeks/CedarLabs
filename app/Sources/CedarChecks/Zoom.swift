import CedarKit
import Foundation

/// T088: el zoom por escalones y moverse por la rejilla de Studio, al azar contra su definición.
func comprobarZoomYRejilla() {
    seccion("zoom y rejilla (T088): escalones, arriba y abajo")
    var g = SystemRandomNumberGenerator()
    var rotas: [Int: String] = [:]
    func cumple(_ c: Bool, _ m: @autoclosure () -> String, linea: Int = #line) { if !c, rotas[linea] == nil { rotas[linea] = m() } }

    func aumento(_ d: PasosZoom.Destino?, _ entera: Double) -> Double? {
        switch d { case let .aumento(a): a; case .entera: entera; case nil: nil }
    }
    var enteras = 0, quietas = 0
    for _ in 0..<20_000 {
        let entera = exp(Double.random(in: log(0.02)...log(16), using: &g))
        let a = Bool.random(using: &g) ? entera : exp(Double.random(in: log(0.02)...log(16), using: &g))
        let mas = PasosZoom.siguiente(desde: a, acercando: true, entera: entera), menos = PasosZoom.siguiente(desde: a, acercando: false, entera: entera)
        if let m = aumento(mas, entera) {
            cumple(m > a && !PasosZoom.escalones.contains { $0 > a * 1.002 && $0 < m }, "acercar desde \(a) va a \(m)")
        } else { cumple(a > 15.9, "desde \(a) no acerca") }
        if let m = aumento(menos, entera) {
            cumple(m < a, "alejar desde \(a) va a \(m)")
            if menos == .entera { enteras += 1; cumple(a <= 0.2503, "a la foto entera desde \(a)") }
            else { cumple(!PasosZoom.escalones.contains { $0 < a * 0.998 && $0 > m }, "alejar desde \(a) se salta un escalón: \(m)") }
        } else { quietas += 1; cumple(a <= 0.2503 && entera >= a * 0.998, "desde \(a) (entera \(entera)) no aleja") }
    }
    exige(enteras > 500 && quietas > 500, "zoom: \(enteras) a la foto entera y \(quietas) sin moverse")
    // Desde la foto entera al 60 %: al 100, como en su nombre. Y en cada escalón, el siguiente, aunque el visor lo dé redondeado.
    exige(PasosZoom.siguiente(desde: 0.6, acercando: true, entera: 0.6) == .aumento(1), "desde la foto entera al 60 % no acerca al 100")
    for (i, e) in PasosZoom.escalones.enumerated().dropLast() {
        for r in [1 - 1e-6, 1, 1 + 1e-6] {
            exige(PasosZoom.siguiente(desde: e * r, acercando: true, entera: 0.1) == .aumento(PasosZoom.escalones[i + 1]), "desde el \(e) no pasa al siguiente")
        }
    }

    // La rejilla, colocada de verdad: la de debajo es la primera fila que hay más abajo, y ahí, la de la misma columna o la última.
    var saltos = 0, cortas = 0, bordes = 0
    for _ in 0..<3_000 {
        var n: Int64 = 0
        let grupos = (0..<Int.random(in: 1...5, using: &g)).map { _ in (0..<Int.random(in: 0...11, using: &g)).map { _ in n += 1; return n } }
        let c = Int.random(in: 1...6, using: &g)
        guard n > 0 else { continue }
        var sitio: [Int64: (fila: Int, columna: Int, grupo: Int)] = [:], fila = 0
        for (k, ids) in grupos.enumerated() where !ids.isEmpty {
            for (i, id) in ids.enumerated() { sitio[id] = (fila + i / c, i % c, k) }
            fila += (ids.count + c - 1) / c
        }
        for id in 1...n {
            let s = sitio[id]!
            for abajo in [false, true] {
                let suFila = sitio.filter { $0.value.fila == s.fila + (abajo ? 1 : -1) }
                let debe = (suFila.first { $0.value.columna == s.columna } ?? suFila.max { $0.value.columna < $1.value.columna })?.key
                let va = Cuadricula.vecina(de: id, abajo: abajo, grupos: grupos, columnas: c)
                cumple(va == debe, "\(abajo ? "↓" : "↑") desde \(id) con \(c) columnas en \(grupos): \(String(describing: va)) y no \(String(describing: debe))")
                if let d = debe {
                    if sitio[d]!.grupo != s.grupo { saltos += 1 }
                    if sitio[d]!.columna != s.columna { cortas += 1 }
                } else { bordes += 1 }
            }
        }
    }
    exige(saltos > 1000 && cortas > 1000 && bordes > 1000, "rejilla: \(saltos) saltos de carrete, \(cortas) filas cortas, \(bordes) bordes")
    exige(Cuadricula.vecina(de: 99, abajo: true, grupos: [[1, 2]], columnas: 2) == nil, "una foto que no está tiene vecina")
    for ancho in stride(from: 50.0, through: 3000, by: 7) {
        for t in Cuadricula.tamanos {
            let c = Double(Cuadricula.columnas(ancho: ancho, minimo: t, hueco: 14))
            cumple(c >= 1 && (c == 1 || c * t + (c - 1) * 14 <= ancho) && (c + 1) * t + c * 14 > ancho, "\(c) columnas de \(t) en \(ancho)")
        }
    }
    let t = Cuadricula.tamanos
    exige(t.contains(Cuadricula.tamanoInicial) && Cuadricula.tamano(desde: t[0], mayor: false) == t[0] && Cuadricula.tamano(desde: t.last!, mayor: true) == t.last!
          && zip(t, t.dropFirst()).allSatisfy { Cuadricula.tamano(desde: $0, mayor: true) == $1 && Cuadricula.tamano(desde: $1, mayor: false) == $0 }, "los tamaños no van y vuelven")
    exige(rotas.isEmpty, rotas.values.joined(separator: " | "))
}
