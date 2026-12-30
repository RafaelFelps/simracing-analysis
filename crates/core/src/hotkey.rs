//! Atalho global de teclado: funciona com o jogo em primeiro plano.

use serde::{Deserialize, Serialize};
use std::sync::{Arc, Mutex, mpsc::Sender};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hotkey {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    /// Nome da tecla: "O", "F8", "Insert".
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
    /// `None` quando a combinação não serve de atalho global.
    pub fn new(ctrl: bool, shift: bool, alt: bool, key: &str) -> Option<Self> {
        let key = key.to_string();
        let h = Hotkey { ctrl, shift, alt, key };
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

    /// O símbolo da tecla no X11, com a letra minúscula, que é o da tecla sem Shift.
    #[cfg(target_os = "linux")]
    fn keysym(&self) -> Option<u32> {
        Some(match self.vk()? {
            c @ 0x41..=0x5A => c + 0x20,
            c @ 0x30..=0x39 => c,
            f @ 0x70..=0x87 => 0xFFBE + f - 0x70,
            0x21 => 0xFF55,
            0x22 => 0xFF56,
            0x23 => 0xFF57,
            0x24 => 0xFF50,
            0x2D => 0xFF63,
            0x2E => 0xFFFF,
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

/// Como no Windows, lê o estado das teclas. No Wayland, quem responde é o XWayland, que só
/// sabe das teclas com um programa do X11 em foco; os jogos do Proton são.
#[cfg(target_os = "linux")]
pub fn listen(want: Arc<Mutex<Hotkey>>, tx: Sender<()>, wake: impl Fn() + Send + 'static) {
    std::thread::spawn(move || {
        let Ok(keys) = Keys::connect() else { return };
        let mut was = true;
        while let Ok(down) = keys.down() {
            let h = want.lock().unwrap_or_else(|e| e.into_inner()).clone();
            let any = |syms: &[u32]| syms.iter().any(|s| down.contains(s));
            let on = h.keysym().is_some_and(|k| any(&[k]))
                && any(&[0xFFE3, 0xFFE4]) == h.ctrl
                && any(&[0xFFE1, 0xFFE2]) == h.shift
                && any(&[0xFFE9, 0xFFEA, 0xFFE7, 0xFFE8]) == h.alt;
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

#[cfg(target_os = "linux")]
struct Keys {
    con: x11rb::rust_connection::RustConnection,
    /// Os símbolos de cada tecla, a partir do código `first`.
    syms: Vec<Vec<u32>>,
    first: usize,
}

#[cfg(target_os = "linux")]
impl Keys {
    fn connect() -> anyhow::Result<Keys> {
        use x11rb::{connection::Connection, protocol::xproto::ConnectionExt};
        let (con, _) = x11rb::connect(None)?;
        let (first, last) = (con.setup().min_keycode, con.setup().max_keycode);
        let map = con.get_keyboard_mapping(first, last - first + 1)?.reply()?;
        let per = map.keysyms_per_keycode.max(1) as usize;
        let syms = map.keysyms.chunks(per).map(<[u32]>::to_vec).collect();
        let first = first as usize;
        Ok(Keys { con, syms, first })
    }

    /// Os símbolos das teclas apertadas agora.
    fn down(&self) -> anyhow::Result<Vec<u32>> {
        use x11rb::protocol::xproto::ConnectionExt;
        let bits = self.con.query_keymap()?.reply()?.keys;
        let on = |code: usize| bits.get(code / 8).is_some_and(|b| b & 1 << (code % 8) != 0);
        let pressed = self.syms.iter().enumerate().filter(|(i, _)| on(i + self.first));
        Ok(pressed.flat_map(|(_, s)| s.iter().copied()).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_keys_and_refuses_bare_letters() {
        assert_eq!(Hotkey::default().vk(), Some(b'O' as u32));
        assert_eq!(Hotkey::default().label(), "Ctrl+Alt+O");
        let new = Hotkey::new;
        assert!(new(false, false, false, "O").is_none());
        assert!(new(false, true, false, "1").is_none());
        assert_eq!(new(false, false, false, "F8").unwrap().vk(), Some(0x77));
        assert_eq!(new(false, false, true, "1").unwrap().vk(), Some(b'1' as u32));
        assert!(new(true, false, false, "Space").is_none());
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn every_key_has_an_x11_symbol() {
        let sym = |k| Hotkey::new(true, false, false, k).unwrap().keysym();
        assert_eq!(["O", "1", "F1", "F24"].map(sym), [0x6F, 0x31, 0xFFBE, 0xFFD5].map(Some));
        assert!(
            ["PageUp", "PageDown", "End", "Home", "Insert", "Delete"]
                .iter()
                .all(|k| sym(k).is_some())
        );
    }

    /// Aperta F24 de verdade; rode com um jogo em foco: `cargo test -- --ignored`.
    #[test]
    #[ignore]
    #[cfg(windows)]
    fn hears_a_real_key() {
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::{KEYEVENTF_KEYUP, keybd_event};
        let want = Arc::new(Mutex::new(Hotkey::new(false, false, false, "F24").unwrap()));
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
