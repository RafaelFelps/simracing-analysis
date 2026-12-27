//! Overlay: outro processo do mesmo executável, com janela transparente por cima do
//! jogo. Não injeta nada; só lê a telemetria publicada e a volta de referência.
//!
//! Cada widget tem posição e tamanho próprios. Fixado, a janela cobre só os widgets e
//! deixa os cliques passarem; no modo de edição ela cobre a tela inteira.

use crate::charts::meter;
use crate::hotkey::{self, Hotkey};
use crate::theme::*;
use eframe::egui::*;
use serde::{Deserialize, Serialize};
use sra_core::live::LiveRef;
use sra_core::model::*;
use sra_core::service::{self, Shared};
use sra_core::stint::Stint;
use sra_core::storage::Db;
use std::collections::VecDeque;
use std::io::Read;
use std::sync::{Arc, atomic::Ordering::Relaxed};
use std::time::{Duration, Instant};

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

    fn size(self) -> Vec2 {
        match self {
            Kind::Delta => vec2(150.0, 142.0),
            Kind::Corner => vec2(210.0, 142.0),
            Kind::Pedals => vec2(110.0, 142.0),
            Kind::Map | Kind::Wheel => vec2(142.0, 142.0),
            Kind::PedalGraph => vec2(320.0, 142.0),
            Kind::Tyres => vec2(170.0, 142.0),
            Kind::Fuel => vec2(150.0, 142.0),
            Kind::Laps => vec2(200.0, 142.0),
        }
    }

    fn default_pos(self) -> [f32; 2] {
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
    fn new(kind: Kind) -> Self {
        Widget {
            kind,
            on: true,
            pos: kind.default_pos(),
            scale: 1.0,
        }
    }

    fn rect(&self) -> Rect {
        Rect::from_min_size(self.pos.into(), self.kind.size() * self.scale)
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

    /// A menor área que contém os widgets ligados.
    fn bounds(&self) -> Rect {
        let on = self.widgets.iter().filter(|w| w.on && !self.hidden);
        let r = on.fold(Rect::NOTHING, |r, w| r.union(w.rect()));
        if r.is_positive() {
            r.expand(2.0)
        } else {
            Rect::from_min_size(Pos2::ZERO, vec2(2.0, 2.0))
        }
    }
}

/// Encosta `r` nas bordas da tela e dos outros widgets quando chega perto delas.
fn snap(r: Rect, screen: Rect, others: &[Rect]) -> Pos2 {
    const NEAR: f32 = 8.0;
    const GAP: f32 = 6.0;
    let axis = |min: f32, size: f32, lo: f32, hi: f32, edges: &mut dyn Iterator<Item = (f32, f32)>| {
        let mut to = vec![lo, hi - size, (lo + hi - size) / 2.0];
        for (a, b) in edges {
            to.extend([a, b - size, b + GAP, a - GAP - size]);
        }
        let best = to
            .into_iter()
            .min_by(|a, b| (a - min).abs().total_cmp(&(b - min).abs()))
            .unwrap();
        let at = if (best - min).abs() < NEAR { best } else { min };
        at.clamp(lo, (hi - size).max(lo)).round()
    };
    pos2(
        axis(
            r.left(),
            r.width(),
            screen.left(),
            screen.right(),
            &mut others.iter().map(|o| (o.left(), o.right())),
        ),
        axis(
            r.top(),
            r.height(),
            screen.top(),
            screen.bottom(),
            &mut others.iter().map(|o| (o.top(), o.bottom())),
        ),
    )
}

/// Pedais dos últimos segundos, em um relógio que para junto com o jogo.
#[derive(Default)]
struct History {
    clock: f32,
    last: Option<Instant>,
    points: VecDeque<(f32, f32, f32)>,
}

impl History {
    fn push(&mut self, throttle: f32, brake: f32, keep: f32) {
        let now = Instant::now();
        let dt = self.last.replace(now).map_or(0.0, |l| (now - l).as_secs_f32());
        self.clock += dt.min(0.1);
        self.points.push_back((self.clock, throttle, brake));
        while self.points.front().is_some_and(|p| p.0 < self.clock - keep - 0.5) {
            self.points.pop_front();
        }
    }

    /// Exemplo para posicionar o widget sem o carro andando.
    fn sample(secs: f32) -> History {
        let points = (0..=200)
            .map(|i| {
                let x = i as f32 / 200.0;
                let bump = |c: f32, w: f32| (1.0 - ((x - c) / w).powi(2)).clamp(0.0, 1.0).sqrt();
                (x * secs, 1.0 - bump(0.45, 0.2), bump(0.38, 0.12) * 0.9)
            })
            .collect();
        History {
            clock: secs,
            last: None,
            points,
        }
    }
}

/// Área de trabalho inteira e o monitor principal, em pixels.
#[cfg(windows)]
fn desktop() -> (Rect, Rect) {
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    // SAFETY: consulta sem ponteiros.
    let m = |i| unsafe { GetSystemMetrics(i) } as f32;
    let all = Rect::from_min_size(
        pos2(m(SM_XVIRTUALSCREEN), m(SM_YVIRTUALSCREEN)),
        vec2(m(SM_CXVIRTUALSCREEN), m(SM_CYVIRTUALSCREEN)),
    );
    let main = Rect::from_min_size(Pos2::ZERO, vec2(m(SM_CXSCREEN), m(SM_CYSCREEN)));
    (all, main)
}

/// Posição do mouse em pixels e se o botão principal está apertado, mesmo quando os cliques
/// passam direto pela janela.
#[cfg(windows)]
fn mouse() -> Option<(Pos2, bool)> {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON};
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetCursorPos, GetSystemMetrics, SM_SWAPBUTTON};
    let mut p = windows_sys::Win32::Foundation::POINT { x: 0, y: 0 };
    // SAFETY: `p` é local e válido durante a chamada; as outras não recebem ponteiros.
    unsafe {
        let main = if GetSystemMetrics(SM_SWAPBUTTON) != 0 {
            VK_RBUTTON
        } else {
            VK_LBUTTON
        };
        let down = GetAsyncKeyState(main as i32) < 0;
        (GetCursorPos(&mut p) != 0).then(|| (pos2(p.x as f32, p.y as f32), down))
    }
}

