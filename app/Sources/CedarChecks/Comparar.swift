import CedarKit
import CoreGraphics
import Foundation

/// T087: con qué foto se compara, por dónde pasan las flechas y dónde se mira en la otra, al azar contra su definición.
func comprobarComparar() {
    seccion("comparar (T087): la fija y la activa, y el mismo sitio en las dos")
    var g = SystemRandomNumberGenerator()
    func alAzar(_ n: Int) -> Int { Int.random(in: 0..<n, using: &g) }
    var rotas: [Int: String] = [:]
    func cumple(_ c: Bool, _ m: @autoclosure () -> String, linea: Int = #line) { if !c, rotas[linea] == nil { rotas[linea] = m() } }
    var solas = 0, parejas = 0, conElegidas = 0, ocultas = 0
    for _ in 0..<800 {
        let orden = (0..<(1 + alAzar(9))).map { foto(Int64($0 + 1), carrete: nil, numero: nil, MarcasFoto(marca: Marca.allCases[alAzar(3)], estrellas: alAzar(6))) }.shuffled(using: &g)
        let filtro = alAzar(3) == 0 ? FiltroFotos(estrellas: 1 + alAzar(3)) : FiltroFotos()
        let ids = orden.map(\.id), sitio = Dictionary(uniqueKeysWithValues: ids.enumerated().map { ($1, $0) })
        let activa = ids[alAzar(ids.count)], elegidas = Set(ids.filter { _ in alAzar(3) == 0 } + [activa])
        let vistas = orden.filter(filtro.pasa).map(\.id)
        // Con quién: la más cercana por detrás y, si no hay, por delante; entre las elegidas si hay otra, y si no entre las que se ven.
        let otras: [Int64] = (elegidas.count > 1 ? ids.filter(elegidas.contains) : vistas).filter { $0 != activa }
        let suya = sitio[activa]!
        let despues: Int64? = otras.first { sitio[$0]! > suya }, antes: Int64? = otras.last { sitio[$0]! < suya }
        let p = Pareja.empezar(activa: activa, elegidas: elegidas, orden: orden, filtro: filtro)
        cumple(p == (despues ?? antes).map { Pareja(fija: activa, activa: $0) }, "\(ids), activa \(activa), elegidas \(elegidas): \(String(describing: p))")
        guard var q = p else { solas += 1; continue }
        parejas += 1
        if elegidas.count > 1 { conElegidas += 1 }
        cumple(q.alReves.alReves == q && q.alReves.fija == q.activa, "al revés")
        // Hacia un lado hasta el final: todas las que se ven menos la fija, en orden, y ahí se queda.
        for atras in [false, true] {
            var (r, camino) = (q, [Int64]())
            for _ in 0..<(ids.count + 2) {
                let s = r.moviendo(atras: atras, orden: orden, filtro: filtro)
                cumple(s.fija == q.fija && s.activa != s.fija, "la derecha llega a la fija: \(s)")
                if s != r { camino.append(s.activa) }
                r = s
            }
            let a = sitio[q.activa]!, haciaAlla: [Int64] = atras ? vistas.reversed() : vistas
            let resto: [Int64] = haciaAlla.filter { $0 != q.fija && (atras ? sitio[$0]! < a : sitio[$0]! > a) }
            // Si la de la derecha está oculta y no queda ninguna a ese lado, va a la primera del otro.
            let alOtro: [Int64] = (atras ? vistas : vistas.reversed()).filter { $0 != q.fija && $0 != q.activa }
            let oculta = !vistas.contains(q.activa)
            if oculta { ocultas += 1 }
            let debe: [Int64] = resto.isEmpty && oculta ? Array(alOtro.prefix(1)) : resto
            cumple(camino == debe, "\(atras ? "←" : "→") desde \(q) en \(vistas): \(camino) y no \(resto)")
        }
        let mejor = q.quedarseConLaActiva(orden: orden, filtro: filtro)
        cumple(mejor.fija == q.activa && mejor.activa != mejor.fija, "«Ésta es mejor» deja \(mejor)")
        cumple(vistas.contains { $0 != q.activa } ? vistas.contains(mejor.activa) : mejor == q.alReves, "«Ésta es mejor» pasa a una que no se ve: \(mejor)")
        q = mejor
    }
    exige(solas > 20 && parejas > 400 && conElegidas > 100 && ocultas > 50, "casos: \(solas) solas, \(parejas) parejas, \(conElegidas) con elegidas, \(ocultas) ocultas")

    // El mismo sitio: dos fotos de cualquier tamaño y forma, a cualquier aumento.
    var pegadas = 0, centradas = 0, dentro = 0
    for _ in 0..<4000 {
        func lado() -> CGFloat { CGFloat(200 + alAzar(4000)) }
        let (a, b, hueco) = (CGSize(width: lado(), height: lado()), CGSize(width: lado(), height: lado()), CGSize(width: CGFloat(300 + alAzar(900)), height: CGFloat(300 + alAzar(900))))
        func cabe(_ d: CGSize) -> CGFloat { min(hueco.width / d.width, hueco.height / d.height) }
        let z = CGFloat.random(in: 0.1...4, using: &g), donde = CGPoint(x: CGFloat.random(in: 0...1, using: &g), y: CGFloat.random(in: 0...1, using: &g))
        let suyo = EncuadreVisor(centro: donde, aumento: z).origen(documento: a, hueco: hueco, aumento: z)
        let e = EncuadreVisor(visible: CGRect(origin: suyo, size: CGSize(width: hueco.width / z, height: hueco.height / z)), documento: a, aumento: z, ajustado: cabe(a))
        let o = e.origen(documento: b, hueco: hueco, aumento: z)
        for (c, vista, largo) in [(e.centro.x, (o.x, hueco.width / z), b.width), (e.centro.y, (o.y, hueco.height / z), b.height)] {
            let (desde, ancho) = vista
            if ancho >= largo {
                centradas += 1
                cumple(abs(desde + ancho / 2 - largo / 2) < 1e-6, "una que cabe no va centrada")
            } else {
                cumple(desde >= -1e-9 && desde + ancho <= largo + 1e-6, "se ve más allá del borde")
                let centro = (desde + ancho / 2) / largo
                if desde < 1e-9 || desde + ancho > largo - 1e-6 { pegadas += 1 } else {
                    dentro += 1
                    // A menos de un punto de pantalla.
                    cumple(abs(centro - c) * largo * z < 1, "el centro va a \(centro) y no a \(c)")
                }
            }
        }
        cumple(EncuadreVisor(visible: .zero, documento: a, aumento: cabe(a), ajustado: cabe(a)).aumento == nil, "ajustada, lleva aumento")
        cumple(e.aumento == z || abs(z / cabe(a) - 1) < 1e-3, "el aumento cambia: \(String(describing: e.aumento)) y no \(z)")
    }
    exige(pegadas > 300 && centradas > 300 && dentro > 300, "casos: \(pegadas) al borde, \(centradas) centradas, \(dentro) dentro")

    // «Ver las elegidas»: ninguna casilla se sale ni pisa a otra, y ningún otro número de columnas enseña más foto.
    func columnas(_ c: [CGRect]) -> Int { c.count { $0.minY == c[0].minY } }
    let ancha = CGSize(width: 1600, height: 800)
    for (p, n) in [([CGFloat](repeating: 2.0 / 3, count: 4), 4), ([CGFloat](repeating: 1.5, count: 4), 2), ([CGFloat](repeating: 1.5, count: 5), 3)] {
        exige(columnas(Teselas.reparto(p, en: ancha)) == n, "teselas: \(p) en \(columnas(Teselas.reparto(p, en: ancha))) columnas, y en Lightcraft \(n)")
    }
    var varias = 0
    for _ in 0..<600 {
        let n = 1 + alAzar(12), area = CGSize(width: CGFloat(300 + alAzar(2400)), height: CGFloat(250 + alAzar(1400)))
        let p = (0..<n).map { _ in alAzar(12) == 0 ? [CGFloat.nan, 0, -1, .infinity][alAzar(4)] : CGFloat.random(in: 0.3...3.5, using: &g) }
        let c = Teselas.reparto(p, en: area), todo = CGRect(origin: .zero, size: area).insetBy(dx: -0.01, dy: -0.01)
        cumple(c.count == n && c.allSatisfy(todo.contains), "teselas fuera de su sitio: \(c) en \(area)")
        for i in 0..<n { for j in 0..<i where c[i].insetBy(dx: 0.01, dy: 0.01).intersects(c[j].insetBy(dx: 0.01, dy: 0.01)) { cumple(false, "la \(i) pisa a la \(j): \(c)") } }
        for (i, r) in c.enumerated() {
            let f = Teselas.foto(en: r, proporcion: p[i])
            cumple(r.insetBy(dx: -0.01, dy: -0.01).contains(f) && f.maxY <= r.maxY - Teselas.pie + 0.01, "la foto se sale de su casilla, o tapa el nombre: \(f) en \(r)")
            if p[i].isFinite, p[i] > 0, f.width > 1 { cumple(abs(f.width / f.height / p[i] - 1) < 1e-6, "la foto se estira") }
        }
        // Lo que enseñan otras columnas, contado aparte.
        func total(_ k: Int) -> CGFloat {
            let filas = CGFloat((Double(n) / Double(k)).rounded(.up)), w = area.width / CGFloat(k) - 12, h = area.height / filas - 38
            guard w > 0, h > 0 else { return 0 }
            return p.reduce(0) { let q = $1.isFinite && $1 > 0 ? $1 : 1; let a = min(w, h * q); return $0 + a * a / q }
        }
        let k = columnas(c)
        if n > 2, k > 1, k < n { varias += 1 }
        cumple((1...n).allSatisfy { total($0) <= total(k) * (1 + 1e-9) }, "con \(n) fotos en \(area), \(k) columnas no es lo que más enseña")
    }
    exige(varias > 100, "teselas: sólo \(varias) repartos con varias filas y columnas")
    for (l, m) in rotas.sorted(by: { $0.key < $1.key }) { exige(false, "comparar, línea \(l): \(m)") }
}
