//! T050: las recetas de Fujifilm. Cada una señala un preset de fábrica y lleva la ficha de lo que hay que poner en la cámara.
//! Criterio escrito antes (`docs/PENDIENTES.md`, T050): F1, el preset existe y no hay dos versiones de sus ajustes; F2, cada
//! valor es uno que la X-T30 II admite; F4, la ficha dice que está sin probar mientras no haya un par medido.

use std::collections::BTreeSet;

use cedar_develop::presets;
use cedar_develop::recetas_camara::{RECETAS, recetas_json};

/// Lo que admite la X-T30 II, copiado de su manual en línea (fujifilm-dsc.com, X-T30 II, «Image quality setting», leído el
/// 22-dic-2026), no del código: es el juez.
fn admite(menu: &str, valor: &str) -> bool {
    let uno = |l: &[&str]| l.contains(&valor);
    // un número con su signo, como lo enseña la cámara: «+3», «0», «-4»
    let entre = |a: i32, b: i32| {
        valor.parse::<i32>().is_ok_and(|n| (a..=b).contains(&n) && (n <= 0 || valor.starts_with('+')) && valor != "-0")
    };
    match menu {
        "IMAGE SIZE" => uno(&["3:2", "16:9", "1:1"]),
        "IMAGE QUALITY" => uno(&["FINE", "NORMAL", "FINE + RAW", "NORMAL + RAW", "RAW"]),
        "FILM SIMULATION" => uno(&[
            "PROVIA/STANDARD",
            "Velvia/VIVID",
            "ASTIA/SOFT",
            "CLASSIC CHROME",
            "PRO Neg. Hi",
            "PRO Neg. Std",
            "CLASSIC Neg.",
            "ETERNA/CINEMA",
            "ETERNA BLEACH BYPASS",
            "ACROS",
            "ACROS+Ye FILTER",
            "ACROS+R FILTER",
            "ACROS+G FILTER",
            "MONOCHROME",
            "MONOCHROME+Ye FILTER",
            "MONOCHROME+R FILTER",
            "MONOCHROME+G FILTER",
            "SEPIA",
        ]),
        "GRAIN EFFECT" => uno(&["OFF", "WEAK, SMALL", "WEAK, LARGE", "STRONG, SMALL", "STRONG, LARGE"]),
        "COLOR CHROME EFFECT" | "COLOR CHROME FX BLUE" => uno(&["OFF", "WEAK", "STRONG"]),
        "WHITE BALANCE" => {
            uno(&["AUTO", "WHITE PRIORITY", "AMBIENCE PRIORITY", "DAYLIGHT", "SHADE", "INCANDESCENT", "UNDERWATER"])
                || valor
                    .strip_suffix(" K")
                    .and_then(|k| k.parse::<u32>().ok())
                    .is_some_and(|k| (2500..=10_000).contains(&k) && k % 10 == 0)
        }
        "DYNAMIC RANGE" => uno(&["AUTO", "100%", "200%", "400%"]),
        "TONE CURVE: HIGHLIGHTS" | "TONE CURVE: SHADOWS" => entre(-2, 4),
        "COLOR" | "SHARPNESS" | "HIGH ISO NR" => entre(-4, 4),
        "CLARITY" => entre(-5, 5),
        // su margen no está en el texto del manual (sólo en una imagen): aquí sólo la forma, y la ficha lo avisa
        "WB SHIFT" => valor.starts_with("R ") && valor.contains(", B "),
        // no es un menú: el dial de compensación, en tercios de paso
        "EXPOSURE COMPENSATION" => uno(&["0", "-1/3", "-2/3", "-1", "+1/3", "+2/3", "+1"]),
        _ => false,
    }
}

#[test]
fn f1_cada_receta_senala_un_preset_que_existe() {
    let mut ids = BTreeSet::new();
    assert_eq!(
        RECETAS.map(|r| r.preset),
        ["cl.eggers", "cl.eggers-color", "cl.wes-anderson", "cl.tri-x", "cl.double-x"]
    );
    for r in &RECETAS {
        assert!(ids.insert(r.id), "{}: id repetido", r.id);
        let p = presets::preset(r.preset).unwrap_or_else(|| panic!("{}: no hay preset {}", r.id, r.preset));
        assert_eq!(r.nombre, p.nombre, "la receta se llama como su preset");
    }
}

#[test]
fn f2_cada_valor_lo_admite_la_x_t30_ii() {
    for r in &RECETAS {
        assert_eq!(r.camara, "X-T30 II");
        let mut menus = BTreeSet::new();
        for a in r.ajustes {
            assert!(admite(a.menu, a.valor), "{}: la cámara no admite {} = «{}»", r.id, a.menu, a.valor);
            assert!(menus.insert(a.menu), "{}: {} sale dos veces", r.id, a.menu);
            assert!(!a.nombre.is_empty());
        }
        // sin la simulación, el tono y el grano no hay receta; el resto sale también, para no heredar lo que hubiera puesto
        for m in [
            "FILM SIMULATION",
            "GRAIN EFFECT",
            "DYNAMIC RANGE",
            "TONE CURVE: HIGHLIGHTS",
            "TONE CURVE: SHADOWS",
            "SHARPNESS",
            "HIGH ISO NR",
            "CLARITY",
            "WHITE BALANCE",
            "WB SHIFT",
            "COLOR CHROME EFFECT",
            "COLOR CHROME FX BLUE",
            "EXPOSURE COMPENSATION",
            "IMAGE SIZE",
            "IMAGE QUALITY",
        ] {
            assert!(menus.contains(m), "{}: falta {m}", r.id);
        }
        // DR 200 y 400 piden ISO 320 y 640: si la receta los usa, lo dice
        let dr = r.ajustes.iter().find(|a| a.menu == "DYNAMIC RANGE").unwrap().valor;
        assert!(
            matches!(dr, "100%" | "AUTO") || r.notas.iter().any(|n| n.contains("ISO")),
            "{}: {dr} sin su ISO",
            r.id
        );
    }
}