#[cfg(not(windows))]
fn mouse() -> Option<(Pos2, bool)> {
    None
}

/// Clique completo na engrenagem: o botão desce e sobe em cima dela.
#[derive(Default)]
struct Press {
    was_down: bool,
    armed: bool,
}

impl Press {
    fn update(&mut self, over: bool, down: bool) -> bool {
        if down && !self.was_down {
            self.armed = over;
        }
        let click = !down && self.was_down && self.armed && over;
        self.was_down = down;
        self.armed &= down;
        click
    }
}

/// Ícone de engrenagem desenhado à mão: a fonte do egui não tem o caractere.
fn gear_icon(p: &Painter, c: Pos2, r: f32, color: Color32) {
    for i in 0..8 {
        let d = Vec2::angled(i as f32 * std::f32::consts::TAU / 8.0);
        p.line_segment([c + d * r * 0.7, c + d * r], Stroke::new(r * 0.36, color));
    }
    p.circle_stroke(c, r * 0.56, Stroke::new(r * 0.36, color));
}

#[cfg(not(windows))]
fn desktop() -> (Rect, Rect) {
    let r = Rect::from_min_size(Pos2::ZERO, vec2(1920.0, 1080.0));
    (r, r)
}

pub fn run(demo: bool, shot: Option<std::path::PathBuf>) -> eframe::Result {
    if shot.is_none() {
        std::thread::spawn(|| {
            let _ = std::io::stdin().read(&mut [0u8; 1]);
            std::process::exit(0);
        });
    }
    let db = match Db::open_default() {
        Ok(db) => db,
        Err(_) => std::process::exit(1),
    };
    let cfg = OverlayCfg::load(&db);
    let area = cfg.bounds();
    let shared = Arc::new(Shared::default());
    shared.demo.store(demo, Relaxed);
    service::spawn(shared.clone(), None);
    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_title("SimRacing Analysis - Overlay")
            .with_inner_size(area.size())
            .with_position(area.min)
            .with_decorations(false)
            .with_transparent(true)
            .with_always_on_top()
            .with_taskbar(false)
            .with_active(false)
            .with_mouse_passthrough(true),
        ..Default::default()
    };
    eframe::run_native(
        "SimRacing Analysis - Overlay",
        options,
        Box::new(move |cc| {
            apply(&cc.egui_ctx);
            Ok(Box::new(Overlay {
                db,
                shared,
                cfg,
                area,
                clickable: false,
                press: Press::default(),
                mouse: (Pos2::ZERO, Instant::now() - GEAR_TIME),
                grab: None,
                history: History::default(),
                stint: Stint::default(),
                started: Instant::now(),
                record: None,
                reference: None,
                combo: Default::default(),
                next_cfg: Instant::now(),
                next_ref: Instant::now(),
                shot,
                frames: 0,
            }))
        }),
    )
}

/// Quanto tempo o botão de configuração fica visível depois que o mouse para.
const GEAR_TIME: Duration = Duration::from_secs(2);

struct Overlay {
    db: Db,
    shared: Arc<Shared>,
    cfg: OverlayCfg,
    /// Onde a janela está; os widgets são desenhados em relação a ela.
    area: Rect,
    /// A janela está recebendo cliques, em vez de deixá-los passar para o jogo.
    clickable: bool,
    press: Press,
    /// Última posição do mouse e quando ele se mexeu.
    mouse: (Pos2, Instant),
    /// Widget sendo arrastado e a distância do ponteiro até o canto dele.
    grab: Option<(usize, Vec2)>,
    history: History,
    stint: Stint,
    started: Instant,
    /// Melhor volta limpa do piloto já gravada com este carro e pista.
    record: Option<LapMeta>,
    reference: Option<LiveRef>,
    combo: (String, String, String),
    next_cfg: Instant,
    next_ref: Instant,
    shot: Option<std::path::PathBuf>,
    frames: u32,
}

