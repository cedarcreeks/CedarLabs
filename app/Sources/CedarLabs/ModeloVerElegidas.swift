import CedarDesignSystem
import CedarKit
import SwiftUI

/// Una foto de las que se ven a la vez (T087): revelada a su tamaño, sin dejar abierta su sesión.
struct Tesela {
    var documento: Documento
    var lado: Int
    var imagen: CGImage?
    var fallo: String?
}

extension Modelo {
    var puedeVerElegidas: Bool { espacio == .studio && fotosElegidas.count > 1 }

    /// Las que se ven a la vez; vacío, la rejilla de siempre.
    var elegidasALaVista: [Foto] {
        guard viendoElegidas, espacio == .studio, elegidas.count > 1 else { return [] }
        return Array(fotosElegidas.prefix(Teselas.maximo))
    }

    /// N: las elegidas en grande, o de vuelta a la rejilla.
    func alternarElegidas() {
        guard puedeVerElegidas || viendoElegidas else { return }
        viendoElegidas.toggle()
        // La activa, siempre una de las que se ven.
        if let f = elegidasALaVista.first, !elegidasALaVista.contains(where: { $0.id == activaPedida }) { abrirDespues(f.id) }
    }

    /// Fuera de las elegidas, y de la vista; la foto sigue en la biblioteca. Si era la activa, pasa a la de al lado.
    func soltarElegida(_ id: Foto.ID) {
        let suyas = elegidasALaVista
        guard elegidas.count > 1, elegidas.contains(id) else { return }
        let otra = Eleccion(activa: id, elegidas: []).moviendo(atras: false, orden: suyas, filtro: FiltroFotos()).flatMap { $0 == id ? nil : $0 }
            ?? suyas.last { $0.id != id }?.id
        elegidas.remove(id)
        if activaPedida == id, let otra { abrirDespues(otra) }
    }

    /// Lo que mide una foto de ancho por uno de alto, tal como se revela: el de su miniatura, que ya lleva el recorte.
    func proporcion(_ f: Foto) -> CGFloat {
        if let i = miniaturas[f.id] ?? teselas[f.id]?.imagen, i.height > 0 { return CGFloat(i.width) / CGFloat(i.height) }
        return f.height > 0 ? CGFloat(f.width) / CGFloat(f.height) : 1.5
    }

    /// Revela las que hagan falta: las que no están, las que ahora se ven más grandes y las que han cambiado de ajustes. De tres en
    /// tres, y cada sesión se cierra al acabar: doce escaneos abiertos no caben.
    func pedirTeselas(_ lados: [Foto.ID: Int]) {
        ladosTeselas = lados
        tareaTeselas?.cancel()
        teselas = teselas.filter { lados[$0.key] != nil }
        var faltanPorVer: [(id: Foto.ID, ruta: String, doc: Documento, lado: Int)] = []
        for f in elegidasALaVista {
            guard let lado = lados[f.id] else { continue }
            do {
                let d = try documentoDe(f.id)
                if let t = teselas[f.id], t.documento == d, t.lado >= lado, t.imagen != nil { continue }
                faltanPorVer.append((f.id, f.path, d, lado))
            } catch { teselas[f.id] = Tesela(documento: .proceso1(.neutro), lado: 0, imagen: nil, fallo: frase(error)) }
        }
        guard !faltanPorVer.isEmpty else { return }
        // La activa, la primera.
        if let i = faltanPorVer.firstIndex(where: { $0.id == activaPedida }) { faltanPorVer.swapAt(0, i) }
        tareaTeselas = Task { [weak self] in
            await withTaskGroup(of: (Foto.ID, Tesela)?.self) { grupo in
                var resto = faltanPorVer.makeIterator()
                func otra() {
                    guard let x = resto.next() else { return }
                    grupo.addTask(priority: .userInitiated) {
                        guard !Task.isCancelled else { return nil }
                        do {
                            let img = try SesionMotor(ruta: x.ruta).revelar(x.doc, ladoMayor: x.lado)
                            return (x.id, Tesela(documento: x.doc, lado: x.lado, imagen: img, fallo: nil))
                        } catch { return (x.id, Tesela(documento: x.doc, lado: x.lado, imagen: nil, fallo: Modelo.porQueNoSeVe(x.ruta, error))) }
                    }
                }
                for _ in 0..<3 { otra() }
                while let r = await grupo.next() {
                    if Task.isCancelled { continue }
                    if let (id, t) = r { self?.teselas[id] = t }
                    otra()
                }
            }
        }
    }

