import CedarDesignSystem
import CedarKit
import SwiftUI

/// La hoja de las máscaras: el nombre de una, o el de unos ajustes guardados (`id`, el suyo) y lo que se hace con ellos. De una
/// carpeta, su nombre y, en `id`, cuántos tiene.
struct BorradorMascara: Equatable {
    enum Modo { case renombrar, guardarAjustes, renombrarAjustes, cambiarAjustes, quitarAjustes, quitarCarpeta }

    let id: Int64
    var texto: String
    var modo = Modo.renombrar
    var error: String?

    var titulo: String {
        switch modo {
        case .renombrar: "Renombrar la máscara"
        case .guardarAjustes: "Guardar los ajustes de esta máscara"
        case .renombrarAjustes: "Renombrar los ajustes guardados"
        case .cambiarAjustes: "¿Cambiar «\(texto)» por los ajustes de esta máscara?"
        case .quitarAjustes: "¿Eliminar los ajustes «\(texto)»?"
        case .quitarCarpeta: "¿Eliminar la carpeta «\(texto)» y \(id == 1 ? "el único que tiene" : "los \(id) que tiene")?"
        }
    }

    /// Las que preguntan no piden nombre.
    var pideNombre: Bool { ![.cambiarAjustes, .quitarAjustes, .quitarCarpeta].contains(modo) }
    var boton: String { modo == .cambiarAjustes ? "Cambiar" : pideNombre ? "Guardar" : "Eliminar" }
}

/// Las máscaras (T069, DT094): ajustes que sólo llegan a una parte de la foto. Las órdenes son las `mask.*` de Lightcraft, por el
/// motor; aquí, cuál está elegida, y cada gesto en un paso de deshacer. Los deslizadores de la elegida son controles como los
/// demás (sus `id` empiezan por `mascara.`): se arrastran, van con las flechas y vuelven a cero igual.
extension Modelo {
    static let seccionMascaras = "mascaras"

    /// Las que se añaden desde el menú.
    static let clasesDeMascara: [(clase: String, nombre: String, corto: String, icono: String)] = [
        ("linear", "Degradado lineal", "Lineal", "square.bottomhalf.filled"),
        ("radial", "Degradado radial", "Radial", "circle.dashed"),
        (clasePincel, "Pincel", "Pincel", "paintbrush.pointed"),
        ("luminanceRange", "Rango de luminancia", "Luminancia", "circle.lefthalf.filled"),
        ("colorRange", "Rango de color", "Color", "eyedropper"),
    ]
    static let clasePincel = "brush"
    /// Con qué se junta una parte a las que hay: el menú, el signo de su fila y cómo se llama en «Deshacer».
    static let operacionesDeMascara: [(op: String, nombre: String, icono: String, paso: String)] = [
        ("add", "Sumar", "plus", "Sumar a la máscara"),
        ("subtract", "Restar", "minus", "Restar de la máscara"),
        ("intersect", "Cruzar", "multiply", "Cruzar con la máscara"),
    ]

    var mascara: Mascara? { mascaras.first { $0.id == mascaraElegida } }

    func esDeMascara(_ id: String) -> Bool { id.hasPrefix(Mascara.prefijo) }
    func esDeRango(_ id: String) -> Bool { id.hasPrefix(Mascara.prefijoRango) }
    /// Los deslizadores de los rangos que lleve la elegida.
    var controlesRangos: [ControlInspector] { mascara?.partes.enumerated().flatMap { Mascara.controlesRango($1.clase, parte: $0) } ?? [] }
    func esDePincel(_ id: String) -> Bool { id.hasPrefix(Pincel.prefijo) }

    /// Varias órdenes seguidas sobre las máscaras, en un solo paso de deshacer. Si una falla, no queda ninguna.
    func ordenMascara(_ ordenes: [(orden: String, parametros: [String: Any])], nombre: String) {
        guard let r = revelado, let i = info else { return }
        do {
            var (d, elegida) = (r, mascaraElegida)
            for o in ordenes {
                (d, elegida) = try d.enmascarando(o.orden, try Modelo.json(o.parametros), elegida: elegida, ancho: i.width, alto: i.height)
            }
            confirmar(.proceso2(d), desde: documento, nombre: nombre)
            elegirMascara(elegida)
        } catch { aviso = "\(nombre): \(error)" }
    }

