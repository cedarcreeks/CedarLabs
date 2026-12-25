import AppKit
import CedarDesignSystem
import CedarKit
import SwiftUI

/// La foto fija de la comparación (T087, DT118): lo que se vería abriéndola. Se guarda la imagen, no la sesión del motor: al fijar una
/// se revela a los dos tamaños del visor y se cierra.
struct FotoFija {
    let id: Foto.ID
    var documento: Documento
    /// Lo que mide lo que se ve de ella, en píxeles.
    var pixeles: CGSize
    /// Al tamaño del visor ajustado, y entera para mirarla de cerca.
    var vista: CGImage?
    var entera: CGImage?
    /// Por qué no se ve.
    var fallo: String?
}

extension Modelo {
    var fotoFija: Foto? { fija.flatMap { f in fotos.first { $0.id == f.id } } }
    var puedeFijar: Bool { fija != nil || hayFoto && ordenVisible.count > 1 }

    /// C: la que se ve se queda a la izquierda y se abre otra a la derecha; con una fija ya puesta, la suelta.
    func alternarFija() {
        if fija != nil { return soltarFija() }
        guard let id = seleccion, revelador != nil, info != nil,
              let p = Pareja.empezar(activa: id, elegidas: elegidas, orden: ordenStudio, filtro: filtro) else { return }
        espacio = .darkroom
        dejarLaPulsacion()
        (verAntes, comparar, herramientaRecorte, herramientaRetocar, herramientaLineas) = (false, false, false, false, false)
        acople.enlazar()
        fijarLaActiva()
        abrirDespues(p.activa)
    }

    func soltarFija() {
        fija = nil
        encargoFija += 1
        acople.soltar()
    }

    /// La activa pasa a ser la fija, sin volver a abrirla.
    private func fijarLaActiva() {
        guard let id = seleccion, let r = revelador, let px = pixelesVisor else { return }
        // Mientras llega la suya, la que se está viendo, si es la foto tal cual.
        let sirve = documentoVisto == documento && ultimoEncima == nil && !marcaRecorte
        fija = FotoFija(id: id, documento: documento, pixeles: px, vista: sirve ? editada : fija?.id == id ? fija?.vista : nil)
        revelarFija(con: r)
    }

    /// Sus ajustes han cambiado sin abrirla: pegados, sincronizados, o al deshacerlo.
    func fijaAlDia() {
        guard let f = fija, let d = try? documentoDe(f.id), d != f.documento else { return }
        fija?.documento = d
        revelarFija(con: nil)
    }

    private func revelarFija(con abierta: Revelador?) {
        guard let f = fija, let ruta = fotoFija?.path else { return }
        encargoFija += 1
        let n = encargoFija, doc = f.documento
        Task {
            do {
                let r: Revelador
                if let abierta { r = abierta } else {
                    r = Revelador(sesion: try await Revelador.abrir(ruta))
                    r.sesion.usarGPU(Modelo.gpu)
                }
                let i = r.sesion.info, lado = max(i.width, i.height)
                // En otro `Revelador` de la misma sesión: así ninguna vista de la foto que se deja cancela éstas.
                let suyo = Revelador(sesion: r.sesion)
                for l in lado > Modelo.ladoVista ? [Modelo.ladoVista, lado] : [lado] {
                    guard n == encargoFija, let v = try await suyo.revelar(doc, ladoMayor: l), n == encargoFija else { return }
                    if case let .proceso2(d) = doc, let t = try? d.vistaRecorte(ancho: i.width, alto: i.height).recortado {
                        fija?.pixeles = CGSize(width: t[0], height: t[1])
                    }
                    if l == lado { fija?.entera = v.imagen } else {
                        fija?.vista = v.imagen
                        fija?.entera = nil
                    }
                    fija?.fallo = nil
                }
            } catch {
                guard n == encargoFija else { return }
                fija?.vista = nil
                fija?.entera = nil
                fija?.fallo = Modelo.porQueNoSeVe(ruta, error)
            }
        }
    }

    /// Lo de siempre, que el original se haya movido, sin la ruta ni el error del sistema.
    nonisolated static func porQueNoSeVe(_ ruta: String, _ e: any Error) -> String {
        FileManager.default.fileExists(atPath: ruta) ? frase(e) : "su original no está donde estaba. Ábrela sola para buscarlo."
    }

    /// La que toca a este aumento: con las mismas reglas que la activa.
    var imagenFija: CGImage? {
        guard let f = fija else { return nil }
        let hacenFalta = max(f.pixeles.width, f.pixeles.height) * aumento
        return hacenFalta > CGFloat(Modelo.ladoVista) ? f.entera ?? f.vista : f.vista ?? f.entera
    }

    /// Dónde está cada una, para decirlo.
    var sitioFija: String { fijaEncima ? "arriba" : "a la izquierda" }
    var sitioActiva: String { fijaEncima ? "abajo" : "a la derecha" }

