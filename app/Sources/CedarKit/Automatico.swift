import CCedarBridge
import Foundation

/// Lo que la foto se pone sola (T079): lo mide el motor en lo que hay dentro del recorte.
public enum Automatico: String, CaseIterable, Sendable {
    /// La exposición y los tonos.
    case luz = "light"
    /// El balance de blancos.
    case balance
    /// Los dos en una orden; el balance, sólo si hay una dominante clara (T100).
    case luzYBalance = "fix"
    /// La mezcla del blanco y negro; la foto pasa a blanco y negro.
    case mezcla = "bw_mix"

    public var nombre: String {
        switch self {
        case .luz: "Auto"
        case .balance: "Balance automático"
        case .luzYBalance: "Luz y balance automáticos"
        case .mezcla: "Mezcla automática"
        }
    }

    /// Por qué no se ofrece en una foto de ese material (`negative_colour`…), o `nil` si se ofrece. El motor se niega en los mismos.
    public func motivo(en material: String) -> String? {
        switch (self, material) {
        case (.mezcla, "negative_bw"): "Un negativo en blanco y negro no tiene colores que mezclar."
        case (.mezcla, _): nil
        case (_, "negative_colour"): "En un negativo, la luz y el color los pone su conversión: usa «Corregir como un laboratorio» o el punto gris."
        case (_, "negative_bw"): "En un negativo, el tono lo pone su conversión."
        default: nil
        }
    }
}

extension SesionMotor {
    /// El documento con eso puesto. Donde no se ofrece (la luz y el balance, en un negativo), un error que dice por qué.
    public func automatico(_ que: Automatico, en doc: DocumentoRevelado) throws -> DocumentoRevelado {
        var j: UnsafeMutablePointer<CChar>? = nil
        try llamar { cedar_session_auto(puntero, doc.json(), que.rawValue, &j, $0) }
        return DocumentoRevelado(normalizado: tomar(j) ?? "")
    }

    /// El cuentagotas del balance: lo que hay en el punto (`x`, `y`) de la vista, de 0 a 1, sale gris. `resto`, cuánto color le queda
    /// (de 0 a 1) si la dominante no cabía entera. Quemado, casi negro o sin un color que domine, error.
    public func elegirBalance(_ doc: DocumentoRevelado, x: Double, y: Double, parte: Double = 0) throws -> (documento: DocumentoRevelado, resto: Double?) {
        var j: UnsafeMutablePointer<CChar>? = nil
        var resto = -1.0
        try llamar { cedar_session_pick_balance(puntero, doc.json(), x, y, parte, &j, &resto, $0) }
        return (DocumentoRevelado(normalizado: tomar(j) ?? ""), resto < 0 ? nil : resto)
    }

    /// Los tamaños del cuentagotas del balance (T095), en lados largos de la foto; 0, el de siempre, en medio.
    public static let partesCuentagotas = [0.002, 0.005, 0, 0.02, 0.04]

    /// Los píxeles que tiene de lado el cuadro que mide con esa `parte`.
    public func ladoCuentagotas(_ parte: Double) throws -> Int {
        var lado: UInt32 = 0
        try llamar { cedar_session_balance_side(puntero, parte, &lado, $0) }
        return Int(lado)
    }
}

extension DocumentoRevelado {
    /// El documento con el balance de blancos de la cámara, o del escaneo.
    public func conBalanceOriginal() throws -> DocumentoRevelado {
        var j: UnsafeMutablePointer<CChar>? = nil
        try llamar { cedar_develop_balance_as_shot(json(), &j, $0) }
        return DocumentoRevelado(normalizado: tomar(j) ?? "")
    }

    /// Este documento con sólo una parte (de 0 a 1) de lo que su balance cambia desde el de `antes`.
    public func conBalance(parcial parte: Double, desde antes: DocumentoRevelado) throws -> DocumentoRevelado {
        var j: UnsafeMutablePointer<CChar>? = nil
        try llamar { cedar_develop_balance_partial(antes.json(), json(), parte, &j, $0) }
        return DocumentoRevelado(normalizado: tomar(j) ?? "")
    }

    /// Si el balance de blancos es el de la cámara, sin tocar.
    public var balanceOriginal: Bool { (try? conBalanceOriginal()) == self }
}
