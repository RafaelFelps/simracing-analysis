//! Um app só por pasta de dados: abrir de novo traz para a frente a janela que já existe.

use std::path::Path;
use std::time::{Duration, Instant};

use sra_core::turn::Turn;
use windows_sys::Win32::Foundation::{HWND, LPARAM};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetWindowTextW, GetWindowThreadProcessId, IsIconic, IsWindowVisible, SW_RESTORE, SW_SHOWNOACTIVATE,
    SetForegroundWindow, ShowWindowAsync,
};

const LOCK: &str = "janela.lock";
const PID: &str = "janela.pid";

/// A vez de ter a janela, a guardar enquanto o app estiver aberto. `None`: outro app já a tem
/// e a janela dele foi chamada. `focus` falso só a restaura, sem tirar o foco de ninguém.
pub fn claim(dir: &Path, title: &str, focus: bool) -> Option<Turn> {
    let mut turn = Turn::new(dir, LOCK);
    // O outro pode estar ainda abrindo ou já fechando, sem janela. Se nada mudar, abre assim mesmo.
    let limit = Instant::now() + Duration::from_secs(5);
    while !turn.mine() {
        let pid = std::fs::read_to_string(dir.join(PID)).ok().and_then(|s| s.parse().ok());
        if let Some(window) = pid.and_then(|pid| find(pid, title)) {
            raise(window, focus);
            return None;
        }
        if Instant::now() > limit {
            return Some(turn);
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let _ = std::fs::write(dir.join(PID), std::process::id().to_string());
    Some(turn)
}

struct Search<'a> {
    pid: u32,
    title: &'a str,
    found: Option<HWND>,
}

/// A janela visível do processo com esse título; minimizada também conta.
fn find(pid: u32, title: &str) -> Option<HWND> {
    unsafe extern "system" fn each(window: HWND, param: LPARAM) -> i32 {
        // SAFETY: `param` é o `Search` de `find`, vivo durante o `EnumWindows`.
        let search = unsafe { &mut *(param as *mut Search) };
        let mut pid = 0;
        let mut text = [0u16; 128];
        // SAFETY: `window` vem do sistema, e os ponteiros são de variáveis locais.
        let (len, visible) = unsafe {
            GetWindowThreadProcessId(window, &mut pid);
            if pid != search.pid {
                return 1;
            }
            let len = GetWindowTextW(window, text.as_mut_ptr(), text.len() as i32);
            (len.max(0) as usize, IsWindowVisible(window) != 0)
        };
        if visible && String::from_utf16_lossy(&text[..len]) == search.title {
            search.found = Some(window);
            return 0;
        }
        1
    }
    let mut search = Search {
        pid,
        title,
        found: None,
    };
    // SAFETY: `each` só usa o `Search` durante a chamada.
    unsafe { EnumWindows(Some(each), &mut search as *mut Search as LPARAM) };
    search.found
}

fn raise(window: HWND, focus: bool) {
    // SAFETY: se a janela fechou nesse meio-tempo, as chamadas só falham.
    unsafe {
        if IsIconic(window) != 0 {
            ShowWindowAsync(window, if focus { SW_RESTORE } else { SW_SHOWNOACTIVATE });
        }
        if focus {
            SetForegroundWindow(window);
        }
    }
}
