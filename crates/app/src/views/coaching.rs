use super::*;
use crate::app::Confirm;
use sra_core::coaching::Step;

pub fn show(app: &mut App, ui: &mut Ui) {
    title(
        ui,
        "Coaching",
        "Uma curva por vez. A etapa conclui quando você cumpre a meta em 3 das últimas 5 voltas limpas.",
    );
    if app.flows.is_empty() {
        return empty(
            ui,
            "Nenhum treino criado",
            "Abra uma comparação em Análise e clique em \"Criar treino\".",
        );
    }
    ScrollArea::vertical().show(ui, |ui| {
        for (i, f) in app.flows.iter().enumerate() {
            card(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    section(ui, &track_label(&f.track, &f.layout));
                    ui.label(dim(format!("{} · {}", f.sim.label(), f.car)));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.small_button("Excluir treino").clicked() {
                            app.confirm = Some(("Excluir este treino e seu progresso?".into(), Confirm::Flow(i)));
                        }
                    });
                });
                let current = f.current();
                if current.is_none() {
                    ui.label(
                        RichText::new("Treino concluído. Compare com uma referência mais rápida para criar o próximo.")
                            .color(GOOD_TEXT),
                    );
                }
                for (k, s) in f.steps.iter().enumerate() {
                    step(ui, k, s, current == Some(k));
                }
            });
            ui.add_space(4.0);
        }
    });
}

fn step(ui: &mut Ui, k: usize, s: &Step, current: bool) {
    let edge = if current { Stroke::new(1.5, MINE) } else { Stroke::NONE };
    egui::Frame::new()
        .fill(RAISED)
        .stroke(edge)
        .corner_radius(6)
        .inner_margin(12)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!("{}. Curva {}", k + 1, s.corner))
                        .size(16.0)
                        .strong(),
                );
                let (t, c) = match (s.done, current) {
                    (true, _) => ("✔ concluída", GOOD_TEXT),
                    (_, true) => ("em treino", INK),
                    _ => ("depois", INK2),
                };
                ui.label(RichText::new(t).color(c));
            });
            ui.label(&s.tip);
            for c in s.causes.iter().take(3) {
                ui.label(dim(format!("• {c}")));
            }
            ui.label(format!(
                "Perda inicial: {:.2} s. Meta: perder no máximo {:.2} s.",
                s.baseline, s.target
            ));
            if s.attempts.is_empty() {
                if current {
                    ui.label(dim("As próximas voltas limpas neste carro e pista contam sozinhas."));
                }
                return;
            }
            ui.label(format!(
                "{} de {} acertos nas últimas 5 voltas",
                s.recent_hits(),
                Step::needed()
            ));
            attempts(ui, s);
        });
}

fn attempts(ui: &mut Ui, s: &Step) {
    let recent = &s.attempts[s.attempts.len().saturating_sub(20)..];
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width().min(560.0), 90.0), Sense::hover());
    let plot = Rect::from_min_max(r.min + vec2(44.0, 6.0), r.max - vec2(0.0, 6.0));
    let hi = recent.iter().copied().fold(s.baseline, f32::max) * 1.1;
    let lo = recent.iter().copied().fold(0.0, f32::min);
    let y = |v: f32| plot.bottom() - (v - lo) / (hi - lo) * plot.height();
    let p = ui.painter();
    p.line_segment(
        [pos2(plot.left(), y(0.0)), pos2(plot.right(), y(0.0))],
        Stroke::new(1.0, AXIS),
    );
    p.line_segment(
        [pos2(plot.left(), y(s.target)), pos2(plot.right(), y(s.target))],
        Stroke::new(1.0, INK),
    );
    p.text(
        pos2(plot.left() - 6.0, y(s.target)),
        Align2::RIGHT_CENTER,
        "meta",
        FontId::proportional(11.0),
        INK,
    );
    let w = plot.width() / 20.0;
    for (i, a) in recent.iter().enumerate() {
        let x = plot.left() + i as f32 * w + 2.0;
        let bar = Rect::from_two_pos(pos2(x, y(0.0)), pos2(x + (w - 2.0).min(22.0), y(*a)));
        // Barra cheia = dentro da meta; apagada = fora.
        p.rect_filled(bar, 3, if *a <= s.target { MINE } else { MINE.gamma_multiply(0.4) });
        if ui.rect_contains_pointer(bar.expand(3.0)) {
            p.text(
                pos2(x, bar.top() - 2.0),
                Align2::LEFT_BOTTOM,
                format!("{a:+.2} s"),
                FontId::proportional(12.0),
                INK,
            );
        }
    }
}
