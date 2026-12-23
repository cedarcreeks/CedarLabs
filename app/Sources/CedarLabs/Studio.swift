import AppKit
import CedarDesignSystem
import CedarKit
import SwiftUI

/// Studio: adquisición y organización (§6.1). Desde 0.2, por carretes (§26.2; I13.3): cada uno con sus datos y sus
/// fotogramas por número, y las fotos sueltas aparte. Se escanea con el Epson V100 (B2, DT063) o se importan ficheros.
struct Studio: View {
    @Bindable var m: Modelo

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 22) {
                HStack(alignment: .firstTextBaseline) {
                    Text("Biblioteca").font(.title2.weight(.semibold))
                    Text(Studio.recuento(fotos: m.fotos.count, carretes: m.carretes.count)).foregroundStyle(.secondary)
                    Spacer()
                    Button("Presets y recetas…") { m.abrirMuestras() }
                        .help("Qué hace cada preset y cada receta de Fujifilm, sobre fotos de muestra. También con ⌘⇧M.")
                    Button("Nuevo carrete…") { m.nuevoCarrete() }
                    Button("Escanear…") { m.abrirEscaner() }
                    if !Modelo.sinCamara {
                        Button("De la cámara…") { m.abrirCamara() }
                            .help("Copia fotos de una Fujifilm X por la wifi de la cámara, con Fujilink. De la cámara sólo lee.")
                    }
                    Button("Importar…") { m.dialogoImportar() }.keyboardShortcut("o")
                }
                if m.fotos.isEmpty && m.carretes.isEmpty {
                    Text("Todavía no hay fotos. Importa TIFF de 8 o 16 bits, JPEG o PNG: se guardan por referencia, sin copiarlos ni tocarlos.")
                        .foregroundStyle(.secondary)
                }
                ForEach(m.carretes) { c in SeccionCarrete(m: m, carrete: c) }
                let sueltas = m.fotos(deCarrete: nil)
                if !sueltas.isEmpty {
                    VStack(alignment: .leading, spacing: 10) {
                        Text(m.carretes.isEmpty ? "Fotos" : "Sueltas").font(.headline)
                        RejillaFotos(m: m, fotos: sueltas)
                    }
                }
                GroupBox {
                    HStack(alignment: .top, spacing: 12) {
                        Image(systemName: "scanner").font(.title2).foregroundStyle(.secondary)
                        VStack(alignment: .leading, spacing: 4) {
                            Text("Escáner").font(.headline)
                            Text("El Epson V100, con el driver de Captura de Imagen de Epson (ICA Scanner Driver 5.8.23, de la página del V100 en Epson). La película se escanea sin invertir y entra en el carrete que elijas.")
                                .foregroundStyle(.secondary)
                        }
                        Spacer()
                        Button("Escanear…") { m.abrirEscaner() }
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                }
            }
            .padding(24)
        }
        .onAppear { m.cargarMiniaturas() }
        .sheet(isPresented: Binding(get: { m.hojaCarrete != nil }, set: { if !$0 { m.hojaCarrete = nil } })) {
            HojaCarrete(m: m)
        }
        .confirmationDialog(
            "¿Borrar el carrete «\(m.carreteABorrar?.name ?? "")»?",
            isPresented: Binding(get: { m.carreteABorrar != nil }, set: { if !$0 { m.carreteABorrar = nil } }),
            presenting: m.carreteABorrar
        ) { c in
            Button("Borrar el carrete", role: .destructive) { m.borrarCarrete(c) }
            Button("Cancelar", role: .cancel) { m.carreteABorrar = nil }
        } message: { c in
            Text(c.frames == 0 ? "El carrete no tiene fotos. Se pierden sus datos."
                 : "Sus \(c.frames) fotos quedan sueltas, con sus versiones y sus ajustes. Se pierden los datos del carrete.")
        }
    }

    static func recuento(fotos: Int, carretes: Int) -> String {
        let f = "\(fotos) foto\(fotos == 1 ? "" : "s")"
        return carretes == 0 ? f : f + " · \(carretes) carrete\(carretes == 1 ? "" : "s")"
    }
}

