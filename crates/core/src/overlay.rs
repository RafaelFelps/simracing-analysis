//! O que o overlay mostra e onde. Os dois apps e o próprio overlay gravam esta configuração.

use crate::hotkey::Hotkey;
use crate::storage::Db;
use serde::{Deserialize, Serialize};

/// Travado enquanto houver um overlay aberto.
pub const LOCK: &str = "overlay.lock";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Delta,
    Corner,
    Pedals,
    Map,
    PedalGraph,
    Wheel,
    Tyres,
    Fuel,
    Laps,
}

impl Kind {
    pub const ALL: [Kind; 9] = [
        Kind::Delta,
        Kind::Corner,
        Kind::Pedals,
        Kind::Map,
        Kind::PedalGraph,
        Kind::Wheel,
        Kind::Tyres,
        Kind::Fuel,
        Kind::Laps,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Kind::Delta => "Diferença para a referência",
            Kind::Corner => "Próxima curva",
            Kind::Pedals => "Pedais em barra",
            Kind::Map => "Mini mapa",
            Kind::PedalGraph => "Pedais em linha",
            Kind::Wheel => "Volante",
            Kind::Tyres => "Pneus",
            Kind::Fuel => "Combustível",
            Kind::Laps => "Tempos de volta",
        }
    }

    /// Largura e altura em 100%.
    pub fn size(self) -> [f32; 2] {
        match self {
            Kind::Delta => [150.0, 142.0],
            Kind::Corner => [210.0, 142.0],
            Kind::Pedals => [110.0, 142.0],
            Kind::Map | Kind::Wheel => [142.0, 142.0],
            Kind::PedalGraph => [320.0, 142.0],
            Kind::Tyres => [170.0, 142.0],
            Kind::Fuel => [150.0, 142.0],
            Kind::Laps => [200.0, 142.0],
        }
    }

    pub fn default_pos(self) -> [f32; 2] {
        match self {
            Kind::Delta => [404.0, 44.0],
            Kind::Corner => [560.0, 44.0],
            Kind::Pedals => [776.0, 44.0],
            Kind::Map => [892.0, 44.0],
            Kind::PedalGraph => [404.0, 192.0],
            Kind::Wheel => [730.0, 192.0],
            Kind::Tyres => [404.0, 340.0],
            Kind::Fuel => [580.0, 340.0],
            Kind::Laps => [736.0, 340.0],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Widget {
    pub kind: Kind,
    pub on: bool,
    /// Canto superior esquerdo na área de trabalho.
    pub pos: [f32; 2],
    pub scale: f32,
}

impl Widget {
    pub fn new(kind: Kind) -> Self {
        Widget {
            kind,
            on: true,
            pos: kind.default_pos(),
            scale: 1.0,
        }
    }
}

pub const SCALES: std::ops::RangeInclusive<f32> = 0.5..=3.0;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct OverlayCfg {
    pub widgets: Vec<Widget>,
    pub opacity: f32,
    /// Modo de edição: os widgets podem ser arrastados.
    pub moving: bool,
    /// Escondido pelo atalho; o processo continua pronto para voltar na hora.
    pub hidden: bool,
    /// Gravado como `shortcut`: o campo `hotkey` guardava o padrão antigo, que é da AMD.
    #[serde(rename = "shortcut")]
    pub hotkey: Hotkey,
    /// Segundos mostrados no gráfico de pedais.
    pub graph_secs: f32,
    /// Giro total do volante, em graus, quando o jogo não informa.
    pub wheel_range: f32,
    /// Faixa de temperatura boa dos pneus, em °C.
    pub tyre_ideal: [f32; 2],
}

impl Default for OverlayCfg {
    fn default() -> Self {
        OverlayCfg {
            widgets: Kind::ALL.map(Widget::new).to_vec(),
            opacity: 0.7,
            moving: false,
            hidden: false,
            hotkey: Hotkey::default(),
            graph_secs: 8.0,
            wheel_range: 900.0,
            tyre_ideal: [75.0, 100.0],
        }
    }
}

impl OverlayCfg {
    pub fn load(db: &Db) -> Self {
        let mut c: OverlayCfg = db.get("overlay").ok().flatten().unwrap_or_default();
        for k in Kind::ALL {
            if !c.widgets.iter().any(|w| w.kind == k) {
                c.widgets.push(Widget::new(k));
            }
        }
        // Configurar sempre mostra os widgets, mesmo que o atalho os tenha escondido.
        c.hidden &= !c.moving;
        c
    }

    /// Volta ao desenho inicial, sem sair do modo de edição nem trocar o atalho.
    pub fn reset(&mut self) {
        *self = OverlayCfg {
            moving: self.moving,
            hotkey: self.hotkey.clone(),
            ..Default::default()
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_config_keeps_working() {
        let db = Db::memory().unwrap();
        let old = serde_json::json!({"delta": false, "map": true, "scale": 1.3, "opacity": 0.4, "moving": false,
            "hotkey": {"ctrl": true, "shift": true, "alt": false, "key": "O"}});
        db.put("overlay", &old).unwrap();
        let c = OverlayCfg::load(&db);
        assert_eq!(c.hotkey, Hotkey::default());
        assert_eq!((c.opacity, c.widgets.len()), (0.4, Kind::ALL.len()));
        // Um widget que ainda não existia quando a configuração foi salva aparece.
        let mut c = c;
        c.widgets.pop();
        c.widgets[0].pos = [7.0, 8.0];
        db.put("overlay", &c).unwrap();
        let c = OverlayCfg::load(&db);
        assert_eq!((c.widgets[0].pos, c.widgets.len()), ([7.0, 8.0], Kind::ALL.len()));
    }
}