    func ordenMascara(_ orden: String, _ parametros: [String: Any] = [:], nombre: String) {
        ordenMascara([(orden, parametros)], nombre: nombre)
    }

    /// Elige una (o ninguna). No cambia el documento: no es un paso de deshacer.
    func elegirMascara(_ id: Int64?) {
        guard id != mascaraElegida else { return }
        // El paso de una flecha en curso es de la que se deja.
        if let c = controlElegido, esDeMascara(c) { elegirControl(nil) }
        mascaraElegida = mascaras.contains { $0.id == id } ? id : nil
    }

    func anadirMascara(_ clase: String) {
        guard let c = Self.clasesDeMascara.first(where: { $0.clase == clase }) else { return }
        ordenMascara("mask.add", ["kind": clase, "name": Mascara.nombreLibre(c.corto, entre: mascaras)], nombre: "Añadir máscara")
    }

    /// Otra parte de la elegida, en el centro.
    func anadirParte(_ clase: String, _ op: String) {
        guard let x = mascara, let o = Self.operacionesDeMascara.first(where: { $0.op == op }) else { return }
        ordenMascara("mask.addComponent", ["id": x.id, "kind": clase, "op": op], nombre: o.paso)
    }

    /// Quita una parte. La que queda la primera pasa a sumar: restar o cruzar con nada dejaría la máscara vacía.
    func quitarParte(_ x: Mascara, _ k: Int) {
        var ordenes: [(orden: String, parametros: [String: Any])] = [("mask.component", ["id": x.id, "component": k, "action": "delete"])]
        if k == 0, x.partes.count > 1, x.partes[1].operacion != "add" {
            ordenes.append(("mask.component", ["id": x.id, "component": 0, "action": "op", "op": "add"]))
        }
        // Las de detrás cambian de sitio: el cuentagotas apuntaría a otra.
        if pinchando { dibujarMascara(nil) }
        ordenMascara(ordenes, nombre: "Quitar una parte")
    }

    func duplicarMascara(_ x: Mascara, invertida: Bool) {
        ordenMascara([("mask.duplicate", ["id": x.id, "invert": invertida]),
                      ("mask.rename", ["name": Mascara.nombreLibre("\(x.nombre), copia", entre: mascaras)])],
                     nombre: invertida ? "Duplicar e invertir la máscara" : "Duplicar la máscara")
    }

    /// Los ajustes de la elegida, todos a cero; la forma se queda.
    func restablecerMascara(_ x: Mascara) {
        let ceros = Dictionary(uniqueKeysWithValues: controlesMascara.map { (String($0.id.dropFirst(Mascara.prefijo.count)), $0.defecto) })
        ordenMascara("mask.adjust", ["id": x.id, "values": ceros], nombre: "Restablecer la máscara")
    }

    /// Guarda el nombre de la hoja; uno vacío la deja como estaba.
    func guardarNombreMascara() {
        guard let h = hojaMascara else { return }
        hojaMascara = nil
        let n = h.texto.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !n.isEmpty, n != mascaras.first(where: { $0.id == h.id })?.nombre else { return }
        let elegida = mascaraElegida
        ordenMascara("mask.rename", ["id": h.id, "name": n], nombre: "Renombrar la máscara")
        elegirMascara(elegida)
    }
}

/// «Máscaras», en el inspector: añadir, la lista y los deslizadores de la elegida.
struct SeccionMascaras: View {
    var m: Modelo

