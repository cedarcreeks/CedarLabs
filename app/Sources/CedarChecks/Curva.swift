import CedarKit
import Foundation

/// Azar que se repite: la misma semilla da los mismos pasos, y un fallo se puede volver a ver.
private struct Azar: RandomNumberGenerator {
    var s: UInt64
    mutating func next() -> UInt64 {
        s &+= 0x9E37_79B9_7F4A_7C15
        var z = s
        z = (z ^ (z >> 30)) &* 0xBF58_476D_1CE4_E5B9
        z = (z ^ (z >> 27)) &* 0x94D0_49BB_1331_11EB
        return z ^ (z >> 31)
    }
}

/// T080: los puntos de la curva por CedarKit. Que lo dibujado es lo que se aplica y que las órdenes son las de Lightcraft lo juzga el
/// motor (`tests/curva.rs`); aquí, que ningún gesto rompa la curva, y que lo que se pone sea lo que se lee.
func comprobarCurva() {
    seccion("curva (T080): 100.000 gestos al azar, ida y vuelta con el motor, lo que entra y lo que cuesta")
    do {
        let semilla = UInt64.random(in: 0...UInt64.max)
        var g = Azar(s: semilla), p = PuntosCurva([]), malos: [String] = [], hechos = [0, 0, 0, 0], muestras: [PuntosCurva] = []
        func azar(_ r: ClosedRange<Double>) -> Double { Double.random(in: r, using: &g) }
        for paso in 0..<100_000 {
            let antes = p, i = Int.random(in: 0..<p.puntos.count, using: &g), que = Int.random(in: 0..<10, using: &g)
            var bien = true
            switch que {
            case 0..<3:
                let q = PuntoCurva(azar(-0.2...1.2), azar(-0.2...1.2))
                if let k = p.poner(q) {
                    hechos[0] += 1
                    bien = p.puntos.count == antes.puntos.count + 1 && p.puntos[k] == PuntoCurva(min(max(q.x, 0), 1), min(max(q.y, 0), 1))
                } else { bien = p == antes && antes.puntos.contains { abs($0.x - min(max(q.x, 0), 1)) < PuntosCurva.hueco } }
            case 3..<7:
                p.mover(i, a: PuntoCurva(azar(-0.5...1.5), azar(-0.5...1.5)))
                hechos[1] += 1
                bien = p.puntos.count == antes.puntos.count && p.puntos.indices.allSatisfy { $0 == i || p.puntos[$0] == antes.puntos[$0] }
            case 7..<9:
                let n = Bool.random(using: &g) ? 10.0 : 1.0, dir = Int.random(in: 0..<4, using: &g)
                p.empujar(i, dx: [-n, n, 0, 0][dir], dy: [0, 0, -n, n][dir])
                hechos[2] += 1
                bien = p.puntos.count == antes.puntos.count && (dir > 1 ? p.puntos[i].x == antes.puntos[i].x : p.puntos[i].y == antes.puntos[i].y)
            default:
                p.quitar(i)
                hechos[3] += 1
                bien = antes.esExtremo(i) ? p.puntos.count == antes.puntos.count && p.puntos[i] == (i == 0 ? PuntoCurva(0, 0) : PuntoCurva(1, 1))
                    : p.puntos.count == antes.puntos.count - 1
            }
            let v = p.puntos
            let sana = v.count >= 2 && v.allSatisfy { (0...1).contains($0.x) && (0...1).contains($0.y) }
                && zip(v, v.dropFirst()).allSatisfy { $1.x - $0.x >= PuntosCurva.hueco - 1e-12 }
            if !(bien && sana), malos.count < 3 { malos.append("paso \(paso), gesto \(que) en \(i): \(antes.puntos) → \(v)") }
            if paso % 400 == 0 { muestras.append(p) }
        }
        exige(malos.isEmpty && hechos.allSatisfy { $0 > 5000 }, "semilla \(semilla), gestos \(hechos): \(malos)")

        // Con los topes a la vista: los vecinos, el cuadro y el número entero de las flechas.
        var q = PuntosCurva([PuntoCurva(0, 0), PuntoCurva(0.5, 0.5), PuntoCurva(1, 1)])
        q.mover(1, a: PuntoCurva(7, -3))
        exige(q.puntos[1] == PuntoCurva(1 - PuntosCurva.hueco, 0), "un punto pasó por encima de su vecino: \(q.puntos)")
        q.mover(1, a: PuntoCurva(0.4999, 0.2501))
        q.empujar(1, dx: 0, dy: 1)
        exige(q.puntos[1].x == 0.4999 && abs(q.puntos[1].y * 255 - 65) < 1e-9, "una flecha hacia arriba deja \(q.puntos[1]), no 65/255")
        q.empujar(1, dx: -10, dy: 0)
        exige(abs(q.puntos[1].x * 255 - 117) < 1e-9, "⇧← deja \(q.puntos[1].x * 255), no 117")
        exige(q.cerca(de: PuntoCurva(117.0 / 255 + 0.04, 65.0 / 255), lado: 200, radio: 10) == 1 && q.cerca(de: PuntoCurva(117.0 / 255 + 0.06, 65.0 / 255), lado: 200, radio: 10) == nil,
              "a 8 puntos de pantalla se coge y a 12 no")
        exige(q.delTono(0.48) == 1 && q.delTono(0.52) == nil, "el tono de un punto llega a tres centésimas")
        var nada = q
        for roto in [PuntoCurva(.nan, 0.5), PuntoCurva(0.3, .nan)] {
            nada.mover(1, a: roto)
            exige(nada.poner(roto) == nil && nada == q, "un número roto entró en la curva: \(nada.puntos)")
        }

        // Lo que se pone es lo que se lee, en los cuatro canales; una recta, como sin tocar.
        let neutro = try DocumentoRevelado.neutro()
        var peor = 0.0, tiempos: [Double] = [], rectas = 0
        for (k, m) in muestras.enumerated() {
            let canal = CanalCurva.allCases[k % 4], t0 = DispatchTime.now().uptimeNanoseconds
            let d = try neutro.conCurva(canal, m), v = try d.vistaCurva()
            tiempos.append(Double(DispatchTime.now().uptimeNanoseconds - t0) / 1e6)
            guard let c = v.canal(canal) else { exige(false, "falta el canal \(canal)"); continue }
            if d == neutro { rectas += 1; continue }
            exige(c.puntos.count == m.puntos.count, "\(canal): \(m.puntos.count) puntos y se leen \(c.puntos.count)")
            peor = max(peor, zip(c.puntos, m.puntos).map { max(abs($0.x - $1.x), abs($0.y - $1.y)) }.max() ?? 1)
            // la línea pasa por ellos, a lo que da de sí la tabla de 1024 que aplica el revelado: lo que sube la curva en un escalón suyo
            // (el triple de la recta entre dos puntos, como mucho)
            let cuesta = zip(m.puntos, m.puntos.dropFirst()).map { abs($1.y - $0.y) / ($1.x - $0.x) }
            for (n, x) in m.puntos.enumerated() {
                let lejos = abs(VistaCurva.valor(c.linea, en: x.x) - x.y)
                let cabe = 0.2 / 255 + 3 / 1023 * max(n > 0 ? cuesta[n - 1] : 0, n < cuesta.count ? cuesta[n] : 0)
                exige(lejos <= cabe, "\(canal): la línea pasa a \(lejos * 255) códigos de su punto \(x), y la tabla da \(cabe * 255)")
            }
            exige(try d.conCurvaRecta(canal) == neutro && d.conCurvaRecta() == neutro, "\(canal): quitarla no deja la foto como estaba")
        }
        exige(peor < 1e-9, "un punto cambia \(peor) al pasar por el motor")
        exige(try neutro.conCurva(.general, PuntosCurva([PuntoCurva(0, 0), PuntoCurva(0.3, 0.3), PuntoCurva(1, 1)])) == neutro, "una recta no es no tener curva")
        // «Quitar las cuatro» son las de puntos: las zonas, que tienen sus deslizadores, se quedan.
        let zonas = try neutro.fijando("curve.lights", 30), conZonas = try zonas.conCurva(.rojo, muestras[3]).conCurva(.general, muestras[7])
        exige(try conZonas.conCurvaRecta() == zonas && conZonas.conCurvaRecta(.rojo).vistaCurva().canal(.general)?.puntos.count == muestras[7].puntos.count, "quitar las cuatro toca las zonas, o quitar una, otra")
        exige(try zonas.vistaCurva().zonas != nil && neutro.vistaCurva().zonas == nil, "la línea de las zonas sale cuando no toca")
        for h in CurvaHecha.allCases {
            exige(try neutro.conCurvaHecha(h).vistaCurva().hecha == h.rawValue, "«\(h.nombre)» no se reconoce")
        }
        tiempos.sort()
        exige(tiempos[tiempos.count * 95 / 100] <= 5, "mover un punto cuesta \(tiempos[tiempos.count * 95 / 100]) ms (p95), y el tope son 5")

        // Un negativo en blanco y negro: la general y ninguna más, y el motor lo dice.
        let bn = try neutro.conMaterial("negative_bw")
        let ofrecidos = try bn.vistaCurva().ofrecidos
        exige(ofrecidos == [.general], "un negativo en blanco y negro ofrece \(ofrecidos)")
        exige((try? bn.conCurva(.azul, PuntosCurva([PuntoCurva(0, 0), PuntoCurva(0.5, 0.6), PuntoCurva(1, 1)]))) == nil, "y deja teñirlo")

        // Lo que entra: en una rampa de grises, en cada sitio su gris, y el histograma los cuenta todos.
        let (w, h) = (256, 64)
        let px = (0..<w * h).flatMap { i -> [UInt16] in [UInt16](repeating: UInt16(i % w * 257), count: 3) + [65535] }
        let url = FileManager.default.temporaryDirectory.appendingPathComponent("curva-\(UUID().uuidString).tif")
        defer { try? FileManager.default.removeItem(at: url) }
        try escribirTiff16(px, w, h, en: url)
        let s = try SesionMotor(ruta: url.path)
        for x in [0.1, 0.35, 0.6, 0.9] {
            let v = try s.entradaDeLaCurva(.general, en: neutro, x: x, y: 0.5)
            exige(abs(v - x) < 2.5 / 255, "en \(x) entra \(v)")
        }
        let cuentas = try s.histogramaDeLaCurva(.general, en: neutro)
        exige(cuentas.count == 256 && cuentas.reduce(0, +) == UInt32(w * h) && cuentas.dropFirst(8).dropLast(8).allSatisfy { $0 > 0 }, "el histograma de una rampa: \(cuentas.reduce(0, +)) píxeles")
        let subida = try neutro.conCurva(.general, PuntosCurva([PuntoCurva(0, 0), PuntoCurva(0.4, 0.7), PuntoCurva(1, 1)]))
        exige(try s.histogramaDeLaCurva(.general, en: subida) == cuentas && s.histogramaDeLaCurva(.azul, en: subida) != cuentas, "la general no cuenta en lo que entra en la suya, y sí en la del azul")
        let azul = try s.entradaDeLaCurva(.azul, en: subida, x: 0.4, y: 0.5)
        exige(abs(azul - 0.7) < 2.5 / 255, "en la del azul, lo que la general llevó a 0,7 entra por \(azul)")
        print(String(format: "    %d gestos (%d puestos, %d movidos, %d flechas, %d quitados); mover un punto, %.2f ms de mediana y %.2f de p95; %d rectas de %d", hechos.reduce(0, +), hechos[0], hechos[1],
                     hechos[2], hechos[3], tiempos[tiempos.count / 2], tiempos[tiempos.count * 95 / 100], rectas, muestras.count))
    } catch { exige(false, "curva: \(error)") }
}
