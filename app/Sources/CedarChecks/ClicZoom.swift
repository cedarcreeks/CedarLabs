import CedarKit
import CoreGraphics
import Foundation

/// T092: el clic que acerca, la mano y el marco del navegador, al azar contra su definición.
func comprobarClicZoom() {
    seccion("acercar con un clic (T092): el punto pulsado se queda bajo el puntero, nunca se aleja, y el marco es lo que se ve")
    var g = SystemRandomNumberGenerator()
    func r(_ a: Double, _ b: Double) -> Double { Double.random(in: a...b, using: &g) }
    var rota: String?, acercan = 0, enElBorde = 0, enteras = 0, marcos = 0
    for _ in 0..<20_000 {
        let d = CGSize(width: r(5, 6000), height: r(5, 6000)), h = CGSize(width: r(50, 2500), height: r(50, 1500))
        let entera = min(h.width / d.width, h.height / d.height)
        guard entera < 15.9 else { continue }
        // Desde la foto entera: siempre acerca.
        guard case let .aumento(a)? = ClicZoom.destino(desde: entera, entera: entera) else { rota = rota ?? "entera al \(entera), un clic no acerca"; continue }
        if a <= entera || (entera < 0.99 && a != 1) { rota = rota ?? "entera al \(entera), un clic lleva al \(a)" }
        acercan += 1
        // Ampliada, un clic la deja entera.
        if ClicZoom.destino(desde: a, entera: entera) != .entera { rota = rota ?? "ampliada al \(a), un clic no la deja entera" }
        // El punto pulsado, dentro de la foto entera y centrada.
        let v0 = CGRect(x: (d.width - h.width / entera) / 2, y: (d.height - h.height / entera) / 2, width: h.width / entera, height: h.height / entera)
        let p = CGPoint(x: r(0, d.width), y: r(0, d.height)), q = CGPoint(x: (p.x - v0.minX) * entera, y: (p.y - v0.minY) * entera)
        let o = ClicZoom.origen(punto: p, en: q, documento: d, hueco: h, aumento: a), v = CGSize(width: h.width / a, height: h.height / a)
        for (que, p, q, o, v, largo) in [("x", p.x, q.x, o.x, v.width, d.width), ("y", p.y, q.y, o.y, v.height, d.height)] {
            if v >= largo {
                if abs(o - (largo - v) / 2) > 1e-6 { rota = rota ?? "\(que): cabe y no va centrada" }
                continue
            }
            if o < -1e-6 || o + v > largo + 1e-6 { rota = rota ?? "\(que): enseña más allá del borde: \(o) + \(v) de \(largo)" }
            let queda = (p - o) * a
            if abs(queda - q) > 1e-3 {
                // Sólo si ahí no hay más foto.
                if abs(o) > 1e-6, abs(o + v - largo) > 1e-6 { rota = rota ?? "\(que): el punto pulsado pasa de \(q) a \(queda)" }
                enElBorde += 1
            }
        }
        // El marco, por su definición: la parte de la foto que se ve.
        let m = ClicZoom.marco(visible: CGRect(origin: o, size: v), documento: d)
        if v.width >= d.width, v.height >= d.height { if m != nil { rota = rota ?? "se ve entera y hay marco" }; enteras += 1 } else if let m {
            marcos += 1
            let quiere = CGRect(x: max(o.x, 0) / d.width, y: max(o.y, 0) / d.height, width: min(v.width, d.width) / d.width, height: min(v.height, d.height) / d.height)
            if abs(m.minX - quiere.minX) + abs(m.minY - quiere.minY) + abs(m.width - quiere.width) + abs(m.height - quiere.height) > 1e-6 { rota = rota ?? "el marco es \(m) y se ve \(quiere)" }
        } else if v.width < d.width - 1 || v.height < d.height - 1 { rota = rota ?? "no se ve entera y no hay marco: \(v) de \(d)" }
    }
    exige(rota == nil, rota ?? "")
    exige(acercan > 10_000 && enElBorde > 500 && marcos > 5_000, "el azar no llegó: \(acercan) acercan, \(enElBorde) en el borde, \(marcos) marcos, \(enteras) enteras")
    exige(ClicZoom.destino(desde: 0.1, entera: 0.4) == .aumento(1), "más pequeña que entera, un clic no va al 100 %")
    exige(ClicZoom.destino(desde: 3, entera: 3) == .aumento(4), "una foto pequeña, entera al 300 %, no va al 400 %")
    exige(ClicZoom.destino(desde: 16, entera: 16) == nil && ClicZoom.destino(desde: .nan, entera: 1) == nil && ClicZoom.destino(desde: 1, entera: 0) == nil, "en el tope o sin medida, va a alguna parte")

    var mano = ManoPrestada()
    exige(!mano.puesta && !mano.sube(1), "sin bajar, está puesta")
    mano.baja(10); mano.baja(12)
    exige(mano.puesta && !mano.sube(12.1) && !mano.puesta, "la repetición de la tecla cuenta como otra bajada")
    mano.baja(20)
    exige(mano.sube(20.4), "0,4 s no es un toque")
    mano.baja(30); mano.usar()
    exige(!mano.sube(30.1), "usada, cuenta como un toque")
    mano.baja(40)
    exige(mano.sube(40.1), "lo de antes se queda usado")
    mano.baja(50); mano.soltar()
    exige(!mano.puesta && !mano.sube(50.1), "soltada, sigue puesta")
}