    var body: some View {
        Section {
            DisclosureGroup(isExpanded: abierta(Modelo.seccionMascaras, \.desplegadas)) {
                Menu("Añadir máscara") {
                    ForEach(Modelo.clasesDeMascara, id: \.clase) { c in
                        Button { m.dibujarMascara(c.clase) } label: { Label(c.nombre, systemImage: c.icono) }
                    }
                }
                .fixedSize()
                .frame(maxWidth: .infinity, alignment: .leading)
                if m.pintando {
                    AjustesPincel(m: m)
                } else if m.pinchando {
                    AjustesCuentagotas(m: m, color: m.dibujandoMascara == "colorRange")
                } else if let clase = m.dibujandoMascara {
                    VStack(alignment: .leading, spacing: 6) {
                        Text(clase == "linear" ? "Arrastra sobre la foto: desde donde el efecto es entero hasta donde acaba."
                             : "Arrastra sobre la foto: desde el centro hacia fuera.")
                            .font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                        HStack {
                            Button("Ponerla en el centro") { m.ponerEnElCentro(clase) }.help("También con Intro")
                            Button("Cancelar") { m.dibujarMascara(nil) }.help("También con Esc")
                        }
                    }
                }
                ForEach(m.mascaras) { FilaMascara(m: m, x: $0) }
                if !m.mascaras.isEmpty {
                    Toggle("Ver dónde llega (O)", isOn: Binding(get: { m.verMascara }, set: { m.verMascara = $0 }))
                        .help("Sin esto, sólo se ve mientras la máscara no tiene ajustes")
                    Picker("De color", selection: Binding(get: { m.colorMascara }, set: { m.colorMascara = $0 })) {
                        ForEach(ColorMascara.allCases) { Text($0.nombre).tag($0) }
                    }
                    .help("Con qué se pinta dónde llega. En una foto muy roja, el rojo no se distingue.")
                }
                if let x = m.mascara {
                    if m.asaMascara != nil {
                        Text("Las flechas mueven el asa del aro un paso (⇧, diez). Tab pasa a la siguiente y Esc la suelta.")
                            .font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                    }
                    PartesMascara(m: m, x: x)
                    MenuAjustesGuardados(m: m)
                    ForEach(m.controlesMascara.filter(\.esencial)) { DeslizadorRevelado(m: m, c: $0) }
                    DisclosureGroup("Más", isExpanded: abierta(Modelo.seccionMascaras, \.masDesplegadas)) {
                        ForEach(m.controlesMascara.filter { !$0.esencial }) { DeslizadorRevelado(m: m, c: $0) }
                    }
                    Button("Restablecer la máscara") { m.restablecerMascara(x) }
                        .help("Sus ajustes a cero; la forma se queda.")
                } else if !m.mascaras.isEmpty {
                    Text("Elige una para ver sus ajustes.").font(.caption).foregroundStyle(.secondary)
                }
            } label: {
                Text("Máscaras").font(.headline)
            }
        }
    }

    private func abierta(_ id: String, _ que: ReferenceWritableKeyPath<Modelo, Set<String>>) -> Binding<Bool> {
        Binding(get: { m[keyPath: que].contains(id) },
                set: { if $0 { m[keyPath: que].insert(id) } else { m[keyPath: que].remove(id) } })
    }
}

/// El pincel en la mano: pintar o borrar, y cómo es.
struct AjustesPincel: View {
    @Bindable var m: Modelo

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            Picker("Pincel", selection: $m.pincel.borra) {
                Text("Pintar").tag(false)
                Text("Borrar").tag(true)
            }
            .pickerStyle(.segmented).labelsHidden()
            Text("Pinta sobre la foto. ⌥ hace lo contrario, ⇧ y clic sigue en recta desde el último trazo, y [ y ] cambian el tamaño.")
                .font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
        }
        ForEach(Pincel.controles) { DeslizadorRevelado(m: m, c: $0) }
        Button("Hecho") { m.dibujarMascara(nil) }.help("Suelta el pincel. También con Intro o Esc")
    }
}

/// El cuentagotas de los rangos en la mano (M5).
struct AjustesCuentagotas: View {
    var m: Modelo
    let color: Bool

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            Text(color ? "Pincha en la foto el color que quieras. ⇧ y clic añade otro, hasta cinco."
                 : "Pincha en la foto un tono. ⇧ y clic ensancha el rango hasta otro.")
                .font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            HStack {
                if !color, m.parteRango == nil {
                    Button("Las altas luces") { m.ponerEnElCentro("luminanceRange") }.help("Sin pinchar: los tonos más claros de la foto. También con Intro")
                }
                Button(m.parteRango == nil ? "Cancelar" : "Hecho") { m.dibujarMascara(nil) }.help("Suelta el cuentagotas. También con Esc")
            }
        }
    }
}

/// Un rango de la elegida: el cuentagotas, dónde cae y sus deslizadores.
struct AjustesRango: View {
    var m: Modelo
    let k: Int
    let p: Mascara.Parte

