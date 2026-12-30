//! O que o overlay pede direto ao X11: a tela, o mouse e ficar por cima do jogo.

use eframe::egui::{Pos2, Rect, pos2, vec2};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::time::{Duration, Instant};
use x11rb::connection::Connection;
use x11rb::protocol::randr::ConnectionExt as _;
use x11rb::protocol::xproto::*;
use x11rb::rust_connection::RustConnection;

thread_local! {
    static X: Option<(RustConnection, Window)> = x11rb::connect(None).ok().map(|(c, screen)| {
        let root = c.setup().roots[screen].root;
        (c, root)
    });
}

/// `None` se o X11 não responder.
fn ask<T>(f: impl FnOnce(&RustConnection, Window) -> anyhow::Result<T>) -> Option<T> {
    X.with(|x| x.as_ref().and_then(|(c, root)| f(c, *root).ok()))
}

fn rect(x: i16, y: i16, w: u16, h: u16) -> Rect {
    Rect::from_min_size(pos2(x as f32, y as f32), vec2(w as f32, h as f32))
}

/// Área de trabalho inteira e o monitor principal, em pixels.
pub fn desktop() -> (Rect, Rect) {
    let all = ask(|c, root| Ok(c.get_geometry(root)?.reply()?))
        .map_or(rect(0, 0, 1920, 1080), |g| rect(0, 0, g.width, g.height));
    let main = ask(|c, root| Ok(c.randr_get_monitors(root, true)?.reply()?.monitors))
        .and_then(|m| m.iter().find(|m| m.primary).or(m.first()).cloned())
        .map_or(all, |m| rect(m.x, m.y, m.width, m.height));
    (all, main)
}

/// Posição do mouse em pixels e se o botão principal está apertado, mesmo quando os cliques
/// passam direto pela janela.
pub fn mouse() -> Option<(Pos2, bool)> {
    let p = ask(|c, root| Ok(c.query_pointer(root)?.reply()?))?;
    let down = p.mask.contains(KeyButMask::BUTTON1);
    Some((pos2(p.root_x as f32, p.root_y as f32), down))
}

/// A janela não é gerenciada pelo ambiente, para ficar acima de um jogo em tela cheia. Por
/// isso é ela mesma que volta para o topo e, no modo de edição, pega o teclado.
#[derive(Default)]
pub struct Stack {
    raised: Option<Instant>,
    editing: bool,
    /// Quem tinha o teclado antes da edição.
    before: Option<Window>,
}

impl Stack {
    pub fn keep(&mut self, frame: &eframe::Frame, editing: bool) {
        let window = match frame.window_handle().map(|h| h.as_raw()) {
            Ok(RawWindowHandle::Xlib(h)) => h.window as Window,
            Ok(RawWindowHandle::Xcb(h)) => h.window.get(),
            _ => return,
        };
        if self.raised.is_none_or(|r| r.elapsed() > Duration::from_secs(1)) {
            self.raised = Some(Instant::now());
            let top = ConfigureWindowAux::new().stack_mode(StackMode::ABOVE);
            ask(|c, _| Ok(c.configure_window(window, &top)?.check()?));
        }
        if editing == self.editing {
            return;
        }
        let focus = |w: Window| {
            ask(|c, _| Ok(c.set_input_focus(InputFocus::PARENT, w, x11rb::CURRENT_TIME)?.check()?)).is_some()
        };
        if editing {
            let before = ask(|c, _| Ok(c.get_input_focus()?.reply()?.focus));
            // Falha enquanto a janela ainda não apareceu: tenta de novo no próximo quadro.
            self.editing = focus(window);
            self.before = before.filter(|w| self.editing && *w != window);
        } else {
            self.editing = false;
            self.before.take().map(focus);
        }
    }
}
