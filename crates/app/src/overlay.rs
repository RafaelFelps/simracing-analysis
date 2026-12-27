//! Overlay: outro processo do mesmo executável, com janela transparente por cima do
//! jogo. Não injeta nada; só lê a telemetria publicada e a volta de referência.

use crate::charts::meter;
use crate::theme::*;
use eframe::egui::*;
use serde::{Deserialize, Serialize};
use sra_core::live::LiveRef;
use sra_core::model::*;
use sra_core::service::{self, Shared};
use sra_core::storage::Db;
use std::io::Read;
use std::sync::{Arc, atomic::Ordering::Relaxed};
use std::time::{Duration, Instant};

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct OverlayCfg {
    pub delta: bool,
    pub corner: bool,
    pub pedals: bool,
    pub map: bool,
    pub scale: f32,
    pub opacity: f32,
    pub moving: bool,
}

impl Default for OverlayCfg {
    fn default() -> Self {
        OverlayCfg {
            delta: true,
            corner: true,
            pedals: true,
            map: true,
            scale: 1.0,
            opacity: 0.7,
            moving: false,
        }
    }
}

const SIZE: Vec2 = vec2(640.0, 150.0);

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
    let cfg: OverlayCfg = db.get("overlay").ok().flatten().unwrap_or_default();
    let at: [f32; 2] = db.get("overlay_pos").ok().flatten().unwrap_or([400.0, 40.0]);
    let shared = Arc::new(Shared::default());
    shared.demo.store(demo, Relaxed);
    service::spawn(shared.clone(), None);
    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_title("SimRacing Analysis - Overlay")
            .with_inner_size(SIZE * cfg.scale)
            .with_position(at)
            .with_decorations(false)
            .with_transparent(true)
            .with_always_on_top()
            .with_taskbar(false)
            .with_active(false)
            .with_mouse_passthrough(!cfg.moving),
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
                reference: None,
                combo: Default::default(),
                next: Instant::now(),
                pos: at,
                shot,
                frames: 0,
            }))
        }),
    )
}

struct Overlay {
    db: Db,
    shared: Arc<Shared>,
    cfg: OverlayCfg,
    reference: Option<LiveRef>,
    combo: (String, String, String),
    next: Instant,
    pos: [f32; 2],
    shot: Option<std::path::PathBuf>,
    frames: u32,
}

