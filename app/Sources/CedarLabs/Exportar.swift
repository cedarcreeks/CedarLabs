import CedarKit
import SwiftUI

/// La hoja de exportar (I13.4, X6): una receta (de fábrica o propia), sus campos (con el nombre, el destino y la
/// subcarpeta, X8), guardarla como propia, renombrar y borrar las propias, y exportar la activa o las elegidas a una
/// carpeta o junto a cada original (un lote del motor, X5).
struct HojaExportar: View {
    @Bindable var m: Modelo
    /// «Derechos», desplegado: sale abierto si la receta trae alguno.
    @Estado private var derechosALaVista: Bool? = nil

    var body: some View {
        if let h = m.hojaExportar {
            VStack(alignment: .leading, spacing: 12) {
                Text("Exportar").font(.headline)
                Picker("Receta", selection: Binding(get: { h.elegida }, set: { m.elegirRecetaExportacion($0) })) {
                    Section("De fábrica") {
                        ForEach(Array(h.recetas.enumerated()).filter { $0.element.deFabrica }, id: \.offset) { Text($0.element.nombre).tag($0.offset) }
                    }
                    Section("Propias") {
                        ForEach(Array(h.recetas.enumerated()).filter { !$0.element.deFabrica }, id: \.offset) { Text($0.element.nombre).tag($0.offset) }
                    }
                }
                Form { campos(h.campos) }.formStyle(.columns)
                DisclosureGroup("Derechos", isExpanded: Binding(get: { derechosALaVista ?? h.campos.derechos.hay }, set: { derechosALaVista = $0 })) {
                    Form { derechos(h.campos.derechos) }.formStyle(.columns).padding(.top, 4)
                }
                Divider()
                TextField("Nombre de la receta propia", text: campo(\.nombre, ""))
                HStack {
                    Spacer()
                    Button("Guardar como propia") { m.guardarRecetaExportacion() }
                        .disabled(h.nombre.trimmingCharacters(in: .whitespaces).isEmpty)
                    if !h.receta.deFabrica {
                        Button("Renombrar") { m.renombrarRecetaExportacion() }
                            .disabled(h.nombre.trimmingCharacters(in: .whitespaces).isEmpty || h.nombre == h.receta.nombre)
                        Button("Borrar la receta", role: .destructive) { m.borrarRecetaExportacion() }
                    }
                }
                if h.cambiada {
                    Text("Con cambios sobre «\(h.receta.nombre)»: se exporta así, y la receta no cambia salvo que la guardes como propia.")
                        .font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                }
                Divider()
                Picker("Qué", selection: campo(\.soloLaActiva, true)) {
                    Text("La activa").tag(true)
                    Text("Las elegidas (\(m.fotosElegidas.count))").tag(false)
                }
                .pickerStyle(.segmented)
                Picker("Si ya existe", selection: campo(\.conflicto, .numerar)) {
                    Text("Numerar").tag(Conflicto.numerar)
                    Text("Sobrescribir").tag(Conflicto.sobrescribir)
                    Text("Omitir").tag(Conflicto.omitir)
                }
                .pickerStyle(.segmented)
                if let n = m.notaDeApagadas(soloLaActiva: h.soloLaActiva, conApagadas: h.conApagadas) {
                    Label(n, systemImage: "eye.slash").font(.callout).fixedSize(horizontal: false, vertical: true)
                }
                Text("Nunca sobre un original de la biblioteca.")
                    .font(.caption).foregroundStyle(.secondary)
                if let e = h.errorDeCampos ?? h.error {
                    Label(e, systemImage: "exclamationmark.triangle").foregroundStyle(.red).font(.callout)
                        .fixedSize(horizontal: false, vertical: true)
                }
                HStack {
                    Spacer()
                    Button("Cancelar") { m.hojaExportar = nil }.keyboardShortcut(.cancelAction)
                    Button(h.campos.juntoAlOriginal ? "Exportar junto a cada original" : "Elegir carpeta y exportar…") {
                        m.elegirCarpetaYExportar()
                    }
                    .keyboardShortcut(.defaultAction)
                    .disabled(h.errorDeCampos != nil)
                }
            }
            .padding(20)
            .frame(width: 520)
        }
    }

