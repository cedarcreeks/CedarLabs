import CedarKit
import SwiftUI

/// Las muestras (T055): qué hace cada preset y cada receta de Fujifilm, sobre fotos que trae la app y sin abrir ninguna.
@MainActor @Observable
final class ModeloMuestras {
    enum Seleccion: Hashable {
        case todos
        case receta(String), preset(String), importado(String)
    }

    var seleccion: Seleccion? = .todos
    var foto = FotoMuestra.todas[0]
    /// Por qué no se pudo revelar una muestra. Se dice en la ventana, en vez de dejar un hueco.
    var error: String?
    let muestrario = Muestrario(gpu: Modelo.gpu)
    /// Lo que hay pintado en grande, de qué foto y con qué estilo: lo lee el guion.
    fileprivate(set) var pintadas: [EstiloMuestra: (foto: FotoMuestra, cg: CGImage)] = [:]
}

extension Modelo {
    /// Abre la ventana de muestras; con una receta, por su ficha.
    func abrirMuestras(receta: RecetaCamara? = nil) {
        if let r = receta { muestras.seleccion = .receta(r.id) }
        hojaMuestras = true
    }

    /// El estilo, el nombre y la receta de lo elegido en la lista. `nil` en «Todos», o si el preset importado ya no está.
    func muestraElegida() -> (estilo: EstiloMuestra, nombre: String, receta: RecetaCamara?)? {
        switch muestras.seleccion {
        case .todos, nil: return nil
        case let .receta(id): return Modelo.recetasCamara.first { $0.id == id }.map { (.fabrica($0.preset), $0.nombre, $0) }
        case let .preset(id): return Modelo.presets?.presets.first { $0.id == id }.map { (.fabrica($0.id), $0.nombre, nil) }
        case let .importado(id): return presetsImportados.first { $0.id == id }.map { (.importado(id: $0.id, ajustes: $0.ajustes), $0.nombre, nil) }
        }
    }
}

struct VentanaMuestras: View {
    @Bindable var m: Modelo

    var body: some View {
        @Bindable var mm = m.muestras
        NavigationSplitView {
            List(selection: $mm.seleccion) {
                Label("Todos de un vistazo", systemImage: "square.grid.3x3").tag(ModeloMuestras.Seleccion.todos)
                Section("Recetas de Fujifilm") {
                    ForEach(Modelo.recetasCamara) { r in Label(r.nombre, systemImage: "camera").tag(ModeloMuestras.Seleccion.receta(r.id)) }
                }
                if let p = Modelo.presets {
                    ForEach(p.grupos) { g in
                        Section(g.nombre) { ForEach(p.de(g.id)) { x in Text(x.nombre).tag(ModeloMuestras.Seleccion.preset(x.id)) } }
                    }
                }
                ForEach(m.gruposImportados, id: \.self) { g in
                    Section("Importados: \(g)") {
                        ForEach(m.presetsImportados.filter { $0.grupo == g }) { x in Text(x.nombre).tag(ModeloMuestras.Seleccion.importado(x.id)) }
                    }
                }
            }
            .navigationSplitViewColumnWidth(min: 190, ideal: 220)
        } detail: {
            VStack(spacing: 0) {
                if let e = mm.error {
                    Label(e, systemImage: "exclamationmark.triangle").font(.callout).padding(10).frame(maxWidth: .infinity, alignment: .leading)
                        .background(.yellow.opacity(0.2))
                }
                let elegida = m.muestraElegida()
                if let x = elegida { MuestraGrande(m: m, estilo: x.estilo, nombre: x.nombre, receta: x.receta) } else { RejillaMuestras(m: m) }
                Divider()
                TiraMuestras(mm: mm, estilo: elegida?.estilo ?? .original)
            }
        }
        .frame(minWidth: 900, minHeight: 600)
    }
}

/// El original y el estilo, lado a lado; con una receta, además, lo que se pone en la cámara.
private struct MuestraGrande: View {
    var m: Modelo
    let estilo: EstiloMuestra
    let nombre: String
    let receta: RecetaCamara?

    var body: some View {
        HStack(spacing: 0) {
            VStack(alignment: .leading, spacing: 10) {
                Text(nombre).font(.title2.weight(.semibold))
                if let r = receta { Text(r.resumen).foregroundStyle(.secondary) }
                HStack(alignment: .top, spacing: 12) {
                    columna("Original", .original)
                    columna(nombre, estilo)
                }
                .frame(maxHeight: .infinity)
            }
            .padding(16)
            if let r = receta {
                Divider()
                ScrollView {
                    VStack(alignment: .leading, spacing: 14) {
                        AjustesReceta(r: r)
                        NotasReceta(r: r)
                    }
                    .padding(16)
                }
                .frame(width: 290)
            }
        }
    }