impl Overlay {
    /// Relê a configuração, que o app também altera, e ajusta a janela a ela.
    fn sync(&mut self, ctx: &Context) {
        if self.next_cfg <= Instant::now() && self.grab.is_none() {
            self.next_cfg = Instant::now() + Duration::from_millis(200);
            self.cfg = OverlayCfg::load(&self.db);
        }
        let area = if self.cfg.moving {
            let ppp = ctx.pixels_per_point();
            let all = desktop().0;
            // Um pixel a menos: do tamanho exato da tela, o driver trataria como tela cheia.
            Rect::from_min_max(all.min / ppp, (all.max - vec2(0.0, 1.0)) / ppp)
        } else {
            self.cfg.bounds()
        };
        if area != self.area {
            self.area = area;
            ctx.send_viewport_cmd(ViewportCommand::OuterPosition(area.min));
            ctx.send_viewport_cmd(ViewportCommand::InnerSize(area.size()));
        }
    }

    /// Botão de configuração: aparece no widget sob o mouse. A janela só passa a receber
    /// cliques enquanto o mouse está em cima do botão.
    fn gear(&mut self, ui: &mut Ui, origin: Vec2) {
        let ctx = ui.ctx().clone();
        let Some((at, down)) = mouse() else { return };
        let at = at / ctx.pixels_per_point();
        if at != self.mouse.0 {
            self.mouse = (at, Instant::now());
        }
        let recent = self.mouse.1.elapsed() < GEAR_TIME;
        let over = self
            .cfg
            .widgets
            .iter()
            .filter(|w| w.on && !self.cfg.hidden)
            .map(|w| w.rect())
            .find(|r| r.contains(at));
        let gear = over.map(|r| Rect::from_min_size(r.right_top() + vec2(-36.0, 4.0), Vec2::splat(32.0)));
        let on = gear.is_some_and(|g| g.contains(at));
        self.clickable = on;
        if self.press.update(on, down) {
            // Entrar em edição pede foco, por isso volta a contar como não clicável.
            self.clickable = false;
            self.cfg.moving = true;
            return self.save();
        }
        let Some(g) = gear.filter(|_| recent || on).map(|g| g.translate(-origin)) else {
            return;
        };
        let p = ui.painter();
        p.rect(
            g,
            6,
            if on { ACCENT } else { RAISED },
            Stroke::new(1.0, INK2),
            StrokeKind::Inside,
        );
        gear_icon(p, g.center(), 10.0, INK);
    }

    fn save(&mut self) {
        let _ = self.db.put("overlay", &self.cfg);
        self.next_cfg = Instant::now() + Duration::from_millis(200);
    }

    /// Uma vez por segundo: relê a referência do carro e pista atuais.
    fn refresh_reference(&mut self, sim: Option<Sim>, f: Option<&sra_core::model::Frame>) {
        if self.next_ref > Instant::now() {
            return;
        }
        self.next_ref = Instant::now() + Duration::from_secs(1);
        let (Some(sim), Some(f)) = (sim, f) else { return };
        let combo = (f.track.clone(), f.layout.clone(), f.car.clone());
        let key = LapMeta {
            id: 0,
            kind: LapKind::Own,
            sim,
            track: f.track.clone(),
            layout: f.layout.clone(),
            car: f.car.clone(),
            class: String::new(),
            driver: String::new(),
            session: String::new(),
            session_id: 0,
            recorded_at: 0,
            lap_number: 0,
            time: 0.0,
            thirds: [0.0; 3],
            valid: true,
            pit: false,
            track_length: f.track_length,
            fuel_used: 0.0,
            air_temp: 0.0,
            track_temp: 0.0,
        };
        self.record = self.db.own_best(&key).ok().flatten();
        let Ok(found) = self.db.reference_for(&key) else { return };
        let id = found.as_ref().map(|l| l.meta.id);
        if combo != self.combo || id != self.reference.as_ref().map(|r| r.meta.id) {
            self.combo = combo;
            self.reference = found.map(|l| LiveRef::new(&l));
        }
    }
}