    @ViewBuilder private func campos(_ c: CamposExportacion) -> some View {
        Picker("Formato", selection: campo(\.campos.formato, .jpeg)) {
            Text("JPEG").tag(CamposExportacion.Formato.jpeg)
            Text("TIFF").tag(CamposExportacion.Formato.tiff)
        }
        .pickerStyle(.segmented)
        if c.formato == .jpeg {
            LabeledContent("Calidad") {
                HStack {
                    Slider(value: Binding(get: { Double(c.calidad) }, set: { m.hojaExportar?.campos.calidad = Int($0.rounded()) }), in: 1...100)
                    Text("\(c.calidad)").monospacedDigit().frame(width: 30, alignment: .trailing)
                }
            }
        } else {
            Picker("Bits", selection: campo(\.campos.bits, 16)) { Text("8").tag(8); Text("16").tag(16) }.pickerStyle(.segmented)
        }
        lista("Espacio de color", campo(\.campos.espacio, ""), CamposExportacion.espacios)
        Toggle("Los blancos y negros, en gris", isOn: campo(\.campos.gris, false))
            .help("Una foto sin color sale con un canal en vez de tres: se ve igual, y un TIFF de 16 bits pesa menos. Una virada o en color sale como siempre.")
        Toggle("Cambiar el tamaño", isOn: Binding(get: { c.tamano != nil }, set: {
            m.hojaExportar?.campos.tamano = $0 ? .init() : nil
            m.hojaExportar?.valorTexto = nil
            m.hojaExportar?.altoTexto = nil
        }))
        if let t = c.tamano {
            lista("Medida", Binding(get: { t.modo }, set: { m.hojaExportar?.campos.tamano?.modo = $0 }), CamposExportacion.modosTamano)
            LabeledContent(t.modo == "percent" ? "Porcentaje" : t.modo == "megapixels" ? "Megapíxeles" : "Píxeles") {
                HStack {
                    TextField("", text: Binding(get: { m.hojaExportar?.valorTexto ?? numero(t.valor) }, set: { s in
                        m.hojaExportar?.valorTexto = s
                        if let v = Double(s.replacingOccurrences(of: ",", with: ".")) { m.hojaExportar?.campos.tamano?.valor = v }
                    }))
                    if t.modo == "dimensions" || t.modo == "widthHeight" {
                        Text("×")
                        TextField("", text: Binding(get: { m.hojaExportar?.altoTexto ?? "\(t.alto)" }, set: { s in
                            m.hojaExportar?.altoTexto = s
                            if let v = Int(s) { m.hojaExportar?.campos.tamano?.alto = v }
                        }))
                    }
                }
            }
            Toggle("No ampliar una foto más pequeña", isOn: Binding(get: { t.noAmpliar }, set: { m.hojaExportar?.campos.tamano?.noAmpliar = $0 }))
        }
        lista("Enfoque de salida", campo(\.campos.enfoque, ""), CamposExportacion.enfoques)
        if c.enfoque != "none" { lista("Cantidad", campo(\.campos.cantidadEnfoque, ""), CamposExportacion.cantidades) }
        lista("Metadatos", campo(\.campos.metadatos, ""), CamposExportacion.politicasMetadatos)
        Toggle("Quitar la ubicación", isOn: campo(\.campos.quitarUbicacion, false))
        TextField("Nombre", text: campo(\.campos.nombre, "{name}"), prompt: Text("{name}"))
            .help("Fichas: \(CamposExportacion.fichas)")
        TextField("Empezar en", value: campo(\.campos.inicio, 1), format: .number)
            .help("El primer número de {seq} y {n}.")
        Picker("Destino", selection: campo(\.campos.juntoAlOriginal, false)) {
            Text("En una carpeta").tag(false)
            Text("Junto al original").tag(true)
        }
        .pickerStyle(.segmented)
        TextField("Subcarpeta", text: campo(\.campos.subcarpeta, ""), prompt: Text("ninguna"))
            .help("Admite las mismas fichas que el nombre, y {date} y {hour} del momento de exportar.")
    }

    /// Los derechos que van al fichero en lugar de los del original (T025). Vacío, el del original.
    @ViewBuilder private func derechos(_ d: CamposExportacion.Derechos) -> some View {
        derecho("Autor", \.autor, d.autor)
        derecho("Copyright", \.copyright, d.copyright)
        Picker("Estado", selection: Binding(get: { d.estado ?? "" }, set: { m.hojaExportar?.campos.derechos.estado = $0.isEmpty ? nil : $0 })) {
            Text("El del original").tag("")
            ForEach(CamposExportacion.estadosDerechos, id: \.0) { Text($0.1).tag($0.0) }
        }
        derecho("Condiciones de uso", \.condiciones, d.condiciones)
        derecho("Enlace", \.enlace, d.enlace)
    }

    /// Un derecho: vacío, el del original. En blanco lo trae una receta que lo quita del fichero, y se dice.
    private func derecho(_ titulo: String, _ k: WritableKeyPath<CamposExportacion.Derechos, String?>, _ valor: String?) -> some View {
        TextField(titulo, text: Binding(get: { valor ?? "" }, set: { m.hojaExportar?.campos.derechos[keyPath: k] = $0.isEmpty ? nil : $0 }),
                  prompt: Text(valor == nil ? "el del original" : "sin él: la receta lo quita"))
    }

    /// Un número como se escribe en la hoja: sin decimales si no los tiene, y con coma.
    private func numero(_ v: Double) -> String {
        v == v.rounded() ? String(Int(v)) : String(v).replacingOccurrences(of: ".", with: ",")
    }

    private func lista(_ titulo: String, _ valor: Binding<String>, _ opciones: [(String, String)]) -> some View {
        Picker(titulo, selection: valor) {
            ForEach(opciones, id: \.0) { Text($0.1).tag($0.0) }
        }
    }

    private func campo<T>(_ k: WritableKeyPath<BorradorExportacion, T>, _ porDefecto: T) -> Binding<T> {
        Binding(get: { m.hojaExportar?[keyPath: k] ?? porDefecto }, set: { m.hojaExportar?[keyPath: k] = $0 })
    }
}

/// El lote que se exporta, al pie de la ventana: cuántas van y cancelar.
struct BarraLote: View {
    var m: Modelo

    var body: some View {
        if let l = m.lote {
            HStack(spacing: 10) {
                ProgressView(value: Double(m.loteHechas), total: Double(max(l.total, 1))).frame(maxWidth: 240)
                Text(l.texto(hechas: m.loteHechas)).font(.callout).monospacedDigit()
                Spacer()
                Button("Cancelar la exportación") { m.cancelarLote() }
            }
            .padding(.horizontal, 14).padding(.vertical, 8)
            .background(.bar)
        }
    }
}