    private func columna(_ titulo: String, _ e: EstiloMuestra) -> some View {
        VStack(spacing: 6) {
            Text(titulo).font(.callout).foregroundStyle(.secondary)
            CeldaMuestra(mm: m.muestras, foto: m.muestras.foto, estilo: e, lado: 1440, grande: true).frame(maxWidth: .infinity, maxHeight: .infinity)
        }
    }
}

/// Todos los presets sobre la foto elegida abajo, por grupos: un clic abre el suyo.
private struct RejillaMuestras: View {
    var m: Modelo
    private let columnas = [GridItem(.adaptive(minimum: 170, maximum: 260), spacing: 14)]

    var body: some View {
        ScrollView {
            LazyVGrid(columns: columnas, alignment: .leading, spacing: 14) {
                Section { celda("Original", .original, nil) }
                if let p = Modelo.presets {
                    ForEach(p.grupos) { g in
                        Section { ForEach(p.de(g.id)) { x in celda(x.nombre, .fabrica(x.id), .preset(x.id)) } } header: { cabecera(g.nombre) }
                    }
                }
                ForEach(m.gruposImportados, id: \.self) { g in
                    Section {
                        ForEach(m.presetsImportados.filter { $0.grupo == g }) { x in celda(x.nombre, .importado(id: x.id, ajustes: x.ajustes), .importado(x.id)) }
                    } header: { cabecera("Importados: \(g)") }
                }
            }
            .padding(16)
        }
    }

    private func cabecera(_ t: String) -> some View { Text(t).font(.headline).padding(.top, 8) }

    private func celda(_ nombre: String, _ e: EstiloMuestra, _ destino: ModeloMuestras.Seleccion?) -> some View {
        Button { if let destino { m.muestras.seleccion = destino } } label: {
            VStack(spacing: 5) {
                CeldaMuestra(mm: m.muestras, foto: m.muestras.foto, estilo: e, lado: 520, grande: false).aspectRatio(1.5, contentMode: .fit)
                Text(nombre).font(.callout).lineLimit(1)
            }
            .frame(maxWidth: .infinity)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityLabel(nombre)
    }
}

/// Las fotos de muestra, con el estilo elegido puesto: un clic cambia la de arriba.
private struct TiraMuestras: View {
    var mm: ModeloMuestras
    let estilo: EstiloMuestra

    var body: some View {
        HStack(spacing: 10) {
            ForEach(FotoMuestra.todas) { f in
                Button { mm.foto = f } label: {
                    CeldaMuestra(mm: mm, foto: f, estilo: estilo, lado: 260, grande: false)
                        .frame(maxWidth: .infinity).frame(height: 84)
                        .padding(4)
                        .background(RoundedRectangle(cornerRadius: 6).fill(mm.foto == f ? Color.accentColor.opacity(0.35) : .clear))
                        .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .help(f.nombre)
                .accessibilityLabel(f.nombre)
                .accessibilityAddTraits(mm.foto == f ? .isSelected : [])
            }
        }
        .padding(10)
    }
}

/// Una foto de muestra con un estilo, revelada por el motor. Al cambiar de foto o de estilo se queda la anterior hasta que
/// llega la nueva (unas décimas), y se quita si la nueva falla.
private struct CeldaMuestra: View {
    var mm: ModeloMuestras
    let foto: FotoMuestra
    let estilo: EstiloMuestra
    let lado: Int
    let grande: Bool
    @Estado private var cg: CGImage?

    private struct Clave: Hashable { let foto: FotoMuestra, estilo: EstiloMuestra }

    var body: some View {
        ZStack(alignment: grande ? .top : .center) {
            Color.clear
            if let cg { Image(decorative: cg, scale: 1).resizable().interpolation(.high).scaledToFit() }
        }
        .task(id: Clave(foto: foto, estilo: estilo)) {
            do {
                let i = try await mm.muestrario.imagen(foto, estilo, lado: lado)
                guard !Task.isCancelled else { return }
                cg = i.cg
                if grande { mm.pintadas[estilo] = (foto, i.cg) }
            } catch is CancellationError {
            } catch {
                cg = nil
                mm.error = "No se pudo revelar la muestra «\(foto.nombre)»: \(error)"
            }
        }
    }
}