#[test]
fn f2_lo_que_el_manual_no_dice_lleva_su_aviso() {
    for r in &RECETAS {
        let wb = r.ajustes.iter().find(|a| a.menu == "WB SHIFT").unwrap().valor;
        assert_eq!(wb != "R 0, B 0", r.notas.iter().any(|n| n.contains("desplazamiento")), "{}: {wb}", r.id);
        let claridad = r.ajustes.iter().find(|a| a.menu == "CLARITY").unwrap().valor;
        assert_eq!(claridad != "0", r.notas.iter().any(|n| n.contains("claridad")), "{}: {claridad}", r.id);
    }
}

#[test]
fn la_de_eggers_es_la_que_se_le_dio_al_user() {
    let v = |menu: &str| RECETAS[0].ajustes.iter().find(|a| a.menu == menu).unwrap().valor;
    assert_eq!(v("FILM SIMULATION"), "ACROS+G FILTER");
    assert_eq!(v("GRAIN EFFECT"), "STRONG, LARGE");
    assert_eq!((v("TONE CURVE: HIGHLIGHTS"), v("TONE CURVE: SHADOWS")), ("+1", "+3"));
    assert_eq!((v("WHITE BALANCE"), v("WB SHIFT")), ("3200 K", "R -5, B +5"));
    assert_eq!(
        (v("SHARPNESS"), v("HIGH ISO NR"), v("CLARITY"), v("EXPOSURE COMPENSATION")),
        ("-1", "-4", "+3", "-2/3")
    );
}

/// La de «Wes Anderson» (T051) hace lo que su preset: suave, viva y cálida, sin los dos efectos que oscurecen el color.
#[test]
fn la_de_wes_anderson_va_hacia_donde_va_su_preset() {
    let r = RECETAS.iter().find(|r| r.preset == "cl.wes-anderson").unwrap();
    let v = |menu: &str| r.ajustes.iter().find(|a| a.menu == menu).unwrap().valor;
    let n = |menu: &str| v(menu).parse::<i32>().unwrap();
    assert_eq!(v("FILM SIMULATION"), "PRO Neg. Std");
    assert!(n("COLOR") > 0 && n("TONE CURVE: HIGHLIGHTS") < 0 && n("TONE CURVE: SHADOWS") < 0);
    assert_eq!((v("COLOR CHROME EFFECT"), v("COLOR CHROME FX BLUE")), ("OFF", "OFF"));
    assert_eq!((v("WHITE BALANCE"), v("WB SHIFT")), ("DAYLIGHT", "R +2, B -4"));
    assert!(v("EXPOSURE COMPENSATION").starts_with('+'));
}

/// La de «Eggers en color» (T062) hace lo que su preset: apagada, suave en las luces y algo fría.
#[test]
fn la_de_eggers_en_color_va_hacia_donde_va_su_preset() {
    let r = RECETAS.iter().find(|r| r.preset == "cl.eggers-color").unwrap();
    let v = |menu: &str| r.ajustes.iter().find(|a| a.menu == menu).unwrap().valor;
    assert_eq!(v("FILM SIMULATION"), "ETERNA/CINEMA");
    assert!(v("COLOR").parse::<i32>().unwrap() <= -2 && v("TONE CURVE: HIGHLIGHTS").starts_with('-'));
    assert_eq!((v("WHITE BALANCE"), v("WB SHIFT")), ("DAYLIGHT", "R -1, B +1"));
    assert!(v("EXPOSURE COMPENSATION").starts_with('-'));
}

/// Una receta en color lleva COLOR; una en blanco y negro no: en la cámara no hace nada.
#[test]
fn el_color_solo_en_las_de_color() {
    for r in &RECETAS {
        let bn = r.ajustes[0].valor.starts_with("ACROS") || r.ajustes[0].valor.starts_with("MONOCHROME");
        assert_eq!(!bn, r.ajustes.iter().any(|a| a.menu == "COLOR"), "{}", r.id);
    }
}

#[test]
fn f4_el_json_lleva_toda_la_ficha_y_dice_que_esta_sin_probar() {
    let j: serde_json::Value = serde_json::from_str(&recetas_json()).unwrap();
    let l = j.as_array().unwrap();
    assert_eq!(l.len(), RECETAS.len());
    for (x, r) in l.iter().zip(&RECETAS) {
        assert_eq!((x["id"].as_str(), x["preset"].as_str()), (Some(r.id), Some(r.preset)));
        assert_eq!(x["probada"], false, "{}: ninguna tiene todavía un par medido", r.id);
        assert_eq!(x["ajustes"].as_array().unwrap().len(), r.ajustes.len());
        assert_eq!(x["ajustes"][0]["menu"], "FILM SIMULATION", "lo primero, la simulación");
        assert_eq!(x["notas"].as_array().unwrap().len(), r.notas.len());
    }
}
