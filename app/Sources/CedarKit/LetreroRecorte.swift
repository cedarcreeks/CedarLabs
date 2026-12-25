import CoreGraphics
import Foundation

/// Los letreros de la herramienta de recorte mientras se arrastra, junto al puntero (T030): `readout_rect` de Lightcraft
/// (`ui-egui/src/panels/detail/crop.rs`).
public enum LetreroRecorte {
    /// Dónde va un letrero de `tam` con el puntero en `p`: abajo a la derecha, a 18 y 14 puntos de pantalla; si ahí se sale
    /// de `caja`, al otro lado del puntero; y siempre dentro de ella. `escala`, unidades del lienzo por punto de pantalla.
    public static func sitio(_ p: CGPoint, tam: CGSize, en caja: CGRect, escala: CGFloat = 1) -> CGRect {
        let dx = 18 * escala, dy = 14 * escala
        let x = p.x + dx + tam.width > caja.maxX ? p.x - dx - tam.width : p.x + dx
        let y = p.y + dy + tam.height > caja.maxY ? p.y - dy - tam.height : p.y + dy
        return CGRect(x: max(min(x, caja.maxX - tam.width), caja.minX), y: max(min(y, caja.maxY - tam.height), caja.minY),
                      width: tam.width, height: tam.height)
    }
}

/// Hacia dónde estira un asa, tal como se ve en pantalla.
public enum DireccionCursor: Hashable, Sendable { case vertical, horizontal, noroesteSureste, noresteSuroeste }

/// Lo que dice el cursor sobre el lienzo con la herramienta de recorte abierta: lo que hará el clic.
public enum CursorRecorte: Equatable, Sendable {
    case estirar(DireccionCursor)
    case mover
    /// Girar, con la flecha mirando hacia fuera del recorte: radianes, en el sentido de las agujas, desde arriba.
    case girar(Double)
}

extension VistaRecorte {
    /// El tamaño con el que saldrá al exportar entera.
    public var textoTamano: String {
        guard recortado.count == 2 else { return "" }
        return "\(Int(max(recortado[0].rounded(), 1))) × \(Int(max(recortado[1].rounded(), 1))) px"
    }

    /// La dirección del asa `i` (0–7) en pantalla, a la más cercana de las cuatro. Sigue al recorte girado y volteado; en
    /// Lightcraft (`handle_cursor`) es fija para cada asa.
    public func direccion(asa i: Int, en tam: CGSize) -> DireccionCursor {
        let q = esquinas(en: tam)
        guard q.count == 4, (0..<8).contains(i) else { return .horizontal }
        // Los ejes del recorte tal como se ven, sin su tamaño: la diagonal de un recorte muy alargado sigue siendo diagonal.
        func eje(_ a: CGPoint, _ b: CGPoint) -> CGPoint {
            let l = max(hypot(b.x - a.x, b.y - a.y), .leastNonzeroMagnitude)
            return CGPoint(x: (b.x - a.x) / l, y: (b.y - a.y) / l)
        }
        let u = eje(q[0], q[1]), v = eje(q[0], q[3])
        let (a, b): (CGFloat, CGFloat) = [(-1, -1), (1, -1), (1, 1), (-1, 1), (0, -1), (1, 0), (0, 1), (-1, 0)][i]
        let grados = atan2(u.y * a + v.y * b, u.x * a + v.x * b) * 180 / .pi
        switch (Int((grados / 45).rounded()) + 8) % 4 {
        case 0: return .horizontal
        case 1: return .noroesteSureste
        case 2: return .vertical
        default: return .noresteSuroeste
        }
    }

