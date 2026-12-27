//! O carro da reprodução: uma BMW M4 GT3 simplificada para 29 mil triângulos.
//!
//! O egui não tem teste de profundidade, então os carros são desenhados aqui, em uma imagem
//! própria que entra na cena como textura. No espaço do carro, x aponta para a frente, y para
//! a direita e z para cima, a partir do chão no centro.

use eframe::egui::*;
use std::sync::OnceLock;

type V3 = [f32; 3];

struct Vertex {
    pos: V3,
    normal: V3,
    uv: [f32; 2],
    material: usize,
}

struct Texture {
    side: usize,
    rgba: Vec<[u8; 4]>,
}

struct Model {
    vertices: Vec<Vertex>,
    triangles: Vec<[u16; 3]>,
    textures: Vec<Texture>,
}

/// Ordem dos materiais na malha.
const BODY: usize = 0;
const GLASS: usize = 1;

fn model() -> &'static Model {
    static MODEL: OnceLock<Model> = OnceLock::new();
    MODEL.get_or_init(|| {
        let data = include_bytes!("../assets/m4gt3/malha.bin");
        let count = |i: usize| u32::from_le_bytes([data[i], data[i + 1], data[i + 2], data[i + 3]]) as usize;
        const STRIDE: usize = 14;
        let (vertices, triangles) = data[8..].split_at(count(0) * STRIDE);
        debug_assert_eq!(triangles.len(), count(4) * 6);
        let vertices = vertices.as_chunks::<STRIDE>().0.iter().map(|b| {
            let word = |i: usize| [b[i], b[i + 1]];
            Vertex {
                pos: [0, 2, 4].map(|i| i16::from_le_bytes(word(i)) as f32 / 8000.0),
                normal: [6, 7, 8].map(|i| b[i] as i8 as f32 / 127.0),
                material: b[9] as usize,
                uv: [10, 12].map(|i| u16::from_le_bytes(word(i)) as f32 / 65535.0),
            }
        });
        let index = |b: &[u8], i: usize| u16::from_le_bytes([b[i], b[i + 1]]);
        let vertices: Vec<Vertex> = vertices.collect();
        let triangles = triangles.as_chunks::<6>().0.iter().map(|b| {
            let t = [index(b, 0), index(b, 2), index(b, 4)];
            let [a, b, c] = t.map(|i| &vertices[i as usize]);
            // Todos com o mesmo sentido visto de fora, para descartar os que estão de costas.
            let side = |v: &Vertex| -> V3 { std::array::from_fn(|k| v.pos[k] - a.pos[k]) };
            let (u, v) = (side(b), side(c));
            let out: f32 = (0..3)
                .map(|k| {
                    let (i, j) = ((k + 1) % 3, (k + 2) % 3);
                    (u[i] * v[j] - u[j] * v[i]) * (a.normal[k] + b.normal[k] + c.normal[k])
                })
                .sum();
            if out < 0.0 { [t[0], t[2], t[1]] } else { t }
        });
        Model {
            triangles: triangles.collect(),
            vertices,
            textures: [
                include_bytes!("../assets/m4gt3/body.png").as_slice(),
                include_bytes!("../assets/m4gt3/glass.png"),
                include_bytes!("../assets/m4gt3/floor.png"),
                include_bytes!("../assets/m4gt3/tire.png"),
                include_bytes!("../assets/m4gt3/wheel.png"),
                include_bytes!("../assets/m4gt3/inside.png"),
            ]
            .map(texture)
            .into(),
        }
    })
}

/// O ícone das janelas do app.
pub fn window_icon() -> eframe::egui::IconData {
    let t = texture(include_bytes!("../assets/icone.png"));
    eframe::egui::IconData {
        width: t.side as u32,
        height: t.side as u32,
        rgba: t.rgba.into_flattened(),
    }
}

fn texture(file: &[u8]) -> Texture {
    let mut reader = png::Decoder::new(std::io::Cursor::new(file))
        .read_info()
        .expect("textura do carro");
    let mut data = vec![0; reader.output_buffer_size().expect("tamanho da textura")];
    let info = reader.next_frame(&mut data).expect("textura do carro");
    assert_eq!(info.color_type, png::ColorType::Rgba);
    Texture {
        side: info.width as usize,
        rgba: data.as_chunks::<4>().0.to_vec(),
    }
}