/// Un carrete en Studio: su nombre, sus datos en una línea y sus fotogramas por número.
struct SeccionCarrete: View {
    @Bindable var m: Modelo
    let carrete: Carrete

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack(alignment: .firstTextBaseline, spacing: 10) {
                Image(systemName: "film").foregroundStyle(.secondary)
                Text(carrete.name).font(.headline)
                Text(carrete.resumen).foregroundStyle(.secondary).lineLimit(1)
                Spacer()
                Menu {
                    Button("Elegir sus fotos") { Task { await m.elegirFotos(deCarrete: carrete.id) } }
                        .disabled(m.fotos(deCarrete: carrete.id).isEmpty)
                    Button("Editar el carrete…") { m.editarCarrete(carrete) }
                    Button("Borrar el carrete…", role: .destructive) { m.carreteABorrar = carrete }
                } label: { Image(systemName: "ellipsis.circle") }
                    .menuStyle(.borderlessButton).fixedSize()
            }
            if let notas = carrete.notes { Text(notas).font(.callout).foregroundStyle(.secondary) }
            let fotos = m.fotos(deCarrete: carrete.id)
            if fotos.isEmpty {
                Text("Sin fotogramas todavía.").font(.callout).foregroundStyle(.tertiary)
            } else {
                RejillaFotos(m: m, fotos: fotos)
            }
        }
    }
}

struct RejillaFotos: View {
    var m: Modelo
    let fotos: [Foto]
    private let columnas = [GridItem(.adaptive(minimum: 200, maximum: 280), spacing: 14)]

    var body: some View {
        LazyVGrid(columns: columnas, spacing: 14) {
            ForEach(fotos) { f in
                Miniatura(m: m, foto: f, grande: true)
                    .onTapGesture(count: 2) { Task { await m.pulsar(f.id, []); m.espacio = .darkroom } }
                    .onTapGesture {
                        let mods = NSEvent.modifierFlags  // los del clic: al llegar la tarea, ya podrían ser otros
                        Task { await m.pulsar(f.id, mods) }
                    }
            }
        }
    }
}

/// La hoja de un carrete: crear uno o cambiar sus datos (§26.2). Sólo el nombre es obligatorio; la fecha es libre
/// («2026-05», «verano de 2024»), como la guarda el motor.
struct HojaCarrete: View {
    @Bindable var m: Modelo

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            Text(m.hojaCarrete?.carrete == nil ? "Nuevo carrete" : "Editar el carrete").font(.headline)
            Form {
                campo("Nombre", \.nombre)
                campo("Fabricante", \.fabricante)
                campo("Emulsión", \.emulsion)
                campo("ISO nominal", \.isoNominal)
                campo("ISO de exposición", \.isoExpuesto)
                campo("Proceso", \.proceso)
                campo("Fecha", \.fecha)
                campo("Notas", \.notas)
            }
            if let e = m.hojaCarrete?.error {
                Label(e, systemImage: "exclamationmark.triangle").foregroundStyle(.red).font(.callout)
                    .fixedSize(horizontal: false, vertical: true)
            }
            HStack {
                Spacer()
                Button("Cancelar") { m.hojaCarrete = nil }.keyboardShortcut(.cancelAction)
                Button(m.hojaCarrete?.carrete == nil ? "Crear" : "Guardar") { m.guardarHojaCarrete() }
                    .keyboardShortcut(.defaultAction)
                    .disabled((m.hojaCarrete?.nombre ?? "").trimmingCharacters(in: .whitespaces).isEmpty)
            }
        }
        .padding(20)
        .frame(width: 420)
    }

    private func campo(_ titulo: String, _ k: WritableKeyPath<BorradorCarrete, String>) -> some View {
        TextField(titulo, text: Binding(get: { m.hojaCarrete?[keyPath: k] ?? "" }, set: { m.hojaCarrete?[keyPath: k] = $0 }))
    }
}