    /// El cursor en `p` (lienzo de `tam`; `tolerancia`, la de `pulsacion`). `haciendo`, lo que hace el gesto en marcha: el
    /// cursor no cambia aunque el puntero pase por otro sitio.
    public func cursor(en p: CGPoint, tam: CGSize, tolerancia: CGFloat, haciendo: PulsacionRecorte? = nil) -> CursorRecorte {
        let q = esquinas(en: tam)
        // Dentro del recorte tal como se ve: a la derecha (o a la izquierda, si va volteado) de sus cuatro lados.
        let lados = q.indices.map { i -> CGFloat in
            let a = q[i], b = q[(i + 1) % q.count]
            return (b.x - a.x) * (p.y - a.y) - (b.y - a.y) * (p.x - a.x)
        }
        let dentro = q.count == 4 && (lados.allSatisfy { $0 >= 0 } || lados.allSatisfy { $0 <= 0 })
        switch haciendo ?? pulsacion(en: p, tam: tam, tolerancia: tolerancia, dentro: dentro) {
        case .asa(8): return .mover
        case let .asa(i): return .estirar(direccion(asa: i, en: tam))
        case .girar: return .girar(GiroRecorte.haciaFuera(p, esquinas: q, dentro: dentro))
        }
    }
}

/// La última proporción elegida, que sirve de recuadro de partida en la foto siguiente (`crop_default_aspect` de Lightcraft).
public enum ProporcionRecordada: Equatable, Sendable {
    /// La forma de cada foto.
    case original
    case medida([Double])
    var json: String {
        switch self {
        case .original: #""original""#
        case let .medida(p): "[\(p.map { "\($0)" }.joined(separator: ", "))]"
        }
    }
}

extension VistaRecorte {
    /// Una foto a la que nadie le ha tocado el recorte.
    public var intacto: Bool { rect == [0, 0, 1, 1] && angulo == 0 && proporcion == nil && !restringir }
    /// Su proporción, para recordarla; `nil` si va libre. El motor la guarda en centésimas.
    public var recordada: ProporcionRecordada? { proporcion.map { .medida($0.map { Double($0) / 100 }) } }
}

extension DocumentoRevelado {
    /// Este documento con el recuadro de la proporción recordada, puesto como su foto (en una vertical, vertical); `nil` si el
    /// recorte ya se ha tocado. Es lo que enseña la herramienta y lo que aplica el primer gesto (`crop_tool_preview`).
    public func sugiriendo(_ p: ProporcionRecordada, ancho: Int, alto: Int) throws -> DocumentoRevelado? {
        guard try vistaRecorte(ancho: ancho, alto: alto).intacto else { return nil }
        return try recortando("crop.aspect", #"{"aspect": \#(p.json), "orientation": "crop"}"#, ancho: ancho, alto: alto)
    }
}

extension GiroRecorte {
    /// El ángulo como lo enseñan el inspector y el letrero: con su signo y dos decimales; un cero, siempre «0,00°».
    public static func texto(_ grados: Double) -> String {
        let r = (grados * 100).rounded() / 100
        return (r == 0 ? "0.00°" : String(format: "%+.2f°", r)).replacingOccurrences(of: ".", with: ",")
    }

    /// Cuánto girar la flecha de girar, dibujada hacia arriba, para que mire hacia fuera del recorte desde el borde más
    /// cercano a `p` (`rotate_cursor_turn` de Lightcraft). `dentro`: un giro que ha vuelto sobre el recorte mira igual.
    public static func haciaFuera(_ p: CGPoint, esquinas q: [CGPoint], dentro: Bool) -> Double {
        let cercanos = q.indices.map { i -> CGPoint in
            let a = q[i], b = q[(i + 1) % q.count], ab = CGPoint(x: b.x - a.x, y: b.y - a.y), l = ab.x * ab.x + ab.y * ab.y
            let t = l > 0 ? min(max(((p.x - a.x) * ab.x + (p.y - a.y) * ab.y) / l, 0), 1) : 0
            return CGPoint(x: a.x + ab.x * t, y: a.y + ab.y * t)
        }
        guard let c = cercanos.min(by: { hypot($0.x - p.x, $0.y - p.y) < hypot($1.x - p.x, $1.y - p.y) }) else { return 0 }
        let x = dentro ? c.x - p.x : p.x - c.x, y = dentro ? c.y - p.y : p.y - c.y
        return hypot(x, y) < 0.5 ? 0 : atan2(Double(y), Double(x)) + .pi / 2
    }
}
