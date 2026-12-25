import CedarKit
import CoreGraphics
import Foundation

/// Leer la foto (T086): lo que hay bajo el puntero y el medidor elegido, de la vista que se está enseñando.
extension Modelo {
    enum Lectura: Equatable {
        case valores(LecturaPunto, x: Double)
        /// Por qué no se puede leer.
        case nota(String)
    }

    /// El puntero, en partes de la foto; `nil`, fuera de ella.
    func punteroCambiado(_ p: CGPoint?) {
        guard p != punteroEnFoto else { return }
        punteroEnFoto = p
        lecturaAlDia()
    }

    /// Lee lo que hay bajo el puntero. De una en una: si se mueve mientras tanto, al acabar se lee donde esté.
    func lecturaAlDia() {
        guard let p = punteroEnFoto, let doc = documentoVisto, case .proceso2 = doc, let s = sesionMotor, editada != nil,
              !verAntes, !(divisionVisible && p.x < division)
        else {
            if lectura != nil { lectura = nil }
            return
        }
        guard !herramientaRecorte, ultimoEncima == nil, !marcaRecorte else {
            let nota = Lectura.nota("Con marcas encima de la foto no se leen sus valores.")
            if lectura != nota { lectura = nota }
            return
        }
        guard !leyendo else { return }
        leyendo = true
        Task {
            let r = await Task.detached(priority: .userInitiated) { Result { try s.leer(doc, x: p.x, y: p.y) } }.value
            leyendo = false
            // Otra foto, otra vista u otro sitio: lo leído ya no es de lo que hay debajo.
            guard s === sesionMotor, doc == documentoVisto, p == punteroEnFoto else { return lecturaAlDia() }
            switch r {
            case let .success(v): lectura = .valores(v, x: p.x)
            case let .failure(e): lectura = .nota(frase(e))
            }
        }
    }

    /// El dibujo del medidor elegido, de la última vista.
    func medidorAlDia() async {
        guard medidor != .histograma, let doc = documentoVisto, case .proceso2 = doc, let s = sesionMotor else {
            if dibujoMedidor != nil { dibujoMedidor = nil }
            if histogramaLab != nil { histogramaLab = nil }
            return
        }
        let cual = medidor
        guard cual != .lab else {
            let h = await Task.detached(priority: .userInitiated) { try? s.histogramaLab(de: doc) }.value
            guard !Task.isCancelled, s === sesionMotor, cual == medidor, let h else { return }
            (histogramaLab, dibujoMedidor) = (h, nil)
            return
        }
        let img = await Task.detached(priority: .userInitiated) { try? s.dibujo(cual, de: doc) }.value
        guard !Task.isCancelled, s === sesionMotor, cual == medidor, let img else { return }
        (dibujoMedidor, histogramaLab) = (img, nil)
    }
}
