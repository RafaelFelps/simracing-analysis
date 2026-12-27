// Reprodução em 3D, em WebGL2. O Rust só escreve os atributos data-* do canvas; o desenho
// lê esses atributos a cada quadro. No espaço do carro, x aponta para a frente, y para a
// direita e z para cima; no mundo, x e z são o plano e y é a altura.
"use strict";
(() => {
  const MINE = [0.941, 0.549, 0.102], REF = [0.2, 0.549, 0.929];
  const GOOD = [0.28, 0.78, 0.42], BAD = [1, 0.36, 0.38], IDLE = [0.62, 0.64, 0.68];
  const SKY = [0.114, 0.165, 0.227], GRASS = [0.11, 0.169, 0.114], ROAD = [0.227, 0.227, 0.239];
  // Largura aproximada: os jogos não publicam as bordas da pista.
  const HALF = 6, JOIN = 80;

  // A mesma projeção para tudo: a câmera só gira no plano, e a subida entra como inclinação.
  const PROJECT = `
    uniform vec3 eye; uniform vec3 fwd; uniform vec2 right; uniform vec4 lens; uniform float top;
    vec4 project(vec3 p) {
      vec3 d = p - eye;
      if (top > 0.5) return vec4(d.x * lens.x, -d.z * lens.y, -d.y / 400.0, 1.0);
      float z = dot(d.xz, fwd.xz);
      const float near = 0.4, far = 1500.0;
      return vec4(dot(d.xz, right) * lens.x, (d.y - z * fwd.y) * lens.y + z * lens.w,
                  (z * (far + near) - 2.0 * far * near) / (far - near), z);
    }`;
  const FLAT_V = `#version 300 es
    precision highp float; ${PROJECT}
    in vec3 pos; in vec3 plain; in vec3 pedal;
    uniform float pedals; uniform float lift; uniform vec4 tint;
    out vec3 color; out float far; out float alpha;
    void main() {
      gl_Position = project(pos);
      // Aproxima só a profundidade: a linha fica por cima do asfalto sem sair do lugar.
      gl_Position.z -= lift;
      color = tint.a > 0.0 ? tint.rgb : mix(plain, pedal, pedals);
      alpha = tint.a > 0.0 ? tint.a : 1.0;
      far = top > 0.5 ? 0.0 : gl_Position.w;
    }`;
  const FLAT_F = `#version 300 es
    precision highp float;
    in vec3 color; in float far; in float alpha; uniform vec3 sky; out vec4 o;
    void main() { float f = clamp(far / 420.0, 0.0, 1.0); o = vec4(mix(color, sky, f * f), alpha); }`;
  const CAR_V = `#version 300 es
    precision highp float; ${PROJECT}
    in vec3 pos; in vec3 normal; in vec2 uv;
    uniform vec3 at; uniform vec2 dir; uniform float slope; uniform float lift;
    out vec2 st; out float light;
    void main() {
      vec3 p = pos / 8000.0;
      gl_Position = project(vec3(at.x + dir.x * p.x - dir.y * p.y, at.y + slope * p.x + p.z,
                                 at.z + dir.y * p.x + dir.x * p.y));
      gl_Position.z -= top > 0.5 ? lift / 400.0 : lift / max(gl_Position.w, 1.0);
      // Sol alto, por trás e à direita: a câmera quase sempre vê a traseira.
      float d = dot(normal, vec3(-0.45, 0.30, 0.84));
      light = 0.62 + 0.50 * max(d, 0.0) + 0.12 * min(d, 0.0);
      st = uv;
    }`;
  const CAR_F = `#version 300 es
    precision highp float;
    in vec2 st; in float light; uniform sampler2D tex; uniform vec3 paint; uniform float fade;
    uniform int material; out vec4 o;
    void main() {
      vec4 t = texture(tex, st);
      vec3 c = t.rgb;
      // Só o preto puro é pintura; o cinza escuro da textura é fibra de carbono.
      if (material == 0) c += paint * (1.0 - min(max(t.r, max(t.g, t.b)) * 9.8, 1.0));
      // Sem transparência: o vidro mostra o interior escuro.
      if (material == 1) c = mix(vec3(0.094), c, t.a);
      o = vec4(mix(c * light, vec3(0.227, 0.227, 0.239), fade), 1.0);
    }`;
  const TEXTURES = ["body", "glass", "floor", "tire", "wheel", "inside"];

  let model;
  const loadModel = () => (model ??= (async () => {
    const get = async (f) => {
      const r = await fetch(`/carro/${f}`);
      if (!r.ok) throw new Error(`${f}: ${r.status}`);
      return r;
    };
    const plain = { premultiplyAlpha: "none", colorSpaceConversion: "none" };
    const [mesh, ...images] = await Promise.all([
      get("malha.bin").then((r) => r.arrayBuffer()),
      ...TEXTURES.map((t) => get(`${t}.png`).then((r) => r.blob()).then((b) => createImageBitmap(b, plain))),
    ]);
    const v = new DataView(mesh), n = v.getUint32(0, true), m = v.getUint32(4, true);
    // Um grupo de triângulos por material: cada um usa uma textura.
    const groups = TEXTURES.map(() => []);
    for (let i = 0, o = 8 + n * 14; i < m; i++, o += 6) {
      const t = [0, 2, 4].map((k) => v.getUint16(o + k, true));
      groups[v.getUint8(8 + t[0] * 14 + 9)].push(...t);
    }
    return { vertices: new Uint8Array(mesh, 8, n * 14), groups, images };
  })().catch((e) => { model = undefined; throw e; }));

  // Posição na volta. O fim da volta raramente encosta no começo dela, porque o carro cruza a
  // linha em outro ponto da largura; os últimos metros são puxados até lá.
  function at(g, d) {
    d = ((d % g.len) + g.len) % g.len;
    const last = g.pos.length / 3 - 1, x = d / g.ds, i = Math.min(Math.floor(x), last - 1);
    const k = Math.min(x - i, 1), pull = Math.min(Math.max((d - g.len + JOIN) / JOIN, 0), 1);
    return [0, 1, 2].map((c) => {
      const a = g.pos[i * 3 + c], b = g.pos[i * 3 + 3 + c];
      return a + (b - a) * k + (g.pos[c] - g.pos[last * 3 + c]) * pull;
    });
  }
  function heading(g, d, r) {
    const a = at(g, d - r), b = at(g, d + r), x = b[0] - a[0], z = b[2] - a[2];
    const h = Math.max(Math.hypot(x, z), 0.01);
    return { dir: [x / h, z / h], slope: (b[1] - a[1]) / h };
  }
  function find(g, t) {
    let a = 0, b = g.t.length - 1;
    if (t <= g.t[0]) return 0;
    if (t >= g.t[b]) return g.len;
    while (b - a > 1) { const m = (a + b) >> 1; g.t[m] <= t ? (a = m) : (b = m); }
    return (a + (t - g.t[a]) / Math.max(g.t[b] - g.t[a], 1e-6)) * g.ds;
  }

  // Faixas paralelas ao traçado `g`, em triângulos: [de, até, cor, cor com pedais].
  function ribbon(g, step, strips) {
    const n = Math.max(Math.ceil(g.len / step), 8), out = new Float32Array(n * strips.length * 54);
    const edge = [];
    for (let i = 0; i <= n; i++) {
      const d = (i % n) * (g.len / n);
      const { dir } = heading(g, d, 4);
      edge.push([at(g, d), [-dir[1], dir[0]]]);
    }
    let o = 0;
    for (const [from, to, plain, pedal] of strips) {
      for (let i = 0; i < n; i++) {
        const d = i * (g.len / n), cell = Math.min(Math.round(d / g.ds), g.t.length - 1);
        const [w0, w1] = [from(cell), to(cell)], c = plain(cell, d), p = pedal ? pedal(cell) : c;
        const put = ([q, s], w) => { out.set([q[0] + s[0] * w, q[1], q[2] + s[1] * w, ...c, ...p], o); o += 9; };
        const [a, b] = [edge[i], edge[i + 1]];
        put(a, w0); put(b, w0); put(b, w1); put(a, w0); put(b, w1); put(a, w1);
      }
    }
    return out;
  }

  function open(canvas) {
    const gl = canvas.getContext("webgl2", { antialias: true, alpha: false });
    if (!gl) return fail(canvas, "A placa de vídeo não abriu o 3D");
    const program = (vs, fs, names) => {
      const p = gl.createProgram();
      for (const [kind, src] of [[gl.VERTEX_SHADER, vs], [gl.FRAGMENT_SHADER, fs]]) {
        const s = gl.createShader(kind);
        gl.shaderSource(s, src); gl.compileShader(s);
        if (!gl.getShaderParameter(s, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(s));
        gl.attachShader(p, s);
      }
      names.forEach((name, i) => gl.bindAttribLocation(p, i, name));
      gl.linkProgram(p);
      if (!gl.getProgramParameter(p, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(p));
      const u = {};
      for (let i = 0; i < gl.getProgramParameter(p, gl.ACTIVE_UNIFORMS); i++) {
        const { name } = gl.getActiveUniform(p, i);
        u[name] = gl.getUniformLocation(p, name);
      }
      return { p, u };
    };
    const flat = program(FLAT_V, FLAT_F, ["pos", "plain", "pedal"]);
    const body = program(CAR_V, CAR_F, ["pos", "normal", "uv"]);
    const mesh = (data) => {
      const vao = gl.createVertexArray(), buf = gl.createBuffer();
      gl.bindVertexArray(vao); gl.bindBuffer(gl.ARRAY_BUFFER, buf);
      gl.bufferData(gl.ARRAY_BUFFER, data, gl.STATIC_DRAW);
      for (const i of [0, 1, 2]) { gl.enableVertexAttribArray(i); gl.vertexAttribPointer(i, 3, gl.FLOAT, false, 36, i * 12); }
      return { vao, count: data.length / 9 };
    };
    const shadow = { vao: gl.createVertexArray(), buf: gl.createBuffer() };
    gl.bindVertexArray(shadow.vao); gl.bindBuffer(gl.ARRAY_BUFFER, shadow.buf);
    gl.enableVertexAttribArray(0); gl.vertexAttribPointer(0, 3, gl.FLOAT, false, 0, 0);

    let laps, road, lines, car, clock = 0, before = 0, shown = "", loading = "";

    async function loadCar() {
      const m = await loadModel();
      const vao = gl.createVertexArray();
      gl.bindVertexArray(vao);
      gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
      gl.bufferData(gl.ARRAY_BUFFER, m.vertices, gl.STATIC_DRAW);
      gl.enableVertexAttribArray(0); gl.vertexAttribPointer(0, 3, gl.SHORT, false, 14, 0);
      gl.enableVertexAttribArray(1); gl.vertexAttribPointer(1, 3, gl.BYTE, true, 14, 6);
      gl.enableVertexAttribArray(2); gl.vertexAttribPointer(2, 2, gl.UNSIGNED_SHORT, true, 14, 10);
      gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, gl.createBuffer());
      gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, new Uint16Array(m.groups.flat()), gl.STATIC_DRAW);
      const textures = m.images.map((img) => {
        const t = gl.createTexture();
        gl.bindTexture(gl.TEXTURE_2D, t);
        gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, img);
        gl.generateMipmap(gl.TEXTURE_2D);
        gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR_MIPMAP_LINEAR);
        return t;
      });
      car = { vao, textures, counts: m.groups.map((g) => g.length) };
      shown = "";
    }

    async function loadLaps(key) {
      loading = key;
      const r = await fetch(`/cena/${key}`);
      if (!r.ok) throw new Error(`voltas: ${r.status}`);
      const v = await r.json();
      if (loading !== key) return;
      const { mine, reference: ref } = v, step = Math.max(1.5, ref.len / 9000);
      const corner = (i) => ref.corner[i] === 1, kerb = (i) => (corner(i) ? 0.8 : 0.2);
      const stripe = (i, d) => (corner(i) && Math.floor(d / 3) % 2 === 0 ? [0.72, 0.21, 0.21] : [0.8, 0.8, 0.8]);
      road = mesh(ribbon(ref, step, [
        [() => -HALF, () => HALF, () => ROAD],
        [(i) => -HALF - kerb(i), () => -HALF, stripe],
        [() => HALF, (i) => HALF + kerb(i), stripe],
      ]));
      const pedals = (g, own) => (i) => (!g.pedal ? own : [IDLE, GOOD, BAD][g.pedal[i]]);
      lines = [[ref, REF], [mine, MINE]].map(([g, c]) =>
        mesh(ribbon(g, step, [[() => -0.14, () => 0.14, () => c, pedals(g, c)]])));
      laps = v; shown = "";
    }

    function draw(now) {
      if (!canvas.isConnected) return gl.getExtension("WEBGL_lose_context")?.loseContext();
      requestAnimationFrame(draw);
      const s = canvas.dataset;
      if (s.voltas !== loading) loadLaps(s.voltas).catch((e) => fail(canvas, e.message));
      if (!laps || !car) return;
      // Entre dois avisos do Rust o relógio anda sozinho, e a diferença some aos poucos.
      const dt = Math.min((now - before) / 1000, 0.1), rate = +s.ritmo, want = +s.t;
      before = now;
      clock += rate * dt;
      const off = want - clock;
      clock = rate === 0 || Math.abs(off) > 0.12 ? want : clock + off * 0.08;

      const ratio = window.devicePixelRatio || 1;
      const w = Math.round(canvas.clientWidth * ratio), h = Math.round(canvas.clientHeight * ratio);
      const key = [w, h, clock, s.camera, s.zoom, s.pedais, s.junto, s.salto].join();
      if (key === shown || w === 0) return;
      shown = key;
      if (canvas.width !== w || canvas.height !== h) { canvas.width = w; canvas.height = h; }
      const { mine, reference: ref } = laps;
      const d = find(mine, clock), gd = s.junto === "true" ? d : find(ref, clock + +s.salto);
      const ahead = ((((gd - d) % ref.len) + ref.len * 1.5) % ref.len) - ref.len / 2;
      const top = s.camera === "cima", onboard = s.camera === "onboard", zoom = +s.zoom;

      const me = at(mine, d), u = { eye: me, fwd: [0, 0, 0], right: [1, 0], lens: [0, 0, 0, 0], top: top ? 1 : 0 };
      if (top) {
        const k = (h / 45) * zoom;
        u.lens = [(2 * k) / w, (2 * k) / h, 0, 0];
      } else {
        // Em perseguição, o zoom aproxima a câmera: ampliar a imagem tiraria o carro do quadro.
        const near = Math.min(Math.max(zoom, 0.4), 1.25);
        const back = onboard ? 0 : 8 / near, up = onboard ? 1.15 : 2.7 / Math.sqrt(near);
        const a = at(mine, d - 3 - back), b = at(mine, d + 9), e = at(mine, d - back);
        const x = b[0] - a[0], z = b[2] - a[2], n = Math.max(Math.hypot(x, z), 0.01);
        const f = Math.min(w * 0.62, h * 1.3) * (onboard ? zoom : 1);
        u.eye = [e[0], e[1] + up, e[2]];
        u.fwd = [x / n, (b[1] - a[1]) / n, z / n];
        u.right = [-z / n, x / n];
        u.lens = [(2 * f) / w, (2 * f) / h, 0, 0.28];
      }
      const use = ({ p, u: l }) => {
        gl.useProgram(p);
        gl.uniform3fv(l.eye, u.eye); gl.uniform3fv(l.fwd, u.fwd); gl.uniform2fv(l.right, u.right);
        gl.uniform4fv(l.lens, u.lens); gl.uniform1f(l.top, u.top);
        return l;
      };

      gl.viewport(0, 0, w, h);
      gl.disable(gl.SCISSOR_TEST);
      gl.clearColor(...(top ? [0.07, 0.09, 0.12] : SKY), 1);
      gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
      if (!top) {
        gl.enable(gl.SCISSOR_TEST); gl.scissor(0, 0, w, Math.round(h * 0.64));
        gl.clearColor(...GRASS, 1); gl.clear(gl.COLOR_BUFFER_BIT); gl.disable(gl.SCISSOR_TEST);
      }
      gl.enable(gl.DEPTH_TEST); gl.disable(gl.BLEND); gl.depthMask(true);

      let l = use(flat);
      gl.uniform3fv(l.sky, SKY); gl.uniform4f(l.tint, 0, 0, 0, 0);
      gl.uniform1f(l.pedals, s.pedais === "true" ? 1 : 0);
      [road, ...lines].forEach((m, i) => {
        gl.uniform1f(l.lift, i * (top ? 0.0004 : 0.004));
        gl.bindVertexArray(m.vao); gl.drawArrays(gl.TRIANGLES, 0, m.count);
      });

      // No onboard, a referência colada em você cobriria a visão.
      const cars = [];
      if (!onboard || ahead > 3) cars.push([ref, gd, REF, 0.3, 0]);
      if (!onboard) cars.push([mine, d, MINE, 0, 0.3]);
      const poses = cars.map(([g, x]) => ({ p: at(g, x), ...heading(g, x, 2) }));
      gl.enable(gl.BLEND); gl.blendFunc(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA); gl.depthMask(false);
      gl.uniform4f(l.tint, 0, 0, 0, 0.5); gl.uniform1f(l.lift, top ? 0.002 : 0.02);
      gl.bindVertexArray(shadow.vao); gl.bindBuffer(gl.ARRAY_BUFFER, shadow.buf);
      for (const { p, dir, slope } of poses) {
        const q = [[2.5, -0.95], [2.5, 0.95], [-2.5, -0.95], [-2.5, 0.95]].flatMap(([a, b]) =>
          [p[0] + dir[0] * a - dir[1] * b, p[1] + slope * a, p[2] + dir[1] * a + dir[0] * b]);
        gl.bufferData(gl.ARRAY_BUFFER, new Float32Array(q), gl.DYNAMIC_DRAW);
        gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
      }
      gl.disable(gl.BLEND); gl.depthMask(true);

      l = use(body);
      gl.activeTexture(gl.TEXTURE0); gl.uniform1i(l.tex, 0); gl.bindVertexArray(car.vao);
      cars.forEach(([, , color, fade, lift], i) => {
        gl.uniform3fv(l.at, poses[i].p); gl.uniform2fv(l.dir, poses[i].dir); gl.uniform1f(l.slope, poses[i].slope);
        gl.uniform3fv(l.paint, color); gl.uniform1f(l.fade, fade); gl.uniform1f(l.lift, lift);
        let from = 0;
        car.counts.forEach((n, m) => {
          gl.uniform1i(l.material, m); gl.bindTexture(gl.TEXTURE_2D, car.textures[m]);
          gl.drawElements(gl.TRIANGLES, n, gl.UNSIGNED_SHORT, from * 2);
          from += n;
        });
      });
      canvas.dataset.quadros = +(s.quadros || 0) + 1;
      if (gl.getError()) fail(canvas, "Erro no desenho em 3D");
    }
    loadCar().catch((e) => fail(canvas, e.message));
    requestAnimationFrame(draw);
  }

  const fail = (canvas, text) => { canvas.title = canvas.dataset.erro = text; console.error("3D:", text); };
  window.abrirCena = (id) => {
    const c = document.getElementById(id);
    if (!c || c.dataset.aberta) return;
    c.dataset.aberta = "sim";
    try { open(c); } catch (e) { fail(c, e.message); }
  };
})();
