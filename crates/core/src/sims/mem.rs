//! Acesso somente leitura à memória compartilhada que os jogos publicam.
//! Nada é injetado nem escrito no processo do jogo.

/// Bytes copiados de uma página, com leitura por offset. Fora do limite = zero.
pub struct Page(pub Vec<u8>);

macro_rules! rd {
    ($name:ident, $t:ty) => {
        pub fn $name(&self, off: usize) -> $t {
            const N: usize = size_of::<$t>();
            self.0
                .get(off..off + N)
                .map_or(Default::default(), |b| <$t>::from_le_bytes(b.try_into().unwrap()))
        }
    };
}

impl Page {
    rd!(i16, i16);
    rd!(i32, i32);
    rd!(u32, u32);
    rd!(u64, u64);
    rd!(raw_f32, f32);
    rd!(raw_f64, f64);

    pub fn u8(&self, off: usize) -> u8 {
        self.0.get(off).copied().unwrap_or(0)
    }
    pub fn bool(&self, off: usize) -> bool {
        self.u8(off) != 0
    }
    /// NaN e infinito viram 0 para não contaminar a análise.
    pub fn f32(&self, off: usize) -> f32 {
        let v = self.raw_f32(off);
        if v.is_finite() { v } else { 0.0 }
    }
    pub fn f64(&self, off: usize) -> f32 {
        let v = self.raw_f64(off) as f32;
        if v.is_finite() { v } else { 0.0 }
    }
    pub fn f32x<const N: usize>(&self, off: usize) -> [f32; N] {
        std::array::from_fn(|i| self.f32(off + i * 4))
    }
    pub fn f64x3(&self, off: usize) -> [f32; 3] {
        std::array::from_fn(|i| self.f64(off + i * 8))
    }
    /// Texto terminado em NUL; aceita UTF-8 e, se inválido, trata como Latin-1.
    pub fn str(&self, off: usize, len: usize) -> String {
        let b = self.0.get(off..off + len).unwrap_or(&[]);
        let b = &b[..b.iter().position(|c| *c == 0).unwrap_or(b.len())];
        std::str::from_utf8(b)
            .map(str::to_string)
            .unwrap_or_else(|_| b.iter().map(|c| *c as char).collect())
            .trim()
            .to_string()
    }
    pub fn wstr(&self, off: usize, chars: usize) -> String {
        let u: Vec<u16> = (0..chars)
            .map(|i| self.i16(off + i * 2) as u16)
            .take_while(|c| *c != 0)
            .collect();
        String::from_utf16_lossy(&u).trim().to_string()
    }
}

#[cfg(windows)]
pub struct Mapping {
    handle: windows_sys::Win32::Foundation::HANDLE,
    ptr: *const u8,
    len: usize,
}

#[cfg(windows)]
impl Mapping {
    /// Abre um mapeamento existente; `None` se o jogo não estiver aberto ou se o
    /// bloco for menor que `min_len`.
    pub fn open(name: &str, min_len: usize) -> Option<Mapping> {
        use windows_sys::Win32::Foundation::CloseHandle;
        use windows_sys::Win32::System::Memory::*;
        let wide: Vec<u16> = name.encode_utf16().chain([0]).collect();
        // SAFETY: `wide` termina em NUL e vive durante a chamada; cada handle ou view
        // obtido é liberado aqui em caso de erro ou no Drop.
        unsafe {
            let handle = OpenFileMappingW(FILE_MAP_READ, 0, wide.as_ptr());
            if handle.is_null() {
                return None;
            }
            let view = MapViewOfFile(handle, FILE_MAP_READ, 0, 0, 0);
            if view.Value.is_null() {
                CloseHandle(handle);
                return None;
            }
            let mut info: MEMORY_BASIC_INFORMATION = std::mem::zeroed();
            let got = VirtualQuery(view.Value, &mut info, size_of::<MEMORY_BASIC_INFORMATION>());
            let m = Mapping {
                handle,
                ptr: view.Value as *const u8,
                len: if got == 0 { 0 } else { info.RegionSize },
            };
            (m.len >= min_len).then_some(m)
        }
    }

    pub fn read(&self, len: usize) -> Page {
        let n = len.min(self.len);
        let mut buf = vec![0u8; n];
        // SAFETY: `n` não passa do tamanho da região consultada em `open`. O jogo escreve
        // em paralelo; leituras rasgadas são detectadas por quem chama (contador do pacote).
        unsafe { std::ptr::copy_nonoverlapping(self.ptr, buf.as_mut_ptr(), n) };
        Page(buf)
    }
}

#[cfg(windows)]
impl Drop for Mapping {
    fn drop(&mut self) {
        use windows_sys::Win32::System::Memory::*;
        // SAFETY: ponteiro e handle foram obtidos em `open` e só são liberados aqui.
        unsafe {
            UnmapViewOfFile(MEMORY_MAPPED_VIEW_ADDRESS {
                Value: self.ptr as *mut _,
            });
            windows_sys::Win32::Foundation::CloseHandle(self.handle);
        }
    }
}

#[cfg(not(windows))]
pub struct Mapping;

#[cfg(not(windows))]
impl Mapping {
    pub fn open(_: &str, _: usize) -> Option<Mapping> {
        None
    }
    pub fn read(&self, _: usize) -> Page {
        Page(Vec::new())
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
    use windows_sys::Win32::System::Memory::*;

    #[test]
    fn opens_a_real_mapping_read_only() {
        let name = format!("Local\\sra_test_{}", std::process::id());
        assert!(Mapping::open(&name, 1).is_none());
        let wide: Vec<u16> = name.encode_utf16().chain([0]).collect();
        // SAFETY: cria um mapeamento próprio do teste e escreve só nos primeiros 4 bytes.
        unsafe {
            let h = CreateFileMappingW(
                INVALID_HANDLE_VALUE,
                std::ptr::null(),
                PAGE_READWRITE,
                0,
                5000,
                wide.as_ptr(),
            );
            let v = MapViewOfFile(h, FILE_MAP_ALL_ACCESS, 0, 0, 0);
            (v.Value as *mut f32).write(12.5);
        }
        let m = Mapping::open(&name, 5000).unwrap();
        let p = m.read(5000);
        assert_eq!((p.f32(0), p.0.len()), (12.5, 5000));
        assert!(Mapping::open(&name, 1 << 20).is_none());
    }
}