    /// Las dos cambian de sitio.
    func cambiarDeLado() {
        guard let f = fija, seleccion != nil else { return }
        abrirDespues(f.id)
    }

    /// ↑: la de la derecha es mejor. Se queda fija, y a la derecha va la siguiente.
    func quedarseConLaActiva() {
        guard let f = fija, let id = seleccion, revelador != nil else { return }
        let p = Pareja(fija: f.id, activa: id).quedarseConLaActiva(orden: ordenStudio, filtro: filtro)
        dejarLaPulsacion()
        fijarLaActiva()
        abrirDespues(p.activa)
    }

    /// Antes de abrir una foto: si es la fija, la que se deja ocupa su sitio; si la que se deja ya no está, se acaba la comparación.
    func antesDeAbrir(_ id: Foto.ID) {
        guard let f = fija, f.id == id else { return }
        if let s = seleccion, s != id, revelador != nil, fotos.contains(where: { $0.id == s }) { fijarLaActiva() } else { soltarFija() }
    }

    /// Las teclas de la comparación que no son del menú: ↑, sin un control ni un asa en la mano, y Esc. Devuelve si era suya.
    func teclaComparar(_ e: NSEvent) -> Bool {
        if e.keyCode == 53, !elegidasALaVista.isEmpty, !hojaDelante, let w = e.window, w === ventana, w.attachedSheet == nil,
           (w.firstResponder as? NSTextView)?.isEditable != true
        {
            viendoElegidas = false
            return true
        }
        guard fija != nil, espacio == .darkroom, !hojaDelante, let w = e.window, w === ventana, w.attachedSheet == nil,
              e.modifierFlags.isDisjoint(with: [.command, .option, .control, .shift]), controlElegido == nil, asaElegida == nil, asaMascara == nil,
              lineaElegida == nil, puntoCurva == nil, !herramientaRecorte, !herramientaRetocar, !herramientaLineas, dibujandoMascara == nil,
              cuentagotas == nil, ajusteEnFoto == nil else { return false }
        if let campo = w.firstResponder as? NSTextView, campo.isEditable { return false }
        switch e.keyCode {
        case 126: if !e.isARepeat { quedarseConLaActiva() }
        case 53: soltarFija()
        default: return false
        }
        return true
    }
}

/// La foto fija, a la izquierda o encima.
struct VisorFijo: View {
    var m: Modelo
    let fija: FotoFija

    var body: some View {
        ZStack {
            Tema.fondoVisor
            if let img = m.imagenFija {
                Visor(editada: img, original: nil, pixeles: fija.pixeles, comparar: false, division: .constant(0.5), peticionZoom: m.peticionZoom,
                      alCambiarAumento: { _ in }, acople: m.acople, esFijo: true)
            } else if let t = fija.fallo {
                Text("No se puede ver «\(m.fotoFija?.nombre ?? "la foto fija")»: \(t)").foregroundStyle(.white.opacity(0.85)).multilineTextAlignment(.center).padding(30)
            } else {
                ProgressView().controlSize(.large)
            }
        }
    }
}

/// Debajo de las dos: cuál es cada una, sus marcas y qué se puede hacer.
struct BarraComparar: View {
    var m: Modelo

    var body: some View {
        if m.fija != nil, let f = m.fotoFija {
            HStack(spacing: 10) {
                nombre(f, "Fija")
                Spacer(minLength: 8)
                Button("Cambiarlas") { m.cambiarDeLado() }.help("La fija pasa \(m.sitioActiva), donde se ajusta, y la otra se queda fija.")
                Button(m.fijaEncima ? "Lado a lado" : "Una encima de otra", systemImage: m.fijaEncima ? "rectangle.split.2x1" : "rectangle.split.1x2") { m.fijaEncima.toggle() }
                    .labelStyle(.iconOnly).help(m.fijaEncima ? "Lado a lado" : "Una encima de otra")
                Button("Ésta es mejor") { m.quedarseConLaActiva() }.help("La que se ajusta, \(m.sitioActiva), se queda fija, y a su lado va la siguiente (↑).")
                Button("Soltar") { m.soltarFija() }.help("Deja sólo la que se ajusta (Esc, o C).")
                Spacer(minLength: 8)
                if let a = m.fotoSeleccionada { nombre(a, "Se ajusta") }
            }
            .controlSize(.small).lineLimit(1).padding(.horizontal, 12).padding(.vertical, 6).background(.bar)
        }
    }

    private func nombre(_ f: Foto, _ que: String) -> some View {
        HStack(spacing: 6) {
            Text(que).foregroundStyle(.secondary)
            Text(f.nombre).truncationMode(.middle)
            InsigniaMarcas(marcas: f.marcas)
        }
        .font(.callout).accessibilityElement(children: .combine)
    }
}
