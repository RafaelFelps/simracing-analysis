use sra_bridge::{BEAT, BLOCKS, HEADER, SEQ, file_name, header, now_ms};
use std::io::Write;
use std::os::windows::io::AsRawHandle;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
use windows_sys::Win32::System::JobObjects::*;
use windows_sys::Win32::System::Memory::*;
use windows_sys::Win32::System::Threading::GetCurrentProcess;

const MAX: usize = 4 << 20;

pub fn run() -> i32 {
    let mut args = std::env::args_os().skip(1);
    let (Some(dir), Some(game)) = (args.next(), args.next()) else {
        return 2;
    };
    let (dir, game) = (from_unix(&dir.to_string_lossy()), from_unix(&game.to_string_lossy()));
    let job = Job::new();
    let mut child = match Command::new(&game).args(args).spawn() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("simracing-analysis: não abri {}: {e}", game.display());
            return 1;
        }
    };
    let mut blocks = BLOCKS.map(|name| (name, None::<Mirror>));
    let mut next_look = Instant::now();
    let mut code = None;
    loop {
        if code.is_none() {
            code = child.try_wait().ok().flatten().map(|s| s.code().unwrap_or(0));
        }
        // O Assetto Corsa abre por um lançador, que pode fechar antes do jogo.
        if let Some(code) = code
            && !job.as_ref().is_some_and(Job::busy)
        {
            return code;
        }
        if next_look <= Instant::now() {
            next_look = Instant::now() + Duration::from_millis(500);
            for (name, mirror) in blocks.iter_mut().filter(|b| b.1.is_none()) {
                *mirror = Mirror::open(name, &dir);
            }
        }
        blocks.iter_mut().filter_map(|b| b.1.as_mut()).for_each(Mirror::update);
        std::thread::sleep(Duration::from_millis(4));
    }
}

/// `/home/eu/jogo.exe` vira `Z:\home\eu\jogo.exe`.
fn from_unix(p: &str) -> PathBuf {
    match p.starts_with('/') {
        true => format!("Z:{}", p.replace('/', "\\")).into(),
        false => p.into(),
    }
}

/// A ponte e todos os processos abertos a partir dela.
struct Job(HANDLE);

impl Job {
    fn new() -> Option<Job> {
        // SAFETY: sem nome nem atributos; `GetCurrentProcess` não precisa ser fechado.
        unsafe {
            let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            (!job.is_null() && AssignProcessToJobObject(job, GetCurrentProcess()) != 0).then_some(Job(job))
        }
    }

    /// Há algum processo além da própria ponte?
    fn busy(&self) -> bool {
        // SAFETY: a estrutura aceita zeros e o tamanho informado é o dela.
        unsafe {
            let mut info: JOBOBJECT_BASIC_ACCOUNTING_INFORMATION = std::mem::zeroed();
            let ok = QueryInformationJobObject(
                self.0,
                JobObjectBasicAccountingInformation,
                &mut info as *mut _ as *mut _,
                size_of_val(&info) as u32,
                std::ptr::null_mut(),
            );
            ok != 0 && info.ActiveProcesses > 1
        }
    }
}

struct View(*mut u8);

impl View {
    /// Fecha o `handle`: a view mantém o mapeamento vivo sozinha.
    fn new(handle: HANDLE, access: FILE_MAP) -> Option<View> {
        // SAFETY: `handle` é um mapeamento aberto por quem chama, ou nulo.
        unsafe {
            if handle.is_null() {
                return None;
            }
            let v = MapViewOfFile(handle, access, 0, 0, 0);
            CloseHandle(handle);
            (!v.Value.is_null()).then_some(View(v.Value as *mut u8))
        }
    }
}

impl Drop for View {
    fn drop(&mut self) {
        // SAFETY: o ponteiro veio de `MapViewOfFile` e só é liberado aqui.
        unsafe {
            UnmapViewOfFile(MEMORY_MAPPED_VIEW_ADDRESS {
                Value: self.0 as *mut _,
            })
        };
    }
}

struct Mirror {
    game: View,
    file: View,
    path: PathBuf,
    len: usize,
    /// O que já foi publicado, e o espaço das duas cópias que conferem uma à outra.
    last: Vec<u8>,
    copy: Vec<u8>,
    check: Vec<u8>,
    next_beat: Instant,
}

impl Mirror {
    fn open(name: &str, dir: &Path) -> Option<Mirror> {
        let wide: Vec<u16> = name.encode_utf16().chain([0]).collect();
        // SAFETY: `wide` termina em NUL.
        let game = View::new(
            unsafe { OpenFileMappingW(FILE_MAP_READ, 0, wide.as_ptr()) },
            FILE_MAP_READ,
        )?;
        // SAFETY: consulta a região da view recém-aberta.
        let len = unsafe {
            let mut info: MEMORY_BASIC_INFORMATION = std::mem::zeroed();
            match VirtualQuery(game.0 as *const _, &mut info, size_of_val(&info)) {
                0 => return None,
                _ => info.RegionSize.min(MAX),
            }
        };
        let path = dir.join(file_name(name));
        // Um arquivo novo, e não o antigo truncado: o app pode estar com ele aberto.
        let _ = std::fs::remove_file(&path);
        let mut options = std::fs::File::options();
        let mut f = options.read(true).write(true).create_new(true).open(&path).ok()?;
        f.write_all(&header(len)).ok()?;
        f.set_len((HEADER + len) as u64).ok()?;
        // SAFETY: `f` fica aberto durante a chamada.
        let handle = unsafe {
            let none = std::ptr::null();
            CreateFileMappingW(
                f.as_raw_handle() as HANDLE,
                none,
                PAGE_READWRITE,
                0,
                0,
                none as *const u16,
            )
        };
        Some(Mirror {
            game,
            file: View::new(handle, FILE_MAP_WRITE)?,
            path,
            len,
            last: Vec::new(),
            copy: vec![0; len],
            check: vec![0; len],
            next_beat: Instant::now(),
        })
    }

    fn update(&mut self) {
        // SAFETY: `game` tem `len` bytes e `file` tem `HEADER + len`; o cabeçalho é alinhado
        // e só a ponte escreve nele.
        let (seq, beat, data) = unsafe {
            for to in [&mut self.copy, &mut self.check] {
                std::ptr::copy_nonoverlapping(self.game.0, to.as_mut_ptr(), self.len);
            }
            let f = self.file.0;
            (
                AtomicU32::from_ptr(f.add(SEQ) as *mut u32),
                AtomicU64::from_ptr(f.add(BEAT) as *mut u64),
                f.add(HEADER),
            )
        };
        if self.next_beat <= Instant::now() {
            self.next_beat = Instant::now() + Duration::from_millis(200);
            beat.store(now_ms(), Ordering::Release);
        }
        // Cópias diferentes: o jogo estava escrevendo. Fica para a próxima vez.
        if self.copy != self.check || self.copy == self.last {
            return;
        }
        let n = seq.load(Ordering::Relaxed) | 1;
        seq.store(n, Ordering::SeqCst);
        // SAFETY: como acima.
        unsafe { std::ptr::copy_nonoverlapping(self.copy.as_ptr(), data, self.len) };
        seq.store(n.wrapping_add(1), Ordering::SeqCst);
        std::mem::swap(&mut self.copy, &mut self.last);
        self.copy.resize(self.len, 0);
    }
}

impl Drop for Mirror {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}
