import CedarKit
import Foundation

/// Una foto de mentira para la lógica de elegir (T078): sólo cuentan su sitio y sus marcas.
func foto(_ id: Int64, carrete: Int64?, numero: Int64?, _ m: MarcasFoto) -> Foto {
    var o: [String: Any] = ["id": id, "versions": 0, "flag": m.marca.rawValue, "rating": m.estrellas, "photo": [
        "id": id, "path": "/x/\(id).jpg", "file_bytes": 1, "sha256": "aa", "width": 6240, "height": 4160, "channels": 3, "bits": 8,
        "format": "jpeg", "color_source": "srgb", "added_at": 7] as [String: Any]]
    if let carrete { o["roll_id"] = carrete }
    if let numero { o["number"] = numero }
    return try! JSONDecoder().decode(Foto.self, from: JSONSerialization.data(withJSONObject: o))
}

/// T078, M1 y M4: las teclas, y el filtro con marcas y movimientos al azar contra su definición, escrita aparte y foto a foto.
func comprobarElegir() {
    seccion("elegir (T078): las teclas de Lightcraft, y el filtro con marcas y movimientos al azar contra su definición")
    let teclas: [(String, UInt16, OrdenMarca?)] = [
        ("z", 6, .marca(.buena)), ("Z", 6, .marca(.buena)), ("x", 7, .marca(.descartada)), ("u", 32, .marca(.ninguna)),
        ("0", 29, .estrellas(0)), ("1", 18, .estrellas(1)), ("5", 23, .estrellas(5)), ("3", 85, .estrellas(3)),  // 85: el teclado numérico
        ("à", 29, .estrellas(0)), ("&", 18, .estrellas(1)), ("é", 19, .estrellas(2)), ("\"", 20, .estrellas(3)),  // un teclado francés
        ("'", 21, .estrellas(4)), ("(", 23, .estrellas(5)),
        ("6", 22, nil), ("9", 25, nil), ("a", 0, nil), ("", 49, nil), ("\u{F702}", 123, nil)]
    for (l, c, o) in teclas { exige(OrdenMarca.de(letra: l, codigo: c) == o, "la tecla «\(l)» (\(c)) da \(String(describing: OrdenMarca.de(letra: l, codigo: c)))") }
    let m3 = MarcasFoto(marca: .buena, estrellas: 3)
    exige(OrdenMarca.estrellas(5).aplicada(a: m3) == MarcasFoto(marca: .buena, estrellas: 5), "poner estrellas quita la marca")
    exige(OrdenMarca.marca(.ninguna).aplicada(a: m3) == MarcasFoto(marca: .ninguna, estrellas: 3), "quitar la marca quita las estrellas")
    exige(m3.frase == "Buena, 3 estrellas" && MarcasFoto().frase.isEmpty && MarcasFoto(estrellas: 1).frase == "1 estrella", "en palabras: «\(m3.frase)»")
    exige(FiltroFotos(marcas: [.buena, .ninguna], estrellas: 3).frase == "buenas o sin marca, con 3 estrellas o más"
          && FiltroFotos(estrellas: 5).frase == "con 5 estrellas" && FiltroFotos(marcas: Set(Marca.allCases)).frase == "todas", "el filtro, en palabras")
    exige(!FiltroFotos().activo && !FiltroFotos(marcas: Set(Marca.allCases)).activo && FiltroFotos(marcas: [.ninguna]).activo && FiltroFotos(estrellas: 1).activo,
          "cuándo hay filtro")

    var g = SystemRandomNumberGenerator()
    func alAzar(_ n: Int) -> Int { Int.random(in: 0..<n, using: &g) }
    func marcasAlAzar() -> MarcasFoto { MarcasFoto(marca: Marca.allCases[alAzar(3)], estrellas: alAzar(6)) }
    /// Por paso, sin contar cada uno como una comprobación: el primero que falla de cada línea.
    var rotas: [Int: String] = [:]
    func cumple(_ c: Bool, _ m: @autoclosure () -> String, linea: Int = #line) { if !c, rotas[linea] == nil { rotas[linea] = m() } }
    var pasos = 0, ocultadas = 0, vueltas = 0, sinNinguna = 0, avances = 0, extremos = 0
    for _ in 0..<600 {
        let carretes = Array([Int64(11), 5, 8].shuffled(using: &g).prefix(alAzar(4)))
        var fotos: [Foto] = (0..<alAzar(24)).map { k in
            let r = carretes.isEmpty || alAzar(4) == 0 ? nil : carretes[alAzar(carretes.count)]
            return foto(Int64(k + 1), carrete: r, numero: r == nil || alAzar(8) == 0 ? nil : Int64(alAzar(12)), marcasAlAzar())
        }.shuffled(using: &g)
        /// El orden, por su definición: una foto va antes que otra si su carrete va antes; en el mismo, por número (sin número, al
        /// final) y después por la que entró antes; las sueltas, al final y como están en la biblioteca.
        func esperado() -> [Int64] {
            fotos.enumerated().sorted { a, b in
                let (x, y) = (a.element, b.element)
                let (i, j) = (x.roll_id.flatMap { carretes.firstIndex(of: $0) } ?? 99, y.roll_id.flatMap { carretes.firstIndex(of: $0) } ?? 99)
                if i != j { return i < j }
                if i == 99 { return a.offset < b.offset }
                switch (x.number, y.number) {
                case let (p?, q?) where p != q: return p < q
                case (_?, nil): return true
                case (nil, _?): return false
                default: return x.id < y.id
                }
            }.map(\.element.id)
        }
        var filtro = FiltroFotos(), e = Eleccion(activa: nil, elegidas: [])
        func seVe(_ id: Int64) -> Bool {
            let f = fotos.first { $0.id == id }!
            var deEsas = filtro.marcas.isEmpty
            for x in filtro.marcas where x == f.flag { deEsas = true }
            return deEsas && !(f.rating < filtro.estrellas)
        }
        cumple(Eleccion.orden(fotos, carretes: carretes).map(\.id) == esperado(), "el orden: \(Eleccion.orden(fotos, carretes: carretes).map(\.id)), y es \(esperado())")
        for _ in 0..<25 {
            pasos += 1
            let orden = Eleccion.orden(fotos, carretes: carretes), ids = esperado()
            var marcadas: [Int64] = [], avanzar = false, seMovio = false
            // Se quitó la que se veía con todas ocultas (T090): no queda ninguna activa.
            if ids.filter(seVe).isEmpty, alAzar(2) == 0 { e = Eleccion(activa: nil, elegidas: []) }
            let antes = e, sinActiva = e.activa == nil
            switch alAzar(5) {
            case 0:  // otro filtro
                filtro = FiltroFotos(marcas: Set(Marca.allCases.filter { _ in alAzar(2) == 0 }), estrellas: alAzar(3) == 0 ? alAzar(6) : 0)
            case 1:  // ← o →
                let atras = alAzar(2) == 0, visibles = ids.filter(seVe)
                let va = e.moviendo(atras: atras, orden: orden, filtro: filtro)
                let quiere: Int64?
                if let a = e.activa, let i = ids.firstIndex(of: a) {
                    let (antesDe, despues) = (ids[..<i].filter(seVe), ids[(i + 1)...].filter(seVe))
                    quiere = (atras ? antesDe.last : despues.first) ?? (seVe(a) ? a : (atras ? despues.first : antesDe.last))
                    if quiere == a { extremos += 1 }
                } else { quiere = atras ? visibles.last : visibles.first }
                cumple(va == quiere, "\(atras ? "←" : "→") desde \(String(describing: e.activa)) va a \(String(describing: va)) y es \(String(describing: quiere)); se ven \(visibles)")
                if let va {
                    e.activa = va
                    if !e.elegidas.contains(va) { e.elegidas = [va] }
                }
                seMovio = true
            case 2:  // ⌘clic en una que se ve
                if let c = ids.filter(seVe).randomElement(using: &g) { e.elegidas.insert(c); e.activa = c }
                seMovio = true
            default:  // una tecla de marcar, a las elegidas o a una sola; con ⇧, además se avanza
                guard !ids.isEmpty else { continue }
                marcadas = e.elegidas.isEmpty || alAzar(3) == 0 ? [e.activa ?? ids[0]] : ids.filter(e.elegidas.contains)
                avanzar = alAzar(2) == 0
                let o: OrdenMarca = alAzar(2) == 0 ? .marca(Marca.allCases[alAzar(3)]) : .estrellas(alAzar(6))
                fotos = fotos.map { f in marcadas.contains(f.id) ? foto(f.id, carrete: f.roll_id, numero: f.number, o.aplicada(a: f.marcas)) : f }
            }
            if !seMovio { e = e.alCambiar(marcadas: marcadas, avanzar: avanzar, orden: Eleccion.orden(fotos, carretes: carretes), filtro: filtro) }

            let visibles = ids.filter(seVe)
            cumple(fotos.filter(filtro.pasa).map(\.id).sorted() == visibles.sorted(), "se ven otras: \(filtro)")
            cumple(e.elegidas.allSatisfy(seVe), "elegidas que no se ven: \(e.elegidas), se ven \(visibles)")
            guard let a = e.activa else {
                cumple(visibles.isEmpty, "se ven \(visibles) y no hay ninguna activa")
                continue
            }
            if sinActiva, !seMovio {
                vueltas += 1
                cumple(a == visibles.first, "sin activa, al verse \(visibles) pasa a \(a)")
            }
            if visibles.isEmpty {
                sinNinguna += 1
                cumple(a == antes.activa && e.elegidas.isEmpty, "sin ninguna a la vista, la activa pasó de \(String(describing: antes.activa)) a \(a)")
                continue
            }
            cumple(seVe(a) && e.elegidas.contains(a), "la activa \(a) no se ve o no está elegida: \(e.elegidas), se ven \(visibles)")
            guard !seMovio, let b = antes.activa else { continue }
            if avanzar || !seVe(b) {
                let ultima = ids.lastIndex { marcadas.contains($0) } ?? ids.firstIndex(of: b)!
                if let sig = ids[(ultima + 1)...].first(where: seVe) {
                    cumple(a == sig, "tras marcar \(marcadas) va a \(a), y la siguiente es \(sig)")
                    avances += 1
                } else { cumple(seVe(b) ? a == b : a == visibles.last { ids.firstIndex(of: $0)! <= ultima }, "al final va a \(a): \(visibles)") }
                if !seVe(b) { ocultadas += 1 }
            } else { cumple(a == b, "la activa se ve y cambió de \(b) a \(a)") }
        }
    }
    for (l, m) in rotas.sorted(by: { $0.key < $1.key }) { exige(false, m, linea: l) }
    exige(rotas.isEmpty, "\(rotas.count) propiedades rotas")
    exige(pasos > 10_000 && ocultadas > 500 && sinNinguna > 300 && vueltas > 100 && avances > 1_000 && extremos > 100,
          "el azar no llegó a los casos: \(pasos) pasos, \(ocultadas) ocultadas, \(sinNinguna) sin ninguna, \(vueltas) vueltas a tener activa, \(avances) avances, \(extremos) extremos")
    print("  \(pasos) pasos: \(ocultadas) veces se ocultó la activa, \(sinNinguna) sin ninguna a la vista, \(avances) avances, \(extremos) en un extremo")
}

/// T078, M2 y M7: por la biblioteca de verdad, todas o ninguna; y con 2.000 fotos, marcar una y rehacer lo que se ve.
func comprobarMarcasEnLaBiblioteca() async {
    seccion("las marcas en la biblioteca (T078): todas o ninguna, siguen al reabrir, y con 2.000 fotos no se nota")
    do {
        let ruta = tmp.appendingPathComponent("t078.sqlite").path
        var ids: [Int64] = []
        do {
            let b = try BibliotecaMotor(ruta: ruta)
            for n in ["srgb_q90.jpg", "meta_camara.jpg", "p3_16.tif"] {
                ids.append(try b.anadir(try SesionMotor(ruta: fixtures.appendingPathComponent(n).path)).id)
            }
            let r = try b.marcar([(ids[2], .init(marca: .descartada)), (ids[0], .init(marca: .buena, estrellas: 4))])
            exige(r.map(\.id) == [ids[2], ids[0]] && r[1].marcas == .init(marca: .buena, estrellas: 4), "marcar devuelve \(r.map(\.marcas))")
            do {
                _ = try b.marcar([(ids[1], .init(marca: .buena)), (999, .init())])
                exige(false, "marcó una foto que no existe")
            } catch { exige("\(error)".contains("999"), "el error no dice cuál: \(error)") }
            do {
                _ = try b.marcar([(ids[1], .init(marca: .buena, estrellas: 6))])
                exige(false, "seis estrellas")
            } catch { exige("\(error)".contains("0 a 5"), "el error no dice por qué: \(error)") }
        }
        let fotos = try BibliotecaMotor(ruta: ruta).fotos()
        let esperadas: [MarcasFoto] = [.init(marca: .buena, estrellas: 4), .init(), .init(marca: .descartada)]
        exige(fotos.map(\.marcas) == esperadas, "al reabrir: \(fotos.map(\.marcas))")

        // 2.000 fotos en 20 carretes: la marca se guarda de verdad (en una de las tres), y la lista es la grande.
        let b = try BibliotecaMotor(ruta: ruta), carretes = (1...20).map(Int64.init)
        var muchas = (1...2_000).map { k in
            foto(Int64(k), carrete: k % 10 == 0 ? nil : Int64(k % 20 + 1), numero: Int64(k % 100), .init(marca: Marca.allCases[k % 3], estrellas: k % 6))
        }
        let filtro = FiltroFotos(marcas: [.buena, .ninguna], estrellas: 1)
        var tiempos: [Double] = [], e = Eleccion(activa: 1, elegidas: [1])
        let reloj = ContinuousClock()
        for k in 0..<200 {
            let o: OrdenMarca = k % 2 == 0 ? .marca(.descartada) : .estrellas(3)
            let t = try reloj.measure {
                let a = e.activa ?? 1
                _ = try b.marcar([(ids[k % 3], o.aplicada(a: .init()))])
                let i = muchas.firstIndex { $0.id == a }!
                let nueva = foto(a, carrete: muchas[i].roll_id, numero: muchas[i].number, o.aplicada(a: muchas[i].marcas))
                muchas = muchas.map { $0.id == a ? nueva : $0 }
                let orden = Eleccion.orden(muchas, carretes: carretes)
                e = e.alCambiar(marcadas: [a], avanzar: true, orden: orden, filtro: filtro)
                _ = orden.filter(filtro.pasa)
            }
            tiempos.append(Double(t.components.attoseconds) / 1e15 + Double(t.components.seconds) * 1000)
        }
        tiempos.sort()
        let p95 = tiempos[Int(Double(tiempos.count) * 0.95)]
        print(String(format: "  marcar una de 2.000 y rehacer lo que se ve: mediana %.1f ms, p95 %.1f ms", tiempos[tiempos.count / 2], p95))
        exige(p95 <= 33, "marcar una de 2.000 tarda \(p95) ms (p95)")
    } catch { exige(false, "\(error)") }
}