/// Posição e direção do carro no mundo: x e z no plano, y para cima, como na telemetria.
#[derive(Clone, Copy, PartialEq)]
pub struct Pose {
    pub at: V3,
    /// Unitário, no plano.
    pub forward: [f32; 2],
    pub slope: f32,
}

impl Pose {
    fn world(&self, p: V3) -> V3 {
        let (f, r) = (self.forward, [-self.forward[1], self.forward[0]]);
        [
            self.at[0] + f[0] * p[0] + r[0] * p[1],
            self.at[1] + self.slope * p[0] + p[2],
            self.at[2] + f[1] * p[0] + r[1] * p[1],
        ]
    }
}

#[derive(Clone, Copy, PartialEq)]
pub struct Car {
    pub pose: Pose,
    /// Substitui o preto da carroceria; a faixa e os logos ficam como no original.
    pub color: Color32,
    /// Mistura com a cor do asfalto, para a referência não competir com o seu carro.
    pub fade: f32,
    /// Metros a menos na profundidade: decide quem fica por cima quando os dois coincidem.
    pub lift: f32,
}

/// Pontos da imagem por pixel da tela, em cada eixo, para suavizar as bordas.
const SAMPLES: usize = 2;

/// `project` leva um ponto do mundo à tela e à profundidade; `None` quando está atrás da câmera.
/// `id` identifica a textura entre um quadro e outro.
pub fn draw(p: &Painter, id: Id, clip: Rect, cars: &[Car], project: impl Fn(V3) -> Option<(Pos2, f32)>) {
    for car in cars {
        let shadow = [
            [2.5, -0.95, 0.0],
            [2.5, 0.95, 0.0],
            [-2.5, 0.95, 0.0],
            [-2.5, -0.95, 0.0],
        ];
        let pts: Option<Vec<Pos2>> = shadow
            .iter()
            .map(|v| project(car.pose.world(*v)).map(|q| q.0))
            .collect();
        if let Some(pts) = pts {
            p.add(Shape::convex_polygon(pts, Color32::from_black_alpha(130), Stroke::NONE));
        }
    }
    let m = model();
    let points: Vec<Vec<Option<(Pos2, f32)>>> = cars
        .iter()
        .map(|c| {
            let put = |v: &Vertex| project(c.pose.world(v.pos)).map(|(q, z)| (q, 1.0 / (z - c.lift).max(0.1)));
            m.vertices.iter().map(put).collect()
        })
        .collect();
    let mut area = Rect::NOTHING;
    points.iter().flatten().flatten().for_each(|q| area.extend_with(q.0));
    let ppp = p.ctx().pixels_per_point();
    let area = area.expand(1.0).intersect(clip);
    if !area.is_positive() {
        return;
    }
    // Alinhada aos pixels da tela, para a imagem não ser borrada ao ser ampliada.
    let min = (area.min.to_vec2() * ppp).floor();
    let size = ((area.max.to_vec2() * ppp).ceil() - min).max(Vec2::splat(1.0));
    let to = Rect::from_min_size((min / ppp).to_pos2(), size / ppp);
    let show = |t: &TextureHandle| {
        let uv = Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0));
        p.with_clip_rect(p.clip_rect().intersect(clip))
            .image(t.id(), to, uv, Color32::WHITE);
    };
    // Com a reprodução parada, a imagem anterior continua valendo.
    let now = Shown {
        cars: cars.to_vec(),
        place: (to, ppp),
        sample: points.iter().map(|c| [c[0], c[c.len() / 2]]).collect(),
    };
    let old = p.ctx().data(|d| d.get_temp::<(TextureHandle, Shown)>(id));
    if let Some((t, _)) = old.as_ref().filter(|o| o.1 == now) {
        return show(t);
    }
    let mut ready = Vec::with_capacity(cars.len() * m.triangles.len());
    for (car, pts) in cars.iter().zip(&points) {
        for t in &m.triangles {
            let i = t.map(usize::from);
            if let [Some(a), Some(b), Some(c)] = i.map(|i| pts[i]) {
                let at = |(q, w): (Pos2, f32)| {
                    let s = (q.to_vec2() * ppp - min) * SAMPLES as f32;
                    [s.x, s.y, w]
                };
                let q = [at(a), at(b), at(c)];
                if facing(q) > 1e-6 {
                    ready.push((q, i.map(|i| &m.vertices[i]), car));
                }
            }
        }
    }
    // De perto para longe: o que fica escondido nem chega a ser pintado.
    ready.sort_unstable_by(|a, b| b.0[0][2].total_cmp(&a.0[0][2]));
    // Uma faixa horizontal por linha de execução.
    let (w, h) = (size.x as usize, size.y as usize);
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get()).clamp(1, 6);
    let band = h.div_ceil(threads);
    let pixels = std::thread::scope(|s| {
        let work: Vec<_> = (0..h)
            .step_by(band)
            .map(|top| {
                let ready = &ready;
                s.spawn(move || {
                    let mut img = Raster::new(w, top, band.min(h - top));
                    ready.iter().for_each(|(q, v, car)| img.triangle(*q, *v, car));
                    img.finish()
                })
            })
            .collect();
        work.into_iter()
            .flat_map(|t| t.join().expect("desenho do carro"))
            .collect()
    });
    let img = ColorImage::new([w, h], pixels);
    let tex = match old {
        Some((mut t, _)) => {
            t.set(img, TextureOptions::LINEAR);
            t
        }
        None => p.ctx().load_texture("carros", img, TextureOptions::LINEAR),
    };
    show(&tex);
    p.ctx().data_mut(|d| d.insert_temp(id, (tex, now)));
}