struct Miniatura: View {
    var m: Modelo
    let foto: Foto
    var grande = false

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            ZStack {
                Tema.fondoVisor
                if let img = m.miniaturas[foto.id] {
                    Image(decorative: img, scale: 1).resizable().aspectRatio(contentMode: .fit)
                } else {
                    ProgressView().controlSize(.small)
                }
            }
            .aspectRatio(grande ? 1.4 : 1.5, contentMode: .fit)
            .clipShape(RoundedRectangle(cornerRadius: 4))
            .overlay(RoundedRectangle(cornerRadius: 4).stroke(borde, lineWidth: 2.5))
            if grande {
                Text((foto.number.map { "\($0) · " } ?? "") + foto.nombre).font(.callout).lineLimit(1)
                Text("\(foto.width) × \(foto.height) · \(foto.bits) bits · \(foto.format)\(foto.has_edit ? " · editada" : "")"
                     + (foto.roll_id.map { m.compartidas[$0] != nil } == true ? (m.siguen[foto.id] == true ? " · sigue al carrete" : " · excepción") : ""))
                    .font(.caption).foregroundStyle(.secondary)
            }
        }
        .contentShape(Rectangle())
        .accessibilityLabel(foto.nombre)
    }

    /// La activa, con el color de la marca; las demás elegidas, con él más tenue.
    private var borde: Color {
        if foto.id == m.seleccion { return Tema.cedro }
        return m.elegidas.contains(foto.id) ? Tema.cedro.opacity(0.45) : .clear
    }
}

/// La hoja del número de un fotograma (E2).
struct HojaNumero: View {
    @Bindable var m: Modelo

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            Text("Número del fotograma").font(.headline)
            TextField("Número", text: Binding(get: { m.hojaNumero?.texto ?? "" }, set: { m.hojaNumero?.texto = $0 }))
            if let e = m.hojaNumero?.error {
                Label(e, systemImage: "exclamationmark.triangle").foregroundStyle(.red).font(.callout)
                    .fixedSize(horizontal: false, vertical: true)
            }
            HStack {
                Spacer()
                Button("Cancelar") { m.hojaNumero = nil }.keyboardShortcut(.cancelAction)
                Button("Guardar") { m.guardarNumero() }.keyboardShortcut(.defaultAction)
            }
        }
        .padding(20)
        .frame(width: 300)
    }
}

/// La hoja de una versión nueva o de un nombre nuevo (E5). El error del motor (vacío, repetido) se dice aquí.
struct HojaVersion: View {
    @Bindable var m: Modelo

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            Text(m.hojaVersion?.modo == .nueva ? "Nueva versión, copia de la actual" : "Renombrar la versión").font(.headline)
            TextField("Nombre", text: Binding(get: { m.hojaVersion?.texto ?? "" }, set: { m.hojaVersion?.texto = $0 }))
            if let e = m.hojaVersion?.error {
                Label(e, systemImage: "exclamationmark.triangle").foregroundStyle(.red).font(.callout)
                    .fixedSize(horizontal: false, vertical: true)
            }
            HStack {
                Spacer()
                Button("Cancelar") { m.hojaVersion = nil }.keyboardShortcut(.cancelAction)
                Button(m.hojaVersion?.modo == .nueva ? "Crear" : "Guardar") { m.guardarHojaVersion() }.keyboardShortcut(.defaultAction)
            }
        }
        .padding(20)
        .frame(width: 320)
    }
}

/// La tira de fotogramas, abajo (§7.1).
struct Tira: View {
    var m: Modelo
    var body: some View {
        ScrollViewReader { proxy in
            ScrollView(.horizontal) {
                LazyHStack(spacing: 8) {
                    ForEach(m.ordenStudio) { f in
                        Miniatura(m: m, foto: f).frame(height: 72)
                            .onTapGesture {
                                let mods = NSEvent.modifierFlags
                                Task { await m.pulsar(f.id, mods) }
                            }
                            .id(f.id)
                    }
                }
                .padding(.horizontal, 10).padding(.vertical, 8)
            }
            .onChange(of: m.seleccion) { _, id in withAnimation { proxy.scrollTo(id, anchor: .center) } }
        }
        .frame(height: 90)
        .background(.bar)
        .onAppear { m.cargarMiniaturas() }
    }
}