    var body: some View {
        let controles = Mascara.controlesRango(p.clase, parte: k), suyo = m.pinchando && m.parteRango == k
        HStack {
            if p.clase == "colorRange" {
                let n = p.rango?.muestras ?? 0
                Text(n == 0 ? "Ningún color" : n == 1 ? "Un color" : "\(n) colores").foregroundStyle(.secondary)
            } else {
                BarraTonos(desde: m.celda(controles[0]), hasta: m.celda(controles[1]))
            }
            Spacer(minLength: 8)
            Button { m.dibujarMascara(suyo ? nil : p.clase, parte: suyo ? nil : k) } label: { Label("Cuentagotas", systemImage: "eyedropper").labelStyle(.iconOnly) }
                .tint(suyo ? .accentColor : nil).help(p.clase == "colorRange" ? "Elegir el color en la foto" : "Elegir el tono en la foto")
        }
        .padding(.horizontal, 6)
        ForEach(controles) { DeslizadorRevelado(m: m, c: $0) }
    }
}

/// De negro a blanco, y qué trozo coge el rango. Lee sólo sus dos celdas (B4).
struct BarraTonos: View {
    let desde: CeldaControl
    let hasta: CeldaControl

    var body: some View {
        GeometryReader { g in
            let (a, b) = (desde.valor / 100 * g.size.width, hasta.valor / 100 * g.size.width)
            LinearGradient(colors: [.black, .white], startPoint: .leading, endPoint: .trailing).clipShape(RoundedRectangle(cornerRadius: 3))
            RoundedRectangle(cornerRadius: 3).strokeBorder(Color.accentColor, lineWidth: 2).frame(width: max(b - a, 4)).offset(x: a)
        }
        .frame(height: 14)
        .accessibilityLabel("De \(Int(desde.valor)) a \(Int(hasta.valor)), de negro a blanco")
    }
}

/// De qué está hecha la elegida: sus partes, si son varias, y lo que se le puede añadir.
struct PartesMascara: View {
    var m: Modelo
    let x: Mascara