/// O que a imagem guardada mostra.
#[derive(Clone, PartialEq)]
struct Shown {
    cars: Vec<Car>,
    place: (Rect, f32),
    /// Dois pontos de cada carro na tela bastam para notar que a câmera mudou.
    sample: Vec<[Option<(Pos2, f32)>; 2]>,
}

/// Dobro da área na tela; negativo quando a face está de costas.
fn facing([a, b, c]: [V3; 3]) -> f32 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}

struct Raster {
    /// Em amostras, não em pixels.
    w: usize,
    h: usize,
    /// Primeira linha da faixa.
    top: usize,
    /// Inverso da profundidade; zero onde não há carro.
    depth: Vec<f32>,
    rgb: Vec<[u8; 3]>,
}

impl Raster {
    fn new(w: usize, top: usize, h: usize) -> Raster {
        let (w, h) = (w * SAMPLES, h * SAMPLES);
        Raster {
            w,
            h,
            top: top * SAMPLES,
            depth: vec![0.0; w * h],
            rgb: vec![[0; 3]; w * h],
        }
    }

    fn triangle(&mut self, q: [V3; 3], v: [&Vertex; 3], car: &Car) {
        let [a, b, c] = q.map(|p| [p[0], p[1] - self.top as f32, p[2]]);
        let range = |k: usize, max: usize| {
            let (lo, hi) = (a[k].min(b[k]).min(c[k]), a[k].max(b[k]).max(c[k]));
            (
                (lo - 0.5).ceil().max(0.0) as usize,
                ((hi + 0.5).ceil().max(0.0) as usize).min(max),
            )
        };
        let ((x0, x1), (y0, y1)) = (range(0, self.w), range(1, self.h));
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        let per = 1.0 / facing(q);
        let light = v.map(|v| shade(v.normal));
        let tex = &model().textures[v[0].material];
        for y in y0..y1 {
            for x in x0..x1 {
                let (dx, dy) = (x as f32 + 0.5 - a[0], y as f32 + 0.5 - a[1]);
                let k1 = (dx * (c[1] - a[1]) - dy * (c[0] - a[0])) * per;
                let k2 = ((b[0] - a[0]) * dy - (b[1] - a[1]) * dx) * per;
                let k0 = 1.0 - k1 - k2;
                if k0 < 0.0 || k1 < 0.0 || k2 < 0.0 {
                    continue;
                }
                let mix = |f: [f32; 3]| f[0] * k0 + f[1] * k1 + f[2] * k2;
                let (w, i) = (mix([a[2], b[2], c[2]]), y * self.w + x);
                if w <= self.depth[i] {
                    continue;
                }
                self.depth[i] = w;
                let at = |k: usize| ((mix(v.map(|v| v.uv[k])) * tex.side as f32) as usize).min(tex.side - 1);
                let texel = tex.rgba[at(1) * tex.side + at(0)];
                self.rgb[i] = paint(texel, v[0].material, mix(light), car);
            }
        }
    }