impl eframe::App for Overlay {
    fn clear_color(&self, _: &Visuals) -> [f32; 4] {
        [0.0; 4]
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        #[cfg(windows)]
        window_style(_frame, self.clickable, self.cfg.moving);
        self.sync(&ctx);
        let live = self.shared.snapshot();
        self.refresh_reference(live.sim, live.frame.as_ref());
        ctx.request_repaint_after(Duration::from_millis(16));
        self.frames += 1;
        if self.frames == 240
            && let Some(dir) = self.shot.clone()
        {
            ctx.request_screenshot(move |img| {
                let _ = crate::app::save_png(&dir.join("9-overlay.png"), &img);
                std::process::exit(0);
            });
        }
        let sim = live.sim;
        let live = live.frame.filter(|f| f.live);
        if let Some(f) = &live {
            self.history.push(f.throttle, f.brake, self.cfg.graph_secs);
            self.stint.push(f, self.started.elapsed().as_secs_f64());
        }
        let origin = self.area.min.to_vec2();
        if !self.cfg.moving {
            if let Some(f) = live.as_ref().filter(|_| !self.cfg.hidden) {
                for w in self.cfg.widgets.iter().filter(|w| w.on) {
                    self.draw(ui.painter(), w, w.rect().translate(-origin), sim, f, &self.history);
                }
            }
            self.gear(ui, origin);
            return;
        }
        if !self.clickable {
            self.clickable = true;
            ctx.send_viewport_cmd(ViewportCommand::Focus);
        }
        self.edit(ui, origin);
        // Sem o carro na pista, mostra valores de exemplo para dar para posicionar.
        let sample = live.is_none().then(|| History::sample(self.cfg.graph_secs));
        let f = live.unwrap_or_else(|| sra_core::model::Frame {
            throttle: 0.6,
            brake: 0.3,
            steer: 45.0 / 450.0,
            steer_range: 900.0,
            gear: 3,
            speed: 40.0,
            fuel: 42.0,
            lap_time: 63.4,
            tyre_temp: [84.0, 88.0, 82.0, 85.0],
            tyre_press: [172.0, 174.0, 168.0, 170.0],
            ..Default::default()
        });
        for (i, w) in self.cfg.widgets.iter().enumerate().filter(|w| w.1.on) {
            let r = w.rect().translate(-origin);
            self.draw(ui.painter(), w, r, sim, &f, sample.as_ref().unwrap_or(&self.history));
            let held = self.grab.is_some_and(|g| g.0 == i);
            let line = Stroke::new(if held { 3.0 } else { 1.5 }, ACCENT);
            ui.painter().rect_stroke(r, 10, line, StrokeKind::Outside);
        }
        // A janela leva alguns quadros para crescer; antes disso o painel nasceria espremido.
        if ui.max_rect().width() > self.area.width() * 0.9 {
            self.toolbar(&ctx, origin);
        }
    }
}

impl Overlay {
    fn edit(&mut self, ui: &mut Ui, origin: Vec2) {
        ui.painter()
            .rect_filled(ui.max_rect(), 0, Color32::from_black_alpha(90));
        let (mut grab, mut dirty) = (self.grab, false);
        let rects: Vec<(usize, Rect)> = self
            .cfg
            .widgets
            .iter()
            .enumerate()
            .filter(|w| w.1.on)
            .map(|(i, w)| (i, w.rect()))
            .collect();
        for &(i, r) in &rects {
            let resp = ui
                .interact(r.translate(-origin), Id::unique(("widget", i)), Sense::drag())
                .on_hover_cursor(CursorIcon::Grab);
            let pointer = resp.interact_pointer_pos().map(|p| p + origin);
            if resp.drag_started()
                && let Some(p) = pointer
            {
                grab = Some((i, p - r.min));
            }
            if resp.dragged()
                && let (Some((_, off)), Some(p)) = (grab, pointer)
            {
                let others: Vec<Rect> = rects.iter().filter(|o| o.0 != i).map(|o| o.1).collect();
                let at = snap(Rect::from_min_size(p - off, r.size()), self.area, &others);
                self.cfg.widgets[i].pos = at.into();
            }
            if resp.drag_stopped() {
                (grab, dirty) = (None, true);
            }
            if resp.hovered() {
                let wheel = ui.input(|i| i.smooth_scroll_delta().y);
                if wheel != 0.0 {
                    let s = &mut self.cfg.widgets[i].scale;
                    *s = (*s * (wheel / 600.0).exp()).clamp(*SCALES.start(), *SCALES.end());
                    dirty = true;
                }
            }
        }
        self.grab = grab;
        if ui.input(|i| i.key_pressed(Key::Escape)) && !hotkey::capturing(ui.ctx()) {
            self.cfg.moving = false;
            dirty = true;
        }
        if dirty {
            self.save();
        }
    }

    fn toolbar(&mut self, ctx: &Context, origin: Vec2) {
        let main = desktop().1;
        let ppp = ctx.pixels_per_point();
        let center = (main.center() / ppp).to_vec2() - origin;
        let mut c = self.cfg.clone();
        Window::new("Configurar overlay")
            .collapsible(false)
            .resizable(false)
            .pivot(Align2::CENTER_CENTER)
            .default_pos(center.to_pos2())
            .show(ctx, |ui| {
                ui.label(dim(
                    "Arraste os widgets. A roda do mouse sobre um deles muda o tamanho.",
                ));
                settings(ui, &mut c);
                ui.horizontal(|ui| {
                    if ui.button("Fixar (Esc)").clicked() {
                        c.moving = false;
                    }
                    if ui.button("Restaurar padrão").clicked() {
                        c.reset();
                    }
                });
            });
        if c != self.cfg {
            self.cfg = c;
            self.save();
        }
    }

