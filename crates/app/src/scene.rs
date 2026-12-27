//! Reprodução em 3D: entrega o carro e as voltas ao `cena.js`, que desenha na placa de vídeo.

use crate::state::{App, Pair, use_app};
use dioxus::desktop::{use_asset_handler, wry::http::Response};
use dioxus::prelude::*;
use serde_json::{Value, json};
use sra_core::analysis::Grid;

pub const SCRIPT: &str = include_str!("../assets/cena.js");

macro_rules! car_files {
    ($($name:literal),*) => {
        [$(($name, include_bytes!(concat!("../assets/m4gt3/", $name)).as_slice())),*]
    };
}
const CAR: [(&str, &[u8]); 7] = car_files!(
    "malha.bin",
    "body.png",
    "glass.png",
    "floor.png",
    "tire.png",
    "wheel.png",
    "inside.png"
);

fn answer(found: Option<Vec<u8>>) -> Response<Vec<u8>> {
    let mut r = Response::new(found.clone().unwrap_or_default());
    if found.is_none() {
        *r.status_mut() = dioxus::desktop::wry::http::StatusCode::NOT_FOUND;
    }
    r
}

fn lap(g: &Grid) -> Value {
    let pedal = |i: usize| match () {
        _ if g.brake[i] > 0.05 => 2,
        _ if g.throttle[i] > 0.5 => 1,
        _ => 0,
    };
    json!({
        "len": g.len,
        "ds": g.ds,
        "t": g.t,
        "pos": g.pos.iter().flatten().collect::<Vec<_>>(),
        "pedal": g.has_pedals().then(|| (0..g.n()).map(pedal).collect::<Vec<_>>()),
        "corner": g.curv.iter().map(|c| (c.abs() > 0.004) as u8).collect::<Vec<_>>(),
    })
}

#[derive(Clone, PartialEq)]
pub struct Look {
    /// "tras", "cima" ou "onboard".
    pub camera: String,
    pub zoom: f64,
    pub pedals: bool,
    /// Os carros no mesmo ponto da pista, em vez de no mesmo instante.
    pub together: bool,
}

/// Entrega os arquivos do carro e o par de voltas na tela. Fica na raiz do app: num componente que
/// é trocado por outro igual, a saída do antigo desligaria a entrega do novo.
pub fn use_scene_files(app: App) {
    use_asset_handler("carro", |request, responder| {
        let name = request.uri().path().rsplit('/').next().unwrap_or_default();
        let file = CAR.iter().find(|f| f.0 == name).map(|f| f.1.to_vec());
        responder.respond(answer(file));
    });
    use_asset_handler("cena", move |_, responder| {
        let shown = app.shown.peek();
        let laps = shown.as_ref().and_then(|p| {
            let v = json!({"mine": lap(&p.cmp.mine), "reference": lap(&p.cmp.reference)});
            serde_json::to_vec(&v).ok()
        });
        responder.respond(answer(laps));
    });
}

/// `rate` é a velocidade da reprodução; zero, parada.
#[component]
pub fn Scene(pair: Pair, span: (f32, f32), cursor: ReadSignal<f32>, rate: f32, look: Look) -> Element {
    let mut shown = use_app().shown;
    if shown.peek().as_ref() != Some(&pair) {
        shown.set(Some(pair.clone()));
    }
    let (m, r) = (&pair.cmp.mine, &pair.cmp.reference);
    let jump = r.time_at(span.0) - m.time_at(span.0);
    rsx! {
        canvas {
            id: "cena",
            class: "block size-full",
            aria_label: "Reprodução em 3D",
            "data-voltas": "{pair.mine.id}-{pair.reference.id}",
            "data-t": "{m.time_at(cursor()):.4}",
            "data-ritmo": "{rate}",
            "data-camera": "{look.camera}",
            "data-zoom": "{look.zoom}",
            "data-pedais": "{look.pedals}",
            "data-junto": "{look.together}",
            "data-salto": "{jump:.4}",
            onmounted: |_| { document::eval("abrirCena('cena')"); },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn car_mesh_is_complete() {
        let mesh = CAR[0].1;
        let at = |i: usize| u32::from_le_bytes(mesh[i..i + 4].try_into().unwrap()) as usize;
        let (vertices, triangles) = (at(0), at(4));
        assert_eq!(mesh.len(), 8 + vertices * 14 + triangles * 6);
        let index = |b: &[u8]| u16::from_le_bytes([b[0], b[1]]) as usize;
        assert!(mesh[8 + vertices * 14..].chunks(2).all(|b| index(b) < vertices));
        // Cada vértice diz qual das texturas usa.
        assert!((0..vertices).all(|v| (mesh[8 + v * 14 + 9] as usize) < CAR.len() - 1));
    }
}
