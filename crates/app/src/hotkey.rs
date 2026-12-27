//! Atalho global de teclado: funciona com o jogo em primeiro plano.

use eframe::egui::{Context, Event, Id, Key, Modifiers, Ui};
use serde::{Deserialize, Serialize};
use std::sync::{Arc, Mutex, mpsc::Sender};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hotkey {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    /// Nome da tecla no egui: "O", "F8", "Insert".
    pub key: String,
}

impl Default for Hotkey {
    fn default() -> Self {
        Hotkey {
            // Ctrl+Shift+O, o óbvio, já é do overlay de métricas da AMD.
            ctrl: true,
            shift: false,
            alt: true,
            key: "O".into(),
        }
    }
}

impl Hotkey {
    fn new(m: Modifiers, key: Key) -> Option<Self> {
        let h = Hotkey {
            ctrl: m.ctrl,
            shift: m.shift,
            alt: m.alt,
            key: key.name().into(),
        };
        h.vk().map(|_| h)
    }

    /// Código da tecla no Windows. Letras e números exigem Ctrl ou Alt: um atalho global
    /// só com eles impediria de digitar em qualquer programa.
    fn vk(&self) -> Option<u32> {
        let k = self.key.as_str();
        if let [c @ (b'A'..=b'Z' | b'0'..=b'9')] = k.as_bytes() {
            return (self.ctrl || self.alt).then_some(*c as u32);
        }
        if let Some(n) = k.strip_prefix('F').and_then(|n| n.parse::<u32>().ok()) {
            return (1..=24).contains(&n).then_some(0x6F + n);
        }
        Some(match k {
            "PageUp" => 0x21,
            "PageDown" => 0x22,
            "End" => 0x23,
            "Home" => 0x24,
            "Insert" => 0x2D,
            "Delete" => 0x2E,
            _ => return None,
        })
    }

    pub fn label(&self) -> String {
        let mut s = String::new();
        for (on, name) in [(self.ctrl, "Ctrl+"), (self.shift, "Shift+"), (self.alt, "Alt+")] {
            if on {
                s += name;
            }
        }
        s + &self.key
    }
}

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
                if let Some(new) = Hotkey::new(m, key) {
                    *h = new;
                    on = false;
                }
            }
            None => {}
        }
    }
    ui.ctx().data_mut(|d| d.insert_temp(Id::unique(CAPTURING), on));
}

/// Avisa a cada toque no atalho de `want`, que pode ser trocado a qualquer momento.
///
/// Lê o estado das teclas em vez de usar `RegisterHotKey`, porque um jogo em foco pode
/// desligar os atalhos registrados (`RIDEV_NOHOTKEYS`).
#[cfg(windows)]
pub fn listen(want: Arc<Mutex<Hotkey>>, tx: Sender<()>, wake: impl Fn() + Send + 'static) {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_CONTROL, VK_MENU, VK_SHIFT};
    // SAFETY: consulta sem ponteiros.
    let down = |vk: u32| unsafe { GetAsyncKeyState(vk as i32) } < 0;
    std::thread::spawn(move || {
        let mut was = true;
        loop {
            let h = want.lock().unwrap_or_else(|e| e.into_inner()).clone();
            let on = h.vk().is_some_and(down)
                && down(VK_CONTROL as u32) == h.ctrl
                && down(VK_SHIFT as u32) == h.shift
                && down(VK_MENU as u32) == h.alt;
            if on && !was {
                if tx.send(()).is_err() {
                    return;
                }
                wake();
            }
            was = on;
            std::thread::sleep(std::time::Duration::from_millis(15));
        }
    });
}

#[cfg(not(windows))]
pub fn listen(_: Arc<Mutex<Hotkey>>, _: Sender<()>, _: impl Fn() + Send + 'static) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_keys_and_refuses_bare_letters() {
        assert_eq!(Hotkey::default().vk(), Some(b'O' as u32));
        assert_eq!(Hotkey::default().label(), "Ctrl+Alt+O");
        assert!(Hotkey::new(Modifiers::NONE, Key::O).is_none());
        assert!(Hotkey::new(Modifiers::SHIFT, Key::Num1).is_none());
        assert_eq!(Hotkey::new(Modifiers::NONE, Key::F8).unwrap().vk(), Some(0x77));
        assert_eq!(Hotkey::new(Modifiers::ALT, Key::Num1).unwrap().vk(), Some(b'1' as u32));
        assert!(Hotkey::new(Modifiers::CTRL, Key::Space).is_none());
    }

    /// Aperta F24 de verdade; rode com um jogo em foco: `cargo test -- --ignored`.
    #[test]
    #[ignore]
    #[cfg(windows)]
    fn hears_a_real_key() {
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::{KEYEVENTF_KEYUP, keybd_event};
        let want = Arc::new(Mutex::new(Hotkey::new(Modifiers::NONE, Key::F24).unwrap()));
        let (tx, rx) = std::sync::mpsc::channel();
        listen(want, tx, || {});
        let wait = || std::thread::sleep(std::time::Duration::from_millis(100));
        wait();
        for _ in 0..3 {
            unsafe { keybd_event(0x87, 0, 0, 0) };
            wait();
            unsafe { keybd_event(0x87, 0, KEYEVENTF_KEYUP, 0) };
            wait();
        }
        assert_eq!(rx.try_iter().count(), 3);
    }
}