    func soltarTeselas() {
        tareaTeselas?.cancel()
        ladosTeselas = [:]
        teselas = [:]
    }
}

/// Las elegidas, a la vez y tan grandes como quepan.
struct VistaElegidas: View {
    var m: Modelo
    @Environment(\.displayScale) private var escala

    var body: some View {
        let fotos = m.elegidasALaVista
        VStack(spacing: 0) {
            HStack {
                Text(m.fotosElegidas.count > fotos.count ? "\(fotos.count) de las \(m.fotosElegidas.count) elegidas" : "Las \(fotos.count) elegidas").font(.headline)
                Text("← y → cambian la activa; las teclas de elegir la marcan sólo a ella.").foregroundStyle(.secondary).lineLimit(1)
                Spacer()
                Button("Volver a la rejilla") { m.viendoElegidas = false }.help("Vuelve a la rejilla (N, o Esc).")
            }
            .padding(.horizontal, 16).padding(.vertical, 8)
            GeometryReader { g in
                let celdas = Teselas.reparto(fotos.map(m.proporcion), en: g.size)
                let lados = Dictionary(uniqueKeysWithValues: zip(fotos, celdas).map { f, c in
                    let r = Teselas.foto(en: c, proporcion: m.proporcion(f)), px = max(r.width, r.height) * escala
                    // De 128 en 128: al estirar la ventana no se revela a cada píxel.
                    return (f.id, min(max(128, Int((px / 128).rounded(.up)) * 128), max(f.width, f.height, 1)))
                })
                ZStack(alignment: .topLeading) {
                    ForEach(Array(zip(fotos, celdas)), id: \.0.id) { f, c in
                        TeselaFoto(m: m, foto: f, celda: c).frame(width: c.width, height: c.height).offset(x: c.minX, y: c.minY)
                    }
                }
                .frame(width: g.size.width, height: g.size.height, alignment: .topLeading)
                .animation(.easeOut(duration: 0.2), value: fotos.map(\.id))
                .onChange(of: lados, initial: true) { _, l in m.pedirTeselas(l) }
            }
        }
        .background(Tema.fondoVisor)
        .contentShape(Rectangle())
        .onDisappear { m.soltarTeselas() }
    }
}

struct TeselaFoto: View {
    var m: Modelo
    let foto: Foto
    let celda: CGRect

    var body: some View {
        let t = m.teselas[foto.id], activa = foto.id == m.activaPedida
        let r = Teselas.foto(en: CGRect(origin: .zero, size: celda.size), proporcion: m.proporcion(foto))
        VStack(spacing: 4) {
            ZStack {
                if let img = t?.imagen ?? (t?.fallo == nil ? m.miniaturas[foto.id] : nil) {
                    Image(decorative: img, scale: 1).resizable().interpolation(.high).aspectRatio(contentMode: .fit)
                } else if let f = t?.fallo {
                    Text("No se puede ver: \(f)").font(.callout).foregroundStyle(.white.opacity(0.85)).multilineTextAlignment(.center).padding(12)
                } else {
                    ProgressView().controlSize(.small)
                }
            }
            .frame(width: max(r.width, 0), height: max(r.height, 0))
            .opacity(foto.flag == .descartada ? 0.35 : 1)
            .overlay(alignment: .bottomLeading) { InsigniaMarcas(marcas: foto.marcas) }
            .overlay(Rectangle().stroke(activa ? Tema.cedro : .clear, lineWidth: 2.5))
            HStack(spacing: 6) {
                Text((foto.number.map { "\($0) · " } ?? "") + foto.nombre).font(.callout).lineLimit(1).truncationMode(.middle)
                Button { m.soltarElegida(foto.id) } label: { Image(systemName: "xmark.circle") }
                    .buttonStyle(.plain).foregroundStyle(.secondary).help("La quita de las elegidas, no de la biblioteca.")
                    .accessibilityLabel("Quitar \(foto.nombre) de las elegidas")
            }
            .frame(height: Teselas.pie - 4)
        }
        .frame(width: celda.width, height: celda.height)
        .contentShape(Rectangle())
        .onTapGesture(count: 2) { m.abrirDespues(foto.id); m.espacio = .darkroom }
        .onTapGesture { m.abrirDespues(foto.id) }
        .accessibilityElement(children: .contain)
        .accessibilityLabel([foto.nombre, foto.marcas.frase, activa ? "activa" : ""].filter { !$0.isEmpty }.joined(separator: ", "))
    }
}