    fn draw(&self, p: &Painter, w: &Widget, b: Rect, sim: Option<Sim>, f: &sra_core::model::Frame, history: &History) {
        let k = w.scale;
        let text = |at: Pos2, a: Align2, s: String, size: f32, c: Color32| {
            p.text(at, a, s, FontId::proportional(size * k), c);
        };
        p.rect_filled(b, 10, Color32::from_black_alpha((self.cfg.opacity * 255.0) as u8));
        let r = self.reference.as_ref();
        match w.kind {
            Kind::Delta => {
                let c = b.center();
                let Some(r) = r else {
                    return text(c, Align2::CENTER_CENTER, "Sem referência".into(), 14.0, INK2);
                };
                let d = r.delta(f.lap_dist, f.lap_time);
                let color = if d > 0.0 { BAD_TEXT } else { GOOD_TEXT };
                text(
                    c - vec2(0.0, 30.0 * k),
                    Align2::CENTER_CENTER,
                    format!("{d:+.2}"),
                    36.0,
                    color,
                );
                let bar = Rect::from_center_size(c + vec2(0.0, 6.0 * k), vec2(126.0 * k, 8.0 * k));
                p.rect_filled(bar, 3, RAISED);
                let e = bar.center().x + (d.clamp(-1.0, 1.0)) * bar.width() / 2.0;
                p.rect_filled(
                    Rect::from_x_y_ranges(e.min(bar.center().x)..=e.max(bar.center().x), bar.y_range()),
                    0,
                    if d > 0.0 { BAD } else { GOOD },
                );
                text(
                    c + vec2(0.0, 34.0 * k),
                    Align2::CENTER_CENTER,
                    format!("ref. {}", fmt_time(r.meta.time)),
                    13.0,
                    INK2,
                );
            }
            Kind::Corner => {
                let l = b.left() + 14.0 * k;
                if let Some(n) = r.and_then(|r| r.next(f.lap_dist)) {
                    let side = if n.corner.right { "direita" } else { "esquerda" };
                    text(
                        pos2(l, b.top() + 22.0 * k),
                        Align2::LEFT_CENTER,
                        format!("{} {side}", n.corner.name),
                        18.0,
                        INK,
                    );
                    let (line, color) = match n.to_brake {
                        Some(d) if d > 0.0 => (format!("Freie em {d:.0} m"), if d < 100.0 { WARN } else { INK }),
                        Some(_) => (format!("Ápice em {:.0} m", n.to_apex), INK),
                        None => (format!("Sem frear · {:.0} m", n.to_apex), INK),
                    };
                    text(pos2(l, b.top() + 54.0 * k), Align2::LEFT_CENTER, line, 20.0, color);
                    // A barra esvazia nos últimos 200 m até a freada.
                    if let Some(d) = n.to_brake.filter(|d| (0.0..200.0).contains(d)) {
                        let bar = Rect::from_min_size(pos2(l, b.top() + 76.0 * k), vec2(182.0 * k, 10.0 * k));
                        meter(p, bar, d / 200.0, if d < 100.0 { WARN } else { INK2 });
                    }
                    text(
                        pos2(l, b.top() + 112.0 * k),
                        Align2::LEFT_CENTER,
                        format!("{}ª marcha · {:.0} km/h", n.stats.gear.max(1), n.stats.min_speed),
                        15.0,
                        INK2,
                    );
                } else {
                    text(
                        b.center(),
                        Align2::CENTER_CENTER,
                        "Complete uma volta limpa".into(),
                        14.0,
                        INK2,
                    );
                }
            }
            Kind::Pedals => {
                for (i, (v, c, hit)) in [(f.brake, BAD, f.abs), (f.throttle, GOOD, f.tc)]
                    .into_iter()
                    .enumerate()
                {
                    let m = Rect::from_min_size(
                        b.min + vec2((14.0 + i as f32 * 24.0) * k, 14.0 * k),
                        vec2(16.0, 114.0) * k,
                    );
                    meter(p, m, v, if hit { WARN } else { c });
                }
                text(
                    pos2(b.right() - 12.0 * k, b.top() + 48.0 * k),
                    Align2::RIGHT_CENTER,
                    crate::views::live::gear(f.gear),
                    40.0,
                    INK,
                );
                text(
                    pos2(b.right() - 12.0 * k, b.top() + 98.0 * k),
                    Align2::RIGHT_CENTER,
                    format!("{:.0}", f.speed * 3.6),
                    20.0,
                    INK,
                );
            }
            Kind::Map => {
                let Some(r) = r.filter(|r| r.grid.has_pos()) else {
                    return text(b.center(), Align2::CENTER_CENTER, "Mini mapa".into(), 14.0, INK2);
                };
                let b = b.shrink(12.0 * k);
                let g = &r.grid;
                let mut bb = Rect::NOTHING;
                g.pos.iter().for_each(|q| bb.extend_with(pos2(q[0], q[2])));
                let s = (b.width() / bb.width()).min(b.height() / bb.height());
                let to = |q: [f32; 3]| b.center() + (pos2(q[0], q[2]) - bb.center()) * s;
                let mut path: Vec<Pos2> = g.pos.iter().step_by(8).map(|q| to(*q)).collect();
                path.push(to(g.pos[0]));
                p.add(Shape::line(path, Stroke::new(3.0 * k, INK2)));
                p.circle(to(g.pos[g.idx(f.lap_dist)]), 5.0 * k, ACCENT, Stroke::new(1.5, INK));
            }
            Kind::PedalGraph => {
                let mut x = b.left() + 12.0 * k;
                for (name, color) in [("Acelerador", GOOD), ("Freio", BAD)] {
                    let y = b.top() + 14.0 * k;
                    p.line_segment([pos2(x, y), pos2(x + 14.0 * k, y)], Stroke::new(3.0 * k, color));
                    text(pos2(x + 20.0 * k, y), Align2::LEFT_CENTER, name.into(), 12.0, INK2);
                    x += 100.0 * k;
                }
                let plot = Rect::from_min_max(b.min + vec2(12.0, 30.0) * k, b.max - vec2(12.0, 12.0) * k);
                for v in [0.0, 0.5, 1.0] {
                    p.hline(
                        plot.x_range(),
                        plot.bottom() - v * plot.height(),
                        Stroke::new(1.0, GRID),
                    );
                }
                let secs = self.cfg.graph_secs;
                let line = |pick: fn(&(f32, f32, f32)) -> f32, color| {
                    let pts: Vec<Pos2> = history
                        .points
                        .iter()
                        .filter(|q| history.clock - q.0 <= secs)
                        .map(|q| {
                            pos2(
                                plot.right() - (history.clock - q.0) / secs * plot.width(),
                                plot.bottom() - pick(q).clamp(0.0, 1.0) * plot.height(),
                            )
                        })
                        .collect();
                    p.add(Shape::line(pts, Stroke::new(2.0 * k, color)));
                };
                line(|q| q.1, GOOD);
                line(|q| q.2, BAD);
            }
            Kind::Wheel => {
                let range = if f.steer_range > 90.0 {
                    f.steer_range
                } else {
                    self.cfg.wheel_range
                };
                let deg = f.steer * range / 2.0;
                let (c, radius) = (b.center() - vec2(0.0, 12.0 * k), 40.0 * k);
                // Ângulo medido do topo, no sentido horário: positivo = direita.
                let at = |a: f32, r: f32| c + vec2(a.to_radians().sin(), -a.to_radians().cos()) * r;
                p.circle_stroke(c, radius, Stroke::new(7.0 * k, INK2));
                for a in [-90.0, 90.0, 180.0] {
                    p.line_segment([c, at(deg + a, radius)], Stroke::new(6.0 * k, INK2));
                }
                p.circle_filled(c, 9.0 * k, INK2);
                p.line_segment(
                    [at(deg, radius - 5.0 * k), at(deg, radius + 5.0 * k)],
                    Stroke::new(8.0 * k, WARN),
                );
                // Arco do centro até a posição atual: mostra o lado e o quanto girou.
                let sweep = deg.clamp(-360.0, 360.0);
                let n = (sweep.abs() / 5.0).ceil() as usize + 1;
                let arc = (0..=n)
                    .map(|i| at(sweep * i as f32 / n as f32, radius + 9.0 * k))
                    .collect();
                p.add(Shape::line(arc, Stroke::new(3.0 * k, ACCENT)));
                let side = match deg {
                    d if d > 2.0 => format!("{d:.0}° direita"),
                    d if d < -2.0 => format!("{:.0}° esquerda", -d),
                    _ => "reto".into(),
                };
                let y = b.bottom() - 13.0 * k;
                text(pos2(b.center().x, y), Align2::CENTER_CENTER, side, 14.0, INK);
            }
            Kind::Tyres => {
                for i in 0..4 {
                    // Dianteiros em cima, esquerdos à esquerda, como o carro visto de cima.
                    let side = if i % 2 == 0 { -1.0 } else { 1.0 };
                    let y = b.top() + if i < 2 { 38.0 } else { 104.0 } * k;
                    let bar = Rect::from_center_size(pos2(b.center().x + side * 16.0 * k, y), vec2(14.0, 48.0) * k);
                    p.rect_filled(bar, 4.0 * k, tyre_color(f.tyre_temp[i], self.cfg.tyre_ideal));
                    let x = b.center().x + side * 30.0 * k;
                    let align = if side < 0.0 {
                        Align2::RIGHT_CENTER
                    } else {
                        Align2::LEFT_CENTER
                    };
                    text(
                        pos2(x, y - 9.0 * k),
                        align,
                        format!("{:.0}°", f.tyre_temp[i]),
                        21.0,
                        INK,
                    );
                    text(pos2(x, y + 13.0 * k), align, pressure(sim, f.tyre_press[i]), 12.0, INK2);
                }
            }
            Kind::Fuel => {
                let measured = self.stint.fuel_per_lap();
                let guess = self.record.as_ref().map(|r| r.fuel_used).filter(|u| *u > 0.01);
                let c = b.center();
                let row = |dy: f32, s: String, size: f32, color: Color32| {
                    text(c + vec2(0.0, dy * k), Align2::CENTER_CENTER, s, size, color);
                };
                if let Some(used) = measured.or(guess) {
                    let laps = f.fuel / used;
                    let color = match laps {
                        l if l < 1.0 => BAD_TEXT,
                        l if l < 3.0 => WARN,
                        _ => INK,
                    };
                    row(-40.0, format!("{laps:.1}"), 36.0, color);
                    row(-12.0, "voltas de combustível".into(), 12.0, INK2);
                    row(16.0, format!("{:.1} L", f.fuel), 20.0, INK);
                    // O "~" avisa que o consumo vem do recorde gravado, não desta sessão.
                    let about = if measured.is_none() { "~" } else { "" };
                    row(44.0, format!("{about}{used:.2} L por volta"), 13.0, INK2);
                } else {
                    row(-18.0, format!("{:.1} L", f.fuel), 32.0, INK);
                    row(20.0, "Consumo após uma".into(), 13.0, INK2);
                    row(38.0, "volta completa".into(), 13.0, INK2);
                }
            }
            Kind::Laps => {
                let s = &self.stint;
                let record = self.record.as_ref().map(|r| r.time);
                let record = record.into_iter().chain(s.best).reduce(f32::min);
                let last_bad = s.last_clean == Some(false);
                let is_best = s.last.is_some() && s.last == s.best && !last_bad;
                let rows = [
                    ("Atual", Some(f.lap_time), !s.valid(), false),
                    ("Última", s.last, last_bad, is_best),
                    ("Melhor", s.best, false, false),
                    ("Recorde", record, false, false),
                ];
                for (i, (name, time, bad, good)) in rows.into_iter().enumerate() {
                    let y = b.top() + (23.0 + i as f32 * 32.0) * k;
                    let name = if bad { format!("{name} (anulada)") } else { name.into() };
                    text(pos2(b.left() + 12.0 * k, y), Align2::LEFT_CENTER, name, 13.0, INK2);
                    let color = match (bad, good) {
                        (true, _) => BAD_TEXT,
                        (_, true) => GOOD_TEXT,
                        _ => INK,
                    };
                    let at = pos2(b.right() - 12.0 * k, y);
                    text(at, Align2::RIGHT_CENTER, fmt_time(time.unwrap_or(0.0)), 19.0, color);
                }
            }
        }
    }
}