impl Overlay {
    /// Uma vez por segundo: relê a configuração e a referência do carro e pista atuais.
    fn refresh(&mut self, ctx: &Context, sim: Option<Sim>, f: Option<&sra_core::model::Frame>) {
        if self.next > Instant::now() {
            return;
        }
        self.next = Instant::now() + Duration::from_secs(1);
        if let Ok(Some(cfg)) = self.db.get::<OverlayCfg>("overlay")
            && cfg != self.cfg
        {
            ctx.send_viewport_cmd(ViewportCommand::InnerSize(SIZE * cfg.scale));
            ctx.send_viewport_cmd(ViewportCommand::MousePassthrough(!cfg.moving));
            self.cfg = cfg;
        }
        if let Some(r) = ctx.input(|i| i.viewport().outer_rect) {
            let at = [r.min.x, r.min.y];
            if self.cfg.moving && at != self.pos {
                self.pos = at;
                let _ = self.db.put("overlay_pos", &at);
            }
        }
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
        show_layered(_frame);
        let live = self.shared.snapshot();
        self.refresh(&ctx, live.sim, live.frame.as_ref());
        ctx.request_repaint_after(Duration::from_millis(16));
        self.frames += 1;
        if self.frames == 180
            && let Some(dir) = self.shot.clone()
        {
            ctx.request_screenshot(move |img| {
                let _ = crate::app::save_png(&dir.join("9-overlay.png"), &img);
                std::process::exit(0);
            });
        }
        let rect = ui.max_rect();
        if self.cfg.moving {
            let r = ui.interact(rect, Id::unique("mover"), Sense::drag());
            if r.drag_started() {
                ctx.send_viewport_cmd(ViewportCommand::StartDrag);
            }
            ui.painter()
                .rect_stroke(rect.shrink(1.0), 10, Stroke::new(2.0, MINE), StrokeKind::Inside);
        }
        let p = ui.painter().clone();
        let text = |at: Pos2, a: Align2, s: String, size: f32, c: Color32| {
            p.text(at, a, s, FontId::proportional(size * self.cfg.scale), c)
        };
        let Some(f) = live.frame.filter(|f| f.live) else {
            if self.cfg.moving {
                text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    "Arraste para posicionar o overlay".into(),
                    16.0,
                    INK,
                );
            }
            return;
        };
        let k = self.cfg.scale;
        let back = Color32::from_black_alpha((self.cfg.opacity * 255.0) as u8);
        let mut x = rect.left() + 4.0 * k;
        let mut panel = |w: f32| {
            let r = Rect::from_min_size(pos2(x, rect.top() + 4.0 * k), vec2(w * k, 142.0 * k));
            p.rect_filled(r, 10, back);
            x += (w + 6.0) * k;
            r
        };
        let r = self.reference.as_ref();
        if self.cfg.delta {
            let b = panel(150.0);
            let c = b.center();
            match r {
                Some(r) => {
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
                None => {
                    text(c, Align2::CENTER_CENTER, "Sem referência".into(), 14.0, INK2);
                }
            }
        }
        if self.cfg.corner {
            let b = panel(210.0);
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
                    meter(&p, bar, d / 200.0, if d < 100.0 { WARN } else { INK2 });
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
        if self.cfg.pedals {
            let b = panel(110.0);
            for (i, (v, c, hit)) in [(f.brake, BAD, f.abs), (f.throttle, GOOD, f.tc)]
                .into_iter()
                .enumerate()
            {
                let m = Rect::from_min_size(
                    b.min + vec2((14.0 + i as f32 * 24.0) * k, 14.0 * k),
                    vec2(16.0, 114.0) * k,
                );
                meter(&p, m, v, if hit { WARN } else { c });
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
        if self.cfg.map
            && let Some(r) = r.filter(|r| r.grid.has_pos())
        {
            let b = panel(142.0).shrink(12.0 * k);
            let g = &r.grid;
            let mut bb = Rect::NOTHING;
            g.pos.iter().for_each(|q| bb.extend_with(pos2(q[0], q[2])));
            let s = (b.width() / bb.width()).min(b.height() / bb.height());
            let to = |q: [f32; 3]| b.center() + (pos2(q[0], q[2]) - bb.center()) * s;
            let mut path: Vec<Pos2> = g.pos.iter().step_by(8).map(|q| to(*q)).collect();
            path.push(to(g.pos[0]));
            p.add(Shape::line(path, Stroke::new(3.0 * k, INK2)));
            p.circle(to(g.pos[g.idx(f.lap_dist)]), 5.0 * k, MINE, Stroke::new(1.5, INK));
        }
    }
}

/// O winit liga `WS_EX_LAYERED` para a janela ignorar cliques, mas não define a opacidade
/// dela, e sem isso o Windows mostra só a moldura, sem o conteúdo. Alternar "Mover" desfaz
/// o ajuste, por isso ele é conferido a cada quadro.
#[cfg(windows)]
fn show_layered(frame: &eframe::Frame) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows_sys::Win32::Graphics::Dwm::{DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE, DwmSetWindowAttribute};
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    let Ok(handle) = frame.window_handle() else { return };
    let RawWindowHandle::Win32(h) = handle.as_raw() else {
        return;
    };
    let hwnd = h.hwnd.get() as *mut core::ffi::c_void;
    let (mut key, mut alpha, mut flags) = (0, 0, 0);
    // SAFETY: `hwnd` é a janela deste processo, viva durante o quadro, e os ponteiros são locais.
    unsafe {
        let layered = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_LAYERED != 0;
        if layered && GetLayeredWindowAttributes(hwnd, &mut key, &mut alpha, &mut flags) == 0 {
            SetLayeredWindowAttributes(hwnd, 0, 255, LWA_ALPHA);
            let none = DWMWA_COLOR_NONE;
            DwmSetWindowAttribute(hwnd, DWMWA_BORDER_COLOR as u32, (&raw const none).cast(), 4);
        }
    }
}
