//! Um leitor por jogo, todos produzindo o mesmo `Frame`.

pub mod ac;
pub mod acevo;
pub mod ams2;
pub mod lmu;
pub mod mem;

use crate::model::{Frame, Sim};

pub trait Reader {
    /// Frame novo, ou `None` se o jogo não avançou desde a última leitura.
    fn poll(&mut self) -> Option<Frame>;
}

pub fn open(sim: Sim) -> Option<Box<dyn Reader>> {
    match sim {
        Sim::Lmu => lmu::Lmu::open().map(|r| Box::new(r) as _),
        Sim::Ac => ac::Ac::open().map(|r| Box::new(r) as _),
        Sim::AcEvo => acevo::AcEvo::open().map(|r| Box::new(r) as _),
        Sim::Ams2 => ams2::Ams2::open().map(|r| Box::new(r) as _),
        Sim::Demo => Some(Box::new(crate::demo::DemoReader::new())),
    }
}

const PSI_KPA: f32 = 6.894_757;

fn kpa(psi: [f32; 4]) -> [f32; 4] {
    psi.map(|p| p * PSI_KPA)
}

fn mean3(a: [f32; 4], b: [f32; 4], c: [f32; 4]) -> [f32; 4] {
    std::array::from_fn(|i| (a[i] + b[i] + c[i]) / 3.0)
}