/// Azul = frio, verde = na faixa boa, vermelho = quente demais.
fn tyre_color(temp: f32, [lo, hi]: [f32; 2]) -> Color32 {
    match temp {
        t if t < lo => ACCENT,
        t if t > hi => BAD,
        _ => GOOD,
    }
}

/// Pressão na unidade que cada jogo mostra nos setups.
fn pressure(sim: Option<Sim>, kpa: f32) -> String {
    match sim {
        Some(Sim::Ac | Sim::AcEvo) => format!("{:.1} psi", kpa / 6.894_757),
        Some(Sim::Ams2) => format!("{:.2} bar", kpa / 100.0),
        _ => format!("{kpa:.0} kPa"),
    }
}

/// Opções do overlay, iguais na tela de Configurações e no modo de edição.
pub fn settings(ui: &mut Ui, c: &mut OverlayCfg) {
    let pct = |v: f64, _: std::ops::RangeInclusive<usize>| format!("{:.0}%", v * 100.0);
    Grid::new("overlay-widgets").num_columns(2).show(ui, |ui| {
        for w in &mut c.widgets {
            ui.checkbox(&mut w.on, w.kind.label());
            ui.add_enabled(w.on, Slider::new(&mut w.scale, SCALES).custom_formatter(pct));
            ui.end_row();
        }
        ui.label("Atalho para mostrar e ocultar");
        hotkey::picker(ui, &mut c.hotkey);
        ui.end_row();
        ui.label("Opacidade do fundo");
        ui.add(Slider::new(&mut c.opacity, 0.0..=1.0).custom_formatter(pct));
        ui.end_row();
        ui.label("Tempo no gráfico de pedais");
        ui.add(
            Slider::new(&mut c.graph_secs, 3.0..=20.0)
                .step_by(1.0)
                .fixed_decimals(0)
                .suffix(" s"),
        );
        ui.end_row();
        ui.label("Giro do volante")
            .on_hover_text("Usado no AC e no AMS2. O LMU e o AC EVO informam o giro real.");
        ui.add(
            Slider::new(&mut c.wheel_range, 180.0..=1080.0)
                .step_by(10.0)
                .fixed_decimals(0)
                .suffix("°"),
        );
        ui.end_row();
        let [lo, hi] = &mut c.tyre_ideal;
        for (name, v, range) in [
            ("Pneu frio abaixo de", &mut *lo, 20.0..=120.0),
            ("Pneu quente acima de", &mut *hi, 40.0..=160.0),
        ] {
            ui.label(name)
                .on_hover_text("A faixa boa muda com o carro e o composto. Ajuste para o que você usa.");
            ui.add(Slider::new(v, range).step_by(1.0).fixed_decimals(0).suffix(" °C"));
            ui.end_row();
        }
        *hi = hi.max(*lo + 1.0);
    });
}