    var body: some View {
        ForEach(Array(x.partes.enumerated()), id: \.offset) { k, p in
            if x.partes.count > 1 { fila(k, p) }
            if Mascara.rangos.contains(p.clase) { AjustesRango(m: m, k: k, p: p) }
        }
        HStack {
            Menu("Añadir a ésta") {
                ForEach(Modelo.operacionesDeMascara, id: \.op) { o in
                    Section(o.nombre) {
                        ForEach(Modelo.clasesDeMascara, id: \.clase) { c in
                            Button { m.dibujarMascara(c.clase, op: o.op) } label: { Label("\(o.nombre): \(c.corto.lowercased())", systemImage: c.icono) }
                        }
                    }
                }
            }
            .fixedSize()
            if !m.pintando, x.partes.contains(where: { $0.clase == Modelo.clasePincel }) {
                Button("Pintar") { m.dibujarMascara(Modelo.clasePincel, enLaElegida: true) }.help("Más trazos en el pincel de esta máscara")
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    private func fila(_ k: Int, _ p: Mascara.Parte) -> some View {
        let clase = Modelo.clasesDeMascara.first { $0.clase == p.clase }, op = Modelo.operacionesDeMascara.first { $0.op == p.operacion }
        func orden(_ accion: String, _ mas: [String: Any] = [:], _ nombre: String) {
            m.ordenMascara("mask.component", ["id": x.id, "component": k, "action": accion].merging(mas) { a, _ in a }, nombre: nombre)
        }
        return HStack(spacing: 6) {
            // La primera es el punto de partida: no se suma a nada.
            Image(systemName: k == 0 ? "circle.fill" : op?.icono ?? "plus").font(.caption).frame(width: 14)
                .accessibilityLabel(k == 0 ? "La primera" : op?.nombre ?? "")
            Label(p.nombre ?? clase?.corto ?? "Otra", systemImage: clase?.icono ?? "square.dashed").lineLimit(1)
            if p.invertida { Image(systemName: "circle.righthalf.filled.inverse").foregroundStyle(.secondary).accessibilityLabel("invertida") }
            Spacer(minLength: 0)
            Menu {
                if k > 0 {
                    ForEach(Modelo.operacionesDeMascara.filter { $0.op != p.operacion }, id: \.op) { o in Button(o.nombre) { orden("op", ["op": o.op], o.paso) } }
                }
                Button(p.invertida ? "Dejar de invertir" : "Invertir") { orden("invert", [:], "Invertir una parte") }
                Divider()
                Button("Quitar", role: .destructive) { m.quitarParte(x, k) }
            } label: { Image(systemName: "ellipsis") }
                .menuStyle(.borderlessButton).menuIndicator(.hidden).fixedSize()
                .accessibilityLabel("Acciones de la parte \(k + 1)")
        }
        .padding(.leading, 18)
    }
}

/// Una máscara de la lista: verla u ocultarla, elegirla con un clic y, en su menú, lo demás.
struct FilaMascara: View {
    var m: Modelo
    let x: Mascara

    var body: some View {
        let elegida = m.mascaraElegida == x.id
        HStack(spacing: 8) {
            Button { m.ordenMascara("mask.visible", ["id": x.id, "visible": !x.visible], nombre: x.visible ? "Ocultar la máscara" : "Ver la máscara") } label: {
                Image(systemName: x.visible ? "eye" : "eye.slash")
            }
            .buttonStyle(.borderless)
            .help(x.visible ? "Ocultar: sus ajustes dejan de verse, sin borrarlos" : "Volver a verla")
            Button { m.elegirMascara(elegida ? nil : x.id) } label: {
                HStack(spacing: 6) {
                    Image(systemName: Modelo.clasesDeMascara.first { $0.clase == x.partes.first?.clase }?.icono ?? "square.dashed")
                    Text(x.nombre).lineLimit(1).truncationMode(.middle)
                    if x.invertida {
                        Image(systemName: "circle.righthalf.filled.inverse").foregroundStyle(.secondary)
                            .help("Invertida: llega adonde la forma no llega").accessibilityLabel("invertida")
                    }
                    Spacer(minLength: 0)
                }
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityAddTraits(elegida ? .isSelected : [])
            Menu { acciones } label: { Image(systemName: "ellipsis") }
                .menuStyle(.borderlessButton).menuIndicator(.hidden).fixedSize()
                .accessibilityLabel("Acciones de \(x.nombre)")
        }
        .opacity(x.visible ? 1 : 0.6)
        .padding(.horizontal, 6).padding(.vertical, 3)
        .background(RoundedRectangle(cornerRadius: 6).fill(Tema.cedro.opacity(elegida ? 0.18 : 0)))
        .contextMenu { acciones }
    }

    @ViewBuilder private var acciones: some View {
        Button("Renombrar…") { m.hojaMascara = BorradorMascara(id: x.id, texto: x.nombre) }
        Button(x.invertida ? "Dejar de invertir" : "Invertir") { m.ordenMascara("mask.invert", ["id": x.id], nombre: "Invertir la máscara") }
        Button("Duplicar") { m.duplicarMascara(x, invertida: false) }
        Button("Duplicar e invertir") { m.duplicarMascara(x, invertida: true) }
        if m.mascaras.count > 1 {
            Button("Subir") { m.moverMascara(x, -1) }.disabled(m.mascaras.first?.id == x.id)
            Button("Bajar") { m.moverMascara(x, 1) }.disabled(m.mascaras.last?.id == x.id)
        }
        Divider()
        Button("Eliminar", role: .destructive) { m.ordenMascara("mask.delete", ["id": x.id], nombre: "Eliminar la máscara") }
    }
}

struct HojaMascara: View {
    var m: Modelo
    @Estado private var ultima = BorradorMascara(id: 0, texto: "")

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            let h = m.hojaMascara ?? ultima
            Text(h.titulo).font(.headline).fixedSize(horizontal: false, vertical: true)
            if h.pideNombre {
                TextField("Nombre", text: Binding(get: { m.hojaMascara?.texto ?? "" }, set: { m.hojaMascara?.texto = $0 }))
            } else {
                Text("Las máscaras donde ya se pusieron no cambian.").foregroundStyle(.secondary)
            }
            if let e = h.error { Text(e).foregroundStyle(.red).fixedSize(horizontal: false, vertical: true) }
            HStack {
                Spacer()
                Button("Cancelar") { m.hojaMascara = nil }.keyboardShortcut(.cancelAction)
                // Con Intro no se pierde nada: las que preguntan se aceptan con el ratón.
                Button(h.boton) { m.aceptarHojaMascara() }.keyboardShortcut(h.pideNombre ? .defaultAction : nil)
            }
        }
        .padding(20)
        .frame(width: 320)
        // Al cerrarse, la hoja se dibuja una vez más sin borrador: que no cambie de título mientras se va.
        .onAppear { if let h = m.hojaMascara { ultima = h } }
    }
}