    /// Junta as amostras de cada pixel.
    fn finish(self) -> Vec<Color32> {
        let (w, h) = (self.w / SAMPLES, self.h / SAMPLES);
        let mut out = Vec::with_capacity(w * h);
        for y in 0..h {
            for x in 0..w {
                let (mut sum, mut n) = ([0u32; 3], 0u32);
                for s in 0..SAMPLES * SAMPLES {
                    let i = (y * SAMPLES + s / SAMPLES) * self.w + x * SAMPLES + s % SAMPLES;
                    if self.depth[i] > 0.0 {
                        n += 1;
                        (0..3).for_each(|k| sum[k] += self.rgb[i][k] as u32);
                    }
                }
                // Já multiplicado pela cobertura, como o egui espera.
                let all = (SAMPLES * SAMPLES) as u32;
                let [r, g, b] = sum.map(|c| (c / all) as u8);
                out.push(Color32::from_rgba_premultiplied(r, g, b, (n * 255 / all) as u8));
            }
        }
        out
    }
}

/// Sol alto, por trás e à direita: a câmera quase sempre vê a traseira.
fn shade(n: V3) -> f32 {
    const SUN: V3 = [-0.45, 0.30, 0.84];
    let d = n[0] * SUN[0] + n[1] * SUN[1] + n[2] * SUN[2];
    0.62 + 0.50 * d.max(0.0) + 0.12 * d.min(0.0)
}

fn paint(texel: [u8; 4], material: usize, light: f32, car: &Car) -> [u8; 3] {
    const ASPHALT: V3 = [58.0, 58.0, 61.0];
    let color = [car.color.r(), car.color.g(), car.color.b()];
    let [r, g, b, alpha] = texel;
    // Só o preto puro é pintura; o cinza escuro da textura é fibra de carbono.
    let plain = 1.0 - (r.max(g).max(b) as f32 / 26.0).min(1.0);
    let clear = 1.0 - alpha as f32 / 255.0;
    std::array::from_fn(|k| {
        let mut c = texel[k] as f32;
        if material == BODY {
            c += color[k] as f32 * plain;
        } else if material == GLASS {
            // Sem transparência: o vidro mostra o interior escuro.
            c = c * (1.0 - clear) + 24.0 * clear;
        }
        let c = c * light;
        (c + (ASPHALT[k] - c) * car.fade).clamp(0.0, 255.0) as u8
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn model_is_complete() {
        let m = model();
        assert_eq!(m.textures.len(), 6);
        assert!(m.triangles.iter().flatten().all(|i| (*i as usize) < m.vertices.len()));
        assert!(m.vertices.iter().all(|v| v.material < m.textures.len()));
        // Medidas do carro real: 5,0 x 2,0 m, com as rodas no chão.
        let size = |k: usize| {
            let of = |v: &Vertex| v.pos[k];
            let (lo, hi) = (
                m.vertices.iter().map(of).fold(9.0, f32::min),
                m.vertices.iter().map(of).fold(-9.0, f32::max),
            );
            assert!(k != 2 || lo.abs() < 0.01);
            hi - lo
        };
        assert!((4.8..5.2).contains(&size(0)) && (1.9..2.2).contains(&size(1)));
    }

    /// `cargo test --release draw_cost -- --ignored --nocapture`
    #[test]
    #[ignore = "mede o tempo, não verifica nada"]
    fn draw_cost() {
        let ctx = Context::default();
        let at = |x: f32, z: f32| Pose {
            at: [x, 0.0, z],
            forward: [1.0, 0.0],
            slope: 0.0,
        };
        let car = |pose| Car {
            pose,
            color: Color32::RED,
            fade: 0.0,
            lift: 0.0,
        };
        for (i, k) in [0.5f32, 0.5, 0.5, 1.0, 1.0, 1.0].into_iter().enumerate() {
            let mut took = 0.0;
            let mut out = ctx.run_ui(RawInput::default(), |ui| {
                let t = std::time::Instant::now();
                let cars = [car(at(i as f32 * 0.01, 0.0)), car(at(0.0, 1.0))];
                let clip = Rect::from_min_size(Pos2::ZERO, vec2(1400.0, 700.0) * k);
                draw(ui.painter(), Id::unique("custo"), clip, &cars, |q| {
                    let z = q[0] + 8.0;
                    let at = pos2(700.0 + q[2] / z * 900.0, 250.0 + (2.7 - q[1]) / z * 900.0);
                    Some(((at.to_vec2() * k).to_pos2(), z))
                });
                took = t.elapsed().as_secs_f64() * 1000.0;
            });
            out.textures_delta.clear();
            println!("tamanho {k}: {took:.1} ms");
        }
    }
}