/// Impede o Windows de desenhar qualquer borda: a janela inteira é área do overlay.
#[cfg(windows)]
unsafe extern "system" fn no_frame(
    hwnd: windows_sys::Win32::Foundation::HWND,
    msg: u32,
    w: usize,
    l: isize,
    _id: usize,
    _data: usize,
) -> isize {
    use windows_sys::Win32::UI::Shell::DefSubclassProc;
    use windows_sys::Win32::UI::WindowsAndMessaging::{WM_NCACTIVATE, WM_NCCALCSIZE, WM_NCPAINT};
    match msg {
        WM_NCPAINT => 0,
        WM_NCCALCSIZE if w != 0 => 0,
        // O winit precisa desta mensagem para saber do foco; -1 pede para não redesenhar a borda.
        // SAFETY: repassa os mesmos argumentos recebidos do Windows.
        WM_NCACTIVATE => unsafe { DefSubclassProc(hwnd, msg, w, -1) },
        // SAFETY: idem.
        _ => unsafe { DefSubclassProc(hwnd, msg, w, l) },
    }
}

/// Controla os estilos da janela sem passar pelo winit. Ele troca vários de uma vez para
/// ligar e desligar os cliques, e com isso o Windows redesenhava moldura e barra de título.
///
/// `WS_EX_LAYERED` fica sempre ligado e com opacidade definida: sem ela, o conteúdo não
/// aparece. Só `WS_EX_TRANSPARENT` muda, para os cliques passarem ou não para o jogo.
#[cfg(windows)]
fn window_style(frame: &eframe::Frame, clickable: bool, editing: bool) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    let Ok(handle) = frame.window_handle() else { return };
    let RawWindowHandle::Win32(h) = handle.as_raw() else {
        return;
    };
    let hwnd = h.hwnd.get() as *mut core::ffi::c_void;
    // SAFETY: `hwnd` é a janela deste processo, viva durante o quadro, e os ponteiros são locais.
    unsafe {
        // Repetir a chamada só confirma o mesmo filtro.
        windows_sys::Win32::UI::Shell::SetWindowSubclass(hwnd, Some(no_frame), 1, 0);
        let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
        let ex = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
        let new_style = style & !(WS_CAPTION | WS_THICKFRAME | WS_SYSMENU | WS_MINIMIZEBOX | WS_MAXIMIZEBOX) | WS_POPUP;
        let mut new_ex = ex & !(WS_EX_APPWINDOW | WS_EX_WINDOWEDGE | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE)
            | WS_EX_LAYERED
            | WS_EX_TOOLWINDOW;
        if !clickable {
            new_ex |= WS_EX_TRANSPARENT;
        }
        // Clicar na engrenagem não tira o foco do jogo; o painel precisa dele para o teclado.
        if !editing {
            new_ex |= WS_EX_NOACTIVATE;
        }
        if (style, ex) != (new_style, new_ex) {
            SetWindowLongW(hwnd, GWL_STYLE, new_style as i32);
            SetWindowLongW(hwnd, GWL_EXSTYLE, new_ex as i32);
            let keep = SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED;
            SetWindowPos(hwnd, std::ptr::null_mut(), 0, 0, 0, 0, keep);
        }
        let (mut key, mut alpha, mut flags) = (0, 0, 0);
        if GetLayeredWindowAttributes(hwnd, &mut key, &mut alpha, &mut flags) == 0 {
            SetLayeredWindowAttributes(hwnd, 0, 255, LWA_ALPHA);
        }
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

    #[test]
    fn tyres_use_the_units_and_limits_of_each_game() {
        assert_eq!(pressure(Some(Sim::AcEvo), 140.296), "20.3 psi");
        assert_eq!(pressure(Some(Sim::Lmu), 172.4), "172 kPa");
        let ideal = [75.0, 100.0];
        assert_eq!(
            [32.0, 75.0, 100.0, 101.0].map(|t| tyre_color(t, ideal)),
            [ACCENT, GOOD, GOOD, BAD]
        );
    }

    #[test]
    fn default_widgets_do_not_overlap() {
        let r = Kind::ALL.map(|k| Widget::new(k).rect());
        for (i, a) in r.iter().enumerate() {
            assert!(r[i + 1..].iter().all(|b| !a.intersects(*b)), "{:?}", Kind::ALL[i]);
        }
    }

    #[test]
    fn snaps_to_edges_and_stays_on_screen() {
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 500.0));
        let at = |x, y, o: &[Rect]| snap(Rect::from_min_size(pos2(x, y), vec2(100.0, 100.0)), screen, o);
        assert_eq!(at(5.0, 200.0, &[]), pos2(0.0, 200.0));
        assert_eq!(at(-300.0, 900.0, &[]), pos2(0.0, 400.0));
        let other = Rect::from_min_size(pos2(200.0, 100.0), vec2(100.0, 100.0));
        assert_eq!(at(303.0, 104.0, &[other]), pos2(306.0, 100.0));
        assert_eq!(at(330.0, 150.0, &[other]), pos2(330.0, 150.0));
    }

    #[test]
    fn window_covers_only_the_widgets_that_are_on() {
        let mut c = OverlayCfg::default();
        c.widgets.iter_mut().for_each(|w| w.on = w.kind == Kind::Wheel);
        assert_eq!(c.bounds(), c.widgets[5].rect().expand(2.0));
        c.widgets[5].on = false;
        assert!(c.bounds().is_positive());
    }

    #[test]
    fn gear_needs_a_whole_click_on_it() {
        let run = |steps: &[(bool, bool)]| {
            let mut p = Press::default();
            steps.iter().filter(|s| p.update(s.0, s.1)).count()
        };
        // (em cima da engrenagem, botão apertado)
        assert_eq!(
            run(&[(true, false), (true, true), (true, true), (true, false), (true, false)]),
            1
        );
        // Apertou fora e arrastou para cima dela.
        assert_eq!(run(&[(false, true), (true, true), (true, false)]), 0);
        // Apertou nela e desistiu, saindo antes de soltar.
        assert_eq!(run(&[(true, true), (false, true), (false, false), (true, false)]), 0);
    }
}
