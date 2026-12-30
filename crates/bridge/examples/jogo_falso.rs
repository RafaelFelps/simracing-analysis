//! Finge ser o Assetto Corsa, para testar a ponte no Wine sem o jogo: publica os três blocos
//! com um carro dando voltas de 20 s. `jogo_falso.exe <segundos> [lancador]`; com `lancador`,
//! abre outra cópia de si mesmo e fecha, como faz o do Assetto Corsa. Com `lmu`, publica no lugar
//! deles o bloco do Le Mans Ultimate, que é o maior, com um carro parado e o relógio andando.

#[cfg(windows)]
fn main() {
    use std::time::{Duration, Instant};
    use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
    use windows_sys::Win32::System::Memory::*;

    let args: Vec<String> = std::env::args().collect();
    println!("argumentos: {:?}", &args[1..]);
    if args.get(2).is_some_and(|a| a == "lancador") {
        std::process::Command::new(&args[0]).arg(&args[1]).spawn().unwrap();
        return;
    }
    let secs = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(60);
    let create = |name: &str, len: usize| {
        let wide: Vec<u16> = name.encode_utf16().chain([0]).collect();
        // SAFETY: cria um bloco próprio, com `len` bytes, que vive até o fim do programa.
        let view = unsafe {
            let none = std::ptr::null();
            let h = CreateFileMappingW(INVALID_HANDLE_VALUE, none, PAGE_READWRITE, 0, len as u32, wide.as_ptr());
            MapViewOfFile(h, FILE_MAP_ALL_ACCESS, 0, 0, 0).Value as *mut u8
        };
        assert!(!view.is_null());
        move |off: usize, bytes: &[u8]| {
            assert!(off + bytes.len() <= len);
            // SAFETY: dentro do bloco, conferido acima.
            unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), view.add(off), bytes.len()) }
        }
    };
    if args.get(2).is_some_and(|a| a == "lmu") {
        let block = create("LMU_Data", 324_824);
        // Um carro, o do jogador, na pontuação e na telemetria (ver `sims/lmu.rs`).
        block(1632, b"Pista falsa");
        block(1632 + 104, &1i32.to_le_bytes());
        block(1632 + 560 + 196, &[1]);
        block(128_464, &[1, 0, 1]);
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(secs) {
            block(128_468 + 12, &start.elapsed().as_secs_f64().to_le_bytes());
            std::thread::sleep(Duration::from_millis(10));
        }
        return;
    }
    let stat = create("Local\\acpmf_static", 688);
    let phys = create("Local\\acpmf_physics", 580);
    let graph = create("Local\\acpmf_graphics", 296);
    let text = |off: usize, s: &str| {
        let wide: Vec<u8> = s.encode_utf16().flat_map(u16::to_le_bytes).collect();
        stat(off, &wide);
    };
    text(0, "1.7");
    text(68, "carro_falso");
    text(134, "pista_falsa");
    text(200, "Piloto");
    const LEN: f32 = 1000.0;
    const LAP: f32 = 20.0;
    stat(520, &LEN.to_le_bytes());
    let start = Instant::now();
    let mut packet = 0i32;
    while start.elapsed() < Duration::from_secs(secs) {
        packet += 1;
        let t = start.elapsed().as_secs_f32() + LAP * 0.8;
        let (lap, at) = ((t / LAP) as i32, t % LAP / LAP);
        let angle = at * std::f32::consts::TAU;
        graph(4, &2i32.to_le_bytes());
        graph(132, &lap.to_le_bytes());
        graph(140, &((at * LAP * 1000.0) as i32).to_le_bytes());
        graph(144, &((LAP * 1000.0) as i32).to_le_bytes());
        graph(248, &at.to_le_bytes());
        graph(252, &(angle.cos() * 159.0).to_le_bytes());
        graph(260, &(angle.sin() * 159.0).to_le_bytes());
        phys(4, &1f32.to_le_bytes());
        phys(12, &40f32.to_le_bytes());
        phys(16, &4i32.to_le_bytes());
        phys(24, &0.2f32.to_le_bytes());
        phys(28, &(LEN / LAP * 3.6).to_le_bytes());
        phys(0, &packet.to_le_bytes());
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[cfg(not(windows))]
fn main() {
    eprintln!("Compile com --target x86_64-pc-windows-gnu e rode no Wine");
}
