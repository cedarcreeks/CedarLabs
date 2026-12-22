import SwiftUI

/// `@State` en el SDK de macOS 27 es una macro cuya implementación (`SwiftUIMacros`) sólo trae Xcode; con las Command
/// Line Tools no compila («plugin for module 'SwiftUIMacros' not found», medido el 15-dic). El tipo `State` sigue siendo
/// un envoltorio de propiedad, y a través de un alias se usa como tal: mismo comportamiento, sin la macro (DT016).
typealias Estado = SwiftUI.State
