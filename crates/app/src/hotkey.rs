//! O botão que troca o atalho global.

use eframe::egui::{Context, Event, Id, Key, Ui};
pub use sra_core::hotkey::{Hotkey, listen};

const CAPTURING: &str = "capturando-atalho";

/// Verdadeiro enquanto o usuário escolhe a nova tecla.
pub fn capturing(ctx: &Context) -> bool {
    ctx.data(|d| d.get_temp(Id::unique(CAPTURING))).unwrap_or(false)
}

/// Botão que mostra o atalho e, clicado, espera a nova combinação.
pub fn picker(ui: &mut Ui, h: &mut Hotkey) {
    let mut on = capturing(ui.ctx());
    let text = if on {
        "Aperte a combinação…".to_string()
    } else {
        h.label()
    };
    if ui
        .button(text)
        .on_hover_text("Clique e aperte as teclas. Letras e números precisam de Ctrl ou Alt; Esc cancela.")
        .clicked()
    {
        on = !on;
    }
    if on {
        let pressed = ui.input(|i| {
            i.events.iter().find_map(|e| match e {
                Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } => Some((*key, *modifiers)),
                _ => None,
            })
        });
        match pressed {
            Some((Key::Escape, _)) => on = false,
            Some((key, m)) => {
                if let Some(new) = Hotkey::new(m.ctrl, m.shift, m.alt, key.name()) {
                    *h = new;
                    on = false;
                }
            }
            None => {}
        }
    }
    ui.ctx().data_mut(|d| d.insert_temp(Id::unique(CAPTURING), on));
}
