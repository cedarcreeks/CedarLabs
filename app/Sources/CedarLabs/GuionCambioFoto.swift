import AppKit
import CedarKit
import Foundation

/// T020: cuánto se para el hilo principal al cambiar de foto en 0.2. Medido sin buscarlo en D3 y E4 (2,4–3,2 s con el
/// Darkroom delante; la muestra del proceso lo ponía en el maquetado de los controles nativos del inspector, que SwiftUI
/// vuelve a añadir). Entra observando: apunta, no exige.
///
/// Por cada cambio, el mayor hueco del hilo principal (el latido de A8, cada 5 ms) desde que se pide la foto hasta que su
/// vista llega y pasa medio segundo más, con el Darkroom delante (el inspector se ve) y con Studio delante (el control: el
/// inspector no está en pantalla). De digital a digital las secciones del inspector son las mismas, con los mismos ids; de
/// digital a negativo cambian.
extension Guion {
    /// Un zoom pedido a un visor que aún no tiene tamaño (al cambiar de foto SwiftUI lo monta de nuevo y lo coloca después)
    /// espera a tenerlo: ajustar a cero dejaba el aumento en su mínimo y la foto era un punto en el centro.
    func ajusteSinTamano() async {
        for (zoom, esperado) in [(Modelo.Zoom.ajustar, 0.5), (.cien, 1)] as [(Modelo.Zoom, CGFloat)] {
            let sv = ScrollVisor(), doc = LienzoVisor()
            sv.contentView = ClipCentrado()
            (sv.allowsMagnification, sv.minMagnification, sv.maxMagnification) = (true, 0.02, 16)
            doc.setFrameSize(NSSize(width: 1000, height: 800))
            sv.documentView = doc
            var avisos: [CGFloat] = []
            sv.aplicar(zoom) { avisos.append($0) }
            let antes = avisos
            sv.setFrameSize(NSSize(width: 500, height: 600))
            sv.layoutSubtreeIfNeeded()
            _ = await esperar(tope: 1) { !avisos.isEmpty }
            exige(antes.isEmpty, "el visor sin tamaño ya dio un aumento: \(antes)")
            exige(abs(sv.magnification - esperado) < 0.001 && avisos == [sv.magnification],
                  "\(zoom) pedido sin tamaño: aumento \(sv.magnification), esperado \(esperado), avisos \(avisos)")
        }
        ajusteExacto()
    }

    /// Ajustar enseña la foto entera, tocando dos bordes y con su forma, mida lo que mida (`magnify(toFit:)` redondea a enteros lo que
    /// se ve: una foto de 240 píxeles salía un 0,8 % más ancha de la cuenta, estirada y con el borde derecho bajo el inspector).
    func ajusteExacto() {
        var mal: [String] = []
        for k in 0..<200 {
            let sv = ScrollVisor(), doc = LienzoVisor()
            sv.contentView = ClipCentrado()
            (sv.allowsMagnification, sv.minMagnification, sv.maxMagnification) = (true, 0.02, 16)
            let foto = k == 0 ? NSSize(width: 120, height: 80) : NSSize(width: .random(in: 60...4000), height: .random(in: 60...4000))
            sv.setFrameSize(k == 0 ? NSSize(width: 1026, height: 806) : NSSize(width: .random(in: 300...1600), height: .random(in: 300...1200)))
            doc.setFrameSize(foto)
            sv.documentView = doc
            sv.layoutSubtreeIfNeeded()
            sv.aplicar(.ajustar) { _ in }
            let f = doc.convert(doc.bounds, to: sv).size, clip = sv.contentView.frame.size
            let toca = abs(f.width - clip.width) < 0.01 || abs(f.height - clip.height) < 0.01 || sv.magnification == sv.maxMagnification
            if f.width > clip.width + 0.01 || f.height > clip.height + 0.01 || !toca || abs(f.width / f.height * foto.height / foto.width - 1) > 1e-6 {
                mal.append("\(foto) en \(clip): \(f)")
            }
        }
        exige(mal.isEmpty, "ajustar no enseña la foto entera y con su forma en \(mal.count) de 200: \(mal.first ?? "")")
    }


    func cambioDeFotoT020(_ m: Modelo, p3: Foto, neg: Foto) async {
        guard let url = grande, let g = m.fotos.first(where: { $0.nombre == url.lastPathComponent }) else {
            exige(false, "T020: no está la foto de 12 MP del guion")
            return
        }
        let cambios: [(String, Foto)] = [
            ("digital → digital", p3), ("digital → digital (vuelta)", g),
            ("digital → negativo", neg), ("negativo → digital", g),
        ]
        var filas: [[String: Any]] = []
        for espacio in [Modelo.Espacio.darkroom, .studio] {
            m.espacio = espacio
            await m.seleccionar(g.id)
            _ = await esperar(tope: 10) { m.editada != nil }
            try? await Task.sleep(for: .milliseconds(800))
            for (nombre, f) in cambios {
                Guion.traza("T020: \(espacio.rawValue) \(nombre)")
                let latido = Latido()
                latido.empezar()
                let t0 = Date()
                await m.seleccionar(f.id)
                let llego = await esperar(tope: 10) { m.editada != nil && m.seleccion == f.id }
                let segundos = Date().timeIntervalSince(t0)
                try? await Task.sleep(for: .milliseconds(500))
                latido.parar()
                filas.append(["espacio": espacio.rawValue, "cambio": nombre, "vista_llego": llego != nil,
                              "hasta_la_vista_s": (segundos * 1000).rounded() / 1000,
                              "hueco_max_hilo_principal_ms": (latido.maximo * 10_000).rounded() / 10,
                              "secciones": m.secciones.count])
            }
        }
        m.espacio = .darkroom
        // Las marcas de NSSlider: una por paso, rehechas en cada maquetado (la causa de T020). Se cuentan con el Darkroom.
        try? await Task.sleep(for: .milliseconds(800))
        let sliders = controles().compactMap { $0 as? NSSlider }
        let conMarcas = sliders.filter { $0.numberOfTickMarks > 0 }
        exige(filas.allSatisfy { $0["vista_llego"] as? Bool == true }, "T020: alguna vista no llegó tras cambiar de foto: \(filas)")
        paso("cambio_de_foto_t020", ["cambios": filas, "deslizadores": sliders.count, "con_marcas": conMarcas.count,
                                     "marcas_max": conMarcas.map(\.numberOfTickMarks).max() ?? 0,
                                     "marcas_por_deslizador": conMarcas.prefix(8).map { "\($0.accessibilityLabel() ?? "?"): \($0.numberOfTickMarks)" }])
    }
}
