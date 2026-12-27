use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Sim {
    Lmu,
    Ac,
    AcEvo,
    Ams2,
    Demo,
}

impl Sim {
    pub const GAMES: [Sim; 4] = [Sim::Lmu, Sim::Ac, Sim::AcEvo, Sim::Ams2];

    pub fn code(self) -> &'static str {
        match self {
            Sim::Lmu => "lmu",
            Sim::Ac => "ac",
            Sim::AcEvo => "acevo",
            Sim::Ams2 => "ams2",
            Sim::Demo => "demo",
        }
    }

    pub fn from_code(s: &str) -> Option<Sim> {
        [Sim::Lmu, Sim::Ac, Sim::AcEvo, Sim::Ams2, Sim::Demo]
            .into_iter()
            .find(|x| x.code() == s)
    }

    pub fn label(self) -> &'static str {
        match self {
            Sim::Lmu => "Le Mans Ultimate",
            Sim::Ac => "Assetto Corsa",
            Sim::AcEvo => "Assetto Corsa EVO",
            Sim::Ams2 => "Automobilista 2",
            Sim::Demo => "Demonstração",
        }
    }
}

/// Estado instantâneo do carro do jogador, já em unidades comuns a todos os jogos.
///
/// Convenções: velocidade em m/s, pedais 0..1, volante -1 (esquerda)..1 (direita),
/// marcha -1 = ré e 0 = neutro, temperaturas em °C, pressão em kPa.
#[derive(Debug, Clone, Default)]
pub struct Frame {
    pub track: String,
    pub layout: String,
    pub car: String,
    pub class: String,
    pub driver: String,
    pub session: String,
    pub track_length: f32,
    /// Falso em pausa, replay ou menu.
    pub live: bool,
    /// Muda exatamente quando o carro cruza a linha.
    pub lap_number: i32,
    pub lap_dist: f32,
    pub lap_time: f32,
    pub last_lap: f32,
    pub lap_valid: bool,
    pub in_pits: bool,
    pub place: i32,
    pub speed: f32,
    pub throttle: f32,
    pub brake: f32,
    pub steer: f32,
    /// Graus que o volante gira de ponta a ponta (`steer` de -1 a 1); 0 se o jogo não informa.
    pub steer_range: f32,
    pub gear: i32,
    pub rpm: f32,
    pub max_rpm: f32,
    pub fuel: f32,
    /// Posição na pista vista de cima (x, z); `y` é a altura.
    pub pos: [f32; 3],
    pub lat_g: f32,
    pub long_g: f32,
    pub abs: bool,
    pub tc: bool,
    pub tyre_temp: [f32; 4],
    pub tyre_press: [f32; 4],
    pub brake_temp: [f32; 4],
    pub air_temp: f32,
    pub track_temp: f32,
    pub rivals: Vec<RivalFrame>,
}

/// O que os jogos expõem dos outros carros da sessão.
#[derive(Debug, Clone, Default)]
pub struct RivalFrame {
    pub id: i32,
    pub driver: String,
    pub car: String,
    pub class: String,
    pub lap_number: i32,
    pub lap_dist: f32,
    pub lap_time: f32,
    pub last_lap: f32,
    pub in_pits: bool,
    pub speed: f32,
    pub throttle: f32,
    pub brake: f32,
    pub steer: f32,
    pub gear: i32,
    pub rpm: f32,
    pub pos: [f32; 3],
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Sample {
    pub dist: f32,
    pub t: f32,
    pub speed: f32,
    pub throttle: f32,
    pub brake: f32,
    pub steer: f32,
    pub gear: i8,
    pub rpm: f32,
    pub pos: [f32; 3],
    pub lat_g: f32,
    pub long_g: f32,
    pub abs: bool,
    pub tc: bool,
    pub tyre_temp: [f32; 4],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LapKind {
    /// Gravada do próprio jogador.
    Own,
    /// Volta de outro carro da mesma sessão.
    Rival,
    /// Importada de arquivo.
    Imported,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LapMeta {
    /// Id no banco; 0 quando ainda não foi salva.
    pub id: i64,
    pub kind: LapKind,
    pub sim: Sim,
    pub track: String,
    pub layout: String,
    pub car: String,
    pub class: String,
    pub driver: String,
    pub session: String,
    /// Instante (unix) em que a sessão começou; agrupa as voltas.
    pub session_id: i64,
    pub recorded_at: i64,
    pub lap_number: i32,
    pub time: f32,
    /// Terços da pista por distância, não os setores oficiais do jogo.
    pub thirds: [f32; 3],
    pub valid: bool,
    pub pit: bool,
    pub track_length: f32,
    pub fuel_used: f32,
    pub air_temp: f32,
    pub track_temp: f32,
}

impl LapMeta {
    /// Voltas só são comparáveis na mesma pista e traçado do mesmo jogo.
    pub fn same_track(&self, o: &LapMeta) -> bool {
        self.sim == o.sim && self.track == o.track && self.layout == o.layout
    }

    pub fn car_name(&self) -> String {
        car_label(&self.car, &self.class)
    }

    pub fn track_name(&self) -> String {
        track_label(&self.track, &self.layout)
    }

    /// Serve para análise e recordes: completa, válida e fora dos boxes.
    pub fn clean(&self) -> bool {
        self.valid && !self.pit
    }
}

/// O carro com a categoria, nos jogos que a informam.
pub fn car_label(car: &str, class: &str) -> String {
    if class.is_empty() {
        car.to_string()
    } else {
        format!("{car} ({class})")
    }
}

pub fn track_label(track: &str, layout: &str) -> String {
    if layout.is_empty() || layout == track {
        track.to_string()
    } else {
        format!("{track} · {layout}")
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Lap {
    pub meta: LapMeta,
    pub samples: Vec<Sample>,
}

pub fn fmt_time(t: f32) -> String {
    if !t.is_finite() || t <= 0.0 {
        return "--:--.---".into();
    }
    let ms = (t as f64 * 1000.0).round() as u64;
    format!("{}:{:02}.{:03}", ms / 60_000, ms / 1000 % 60, ms % 1000)
}
