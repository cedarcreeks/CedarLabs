//! Los últimos documentos leídos, por su texto (T071). La app pasa el documento como texto en cada llamada, y en un paso de un
//! arrastre lo pasa seis o siete veces: leerlo cada vez costaba más que revelar cuando lleva muchos trazos de pincel.
//!
//! La clave es el texto entero, no un resumen: el mismo texto da siempre el mismo documento, así que no hay nada que caducar.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use cedar_develop::Document;
use cedar_engine::Result;

/// Cuántos: el de antes del gesto, el de ahora, el de la vista en curso y el «antes», con algo de sitio.
const CUANTOS: usize = 6;

pub struct Leidos {
    lista: Mutex<Vec<(Box<str>, Arc<Document>)>>,
    leidas: AtomicU64,
}

impl Leidos {
    pub const fn new() -> Self {
        Leidos { lista: Mutex::new(Vec::new()), leidas: AtomicU64::new(0) }
    }

    /// Lo mismo que `Document::from_json(texto)`. Un texto que no vale da su error cada vez, y no ocupa sitio.
    pub fn documento(&self, texto: &str) -> Result<Arc<Document>> {
        if let Some(d) = self.guardado(texto) {
            return Ok(d);
        }
        // Se lee fuera del candado: dos hilos con el mismo texto nuevo lo leen los dos, y no se esperan.
        self.leidas.fetch_add(1, Ordering::Relaxed);
        let d = Arc::new(Document::from_json(texto)?);
        let mut l = self.lista.lock().unwrap_or_else(PoisonError::into_inner);
        if !l.iter().any(|(t, _)| **t == *texto) {
            if l.len() >= CUANTOS {
                l.remove(0);
            }
            l.push((texto.into(), d.clone()));
        }
        Ok(d)
    }

    /// El que ya se leyó, que pasa a ser el último usado.
    fn guardado(&self, texto: &str) -> Option<Arc<Document>> {
        let mut l = self.lista.lock().unwrap_or_else(PoisonError::into_inner);
        let i = l.iter().rposition(|(t, _)| **t == *texto)?;
        let x = l.remove(i);
        let d = x.1.clone();
        l.push(x);
        Some(d)
    }

    pub fn leidas(&self) -> u64 {
        self.leidas.load(Ordering::Relaxed)
    }

    pub fn olvidar(&self) {
        self.lista.lock().unwrap_or_else(PoisonError::into_inner).clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn con_exposicion(v: f64) -> String {
        let Document::V2(mut d) = Document::from(cedar_develop::Develop::neutral()) else { unreachable!() };
        d.set("light.exposure", v).unwrap();
        Document::V2(d).to_json()
    }

    #[test]
    fn el_mismo_texto_se_lee_una_vez() {
        let (l, t) = (Leidos::new(), con_exposicion(0.5));
        for _ in 0..5 {
            assert_eq!(*l.documento(&t).unwrap(), Document::from_json(&t).unwrap());
        }
        assert_eq!(l.leidas(), 1);
    }

    /// Mismo largo y una cifra distinta: el texto entero cuenta.
    #[test]
    fn otro_texto_es_otro_documento() {
        let l = Leidos::new();
        let (a, b) = (con_exposicion(0.51), con_exposicion(0.52));
        assert_eq!(a.len(), b.len());
        for t in [&a, &b, &a, &b] {
            assert_eq!(*l.documento(t).unwrap(), Document::from_json(t).unwrap());
        }
        assert_eq!(l.leidas(), 2);
    }

    /// El que se usa se queda; el que lleva más tiempo sin usarse, sale.
    #[test]
    fn sale_el_que_lleva_mas_sin_usarse() {
        let l = Leidos::new();
        let base = con_exposicion(1.5);
        l.documento(&base).unwrap();
        for n in 0..40 {
            l.documento(&con_exposicion(0.01 * n as f64)).unwrap();
            l.documento(&base).unwrap();
        }
        assert_eq!(l.leidas(), 41, "el de partida, una vez");
        assert_eq!(l.lista.lock().unwrap().len(), CUANTOS);
        l.documento(&con_exposicion(0.0)).unwrap();
        assert_eq!(l.leidas(), 42, "el primero ya no estaba");
    }

    #[test]
    fn un_texto_que_no_vale_da_su_error_siempre() {
        let l = Leidos::new();
        for _ in 0..3 {
            let e = l.documento("{\"schema\":2,\"nada\":1}").unwrap_err().to_string();
            assert_eq!(e, Document::from_json("{\"schema\":2,\"nada\":1}").unwrap_err().to_string());
        }
        assert_eq!((l.leidas(), l.lista.lock().unwrap().len()), (3, 0));
    }

    #[test]
    fn desde_varios_hilos_cada_uno_recibe_el_suyo() {
        let l = Leidos::new();
        std::thread::scope(|s| {
            for h in 0..8 {
                let l = &l;
                s.spawn(move || {
                    for n in 0..60 {
                        let t = con_exposicion(0.1 * ((n * (h + 1)) % 9) as f64);
                        assert_eq!(*l.documento(&t).unwrap(), Document::from_json(&t).unwrap());
                    }
                });
            }
        });
        assert!(l.lista.lock().unwrap().len() <= CUANTOS);
    }
}
