import CedarKit
import Foundation

/// Las proporciones propias (T099): lo que acepta la hoja es lo que acepta el motor, y la lista aguanta una entrada rota.
func comprobarProporcionesPropias() {
    seccion("proporciones de recorte propias (T099)")
    do {
        let lista = try ProporcionRecorte.lista(), neutro = try DocumentoRevelado.neutro()
        // K1: contra el motor, con los bordes dentro.
        let v: [Double] = [0, 0.001, 0.0049, 0.005, 0.0051, 0.01, 0.05, 0.1, 0.149, 0.15, 0.5, 1, 1.19, 2, 2.39, 3, 9, 16, 19.99, 20, 20.01, 100, 399.9, 400, 1080, 1350, 42_949_672, 42_949_673, 1e9]
        var distintas: [String] = [], valen = 0
        for x in v {
            for y in v {
                // Una foto grande: el recorte más pequeño que admite el motor es otra regla.
                let motor = (try? neutro.recortando("crop.aspect", "{\"aspect\": [\(x), \(y)]}", ancho: 60_000, alto: 60_000)) != nil
                if motor { valen += 1 }
                if motor != ProporcionPropia.vale(x, y) { distintas.append("\(x) × \(y): motor \(motor)") }
            }
        }
        exige(distintas.isEmpty && valen > 100 && valen < v.count * v.count - 100, "la hoja y el motor no aceptan lo mismo: \(distintas.prefix(6)); valen \(valen)")

        // K2 y K3: el recorte más grande que cabe, como está escrita, y su nombre.
        var p = ProporcionesPropias()
        for (n, x, y) in [("Historia", 9.0, 16.0), ("Cliente", 1080, 1350), ("Tira", 7, 1.5), ("Casi 3 × 2", 3.01, 2)] {
            try p.guardar(n, x, y, deFabrica: lista)
            for (w, h) in [(3000, 2000), (2000, 3000)] {
                let r = try neutro.recortando("crop.aspect", "{\"aspect\": [\(x), \(y)]}", ancho: w, alto: h).vistaRecorte(ancho: w, alto: h)
                let a = (r.rect[2] - r.rect[0]) * Double(w), b = (r.rect[3] - r.rect[1]) * Double(h)
                exige(abs(a / b / (x / y) - 1) < 0.001 && max(a / Double(w), b / Double(h)) > 0.999, "\(n) en \(w) × \(h): \(a) × \(b)")
                // La que tiene la forma de la foto es «Original», también si es propia.
                let suNombre = n == "Casi 3 × 2" ? "Original" : n
                exige(r.nombreProporcion(lista, propias: p.todas) == suNombre, "\(n) se llama \(r.nombreProporcion(lista, propias: p.todas))")
            }
        }
        var suelta = try neutro.recortando("crop.aspect", #"{"aspect": [7, 1.5]}"#, ancho: 3000, alto: 2000)
        for _ in 0..<2 { suelta = try suelta.recortando("crop.aspect", #"{"aspect": "toggle"}"#, ancho: 3000, alto: 2000) }
        let otraVez = try suelta.vistaRecorte(ancho: 3000, alto: 2000)
        exige(otraVez.proporcion != nil && otraVez.proporcion != [700, 150] && otraVez.nombreProporcion(lista, propias: p.todas) == "Tira", "tras soltar y poner el candado: \(otraVez.proporcion ?? []), \(otraVez.nombreProporcion(lista, propias: p.todas))")
        // Las de fábrica conservan su nombre, salvo la que es esa misma en números: 1080 × 1350 es 4 × 5 pero no en centésimas.
        for f in lista where f.id != "free" {
            let r = try neutro.recortando("crop.aspect", "{\"aspect\": \"\(f.id)\"}", ancho: 3000, alto: 2100).vistaRecorte(ancho: 3000, alto: 2100)
            exige(r.nombreProporcion(lista, propias: p.todas) == (f.id == "16x9" ? "Historia" : r.nombreProporcion(lista)), "\(f.nombre) se llama \(r.nombreProporcion(lista, propias: p.todas))")
        }

        // K5: lo que no se guarda, con su porqué; y nada cambia.
        let antes = p
        func porque(_ n: String, _ x: Double = 4, _ y: Double = 5) -> String {
            do { try p.guardar(n, x, y, deFabrica: lista); return "se guardó" } catch { return "\(error)" }
        }
        for (dicho, trozo) in [(porque("  "), "nombre"), (porque(" historia "), "Ya tienes"), (porque("a4"), "ya está"), (porque("16X9"), "ya está"),
                               (porque(String(repeating: "a", count: 65)), "64"), (porque("Mal", 21, 1), "20 veces"), (porque("Mal", .nan, 1), "20 veces")] {
            exige(dicho.contains(trozo), "no dice «\(trozo)»: \(dicho)")
        }
        exige(p == antes, "un nombre rechazado cambió la lista")
        exige(porque(String(repeating: "ñ", count: 64)) == "se guardó", "64 letras no caben")

        // K4: ida y vuelta, y una entrada rota no se lleva a las demás.
        exige(ProporcionesPropias(json: p.json, deFabrica: lista) == p, "guardar y leer no da lo mismo")
        let rota = #"[{"nombre":"Una","ancho":2,"alto":7},{"nombre":3},"hola",null,{"nombre":"Dos","ancho":0,"alto":7},{"nombre":"una","ancho":1,"alto":7},{"nombre":" Tres ","ancho":7,"alto":3}]"#
        exige(ProporcionesPropias(json: Data(rota.utf8), deFabrica: lista).todas.map(\.nombre) == ["Una", "Tres"], "con entradas rotas: \(ProporcionesPropias(json: Data(rota.utf8), deFabrica: lista).todas)")
        for m in [nil, Data(), Data("{}".utf8), Data([0xff, 0])] { exige(ProporcionesPropias(json: m, deFabrica: lista).todas.isEmpty, "de unas preferencias ilegibles salió algo") }
        p.quitar("Cliente")
        exige(p.todas.map(\.nombre).prefix(3) == ["Historia", "Tira", "Casi 3 × 2"], "quitar una: \(p.todas.map(\.nombre))")

        // Lo que se teclea.
        for (s, n) in [("3", 3.0), (" 2,5 ", 2.5), ("2.5", 2.5), (".5", 0.5)] { exige(ProporcionPropia.numero(s) == n, "«\(s)» se lee \(String(describing: ProporcionPropia.numero(s)))") }
        for s in ["", " ", "-3", "+3", "1e3", "0x10", "inf", "nan", "1.000,5", "tres", "3 2", "."] { exige(ProporcionPropia.numero(s) == nil, "«\(s)» se toma por un número") }
        let b = BorradorProporcion(bloqueada: [119, 100])
        exige(b.ancho == "1,19" && b.alto == "1" && b.medida.map { $0 == (1.19, 1) } == true, "la hoja empieza en \(b)")
        exige(BorradorProporcion(bloqueada: nil).medida.map { $0 == (3, 2) } == true, "sin bloquear, la hoja empieza en \(BorradorProporcion(bloqueada: nil))")
    } catch { exige(false, "las proporciones propias: \(error)") }
}
