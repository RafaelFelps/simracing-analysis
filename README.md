# SimRacing Analysis

App para Windows, em Rust, que grava a telemetria dos simuladores, mostra onde você perde tempo e gerencia seus setups. Tudo fica no seu computador: não há conta nem servidor.

![Uma sessão](docs/img/3-sessao.png)

![Uma curva da sessão](docs/img/4-curva.png)

![Guia de pista](docs/img/5-guia.png)

## Jogos

| Jogo | Telemetria | Situação |
|---|---|---|
| Le Mans Ultimate | `LMU_Data` (oficial) | Offsets conferidos com o header do jogo e testes simulados. Validado em pista no Sebring School com o BMW M4 LMGT3: 3 voltas gravadas, melhor tempo igual ao do jogo e 7 curvas reconhecidas. Voltas anuladas conferidas com o Camaro ZL1 (Innovative) e a volta dos rivais numa sessão com 29 GT3 da IA, com tempos iguais aos do jogo. Falta ver uma sessão com categorias misturadas |
| Assetto Corsa EVO | `acevo_pmf_*` | Validado em pista na versão 0.10.2 (Monza, Time Attack): tempos iguais aos do jogo, 11 curvas reconhecidas, overlay, atalho e engrenagem funcionando sobre o jogo |
| Assetto Corsa | `acpmf_*` | Só testes automáticos |
| Automobilista 2 | `$pcars2$` | Só testes automáticos |

- **LMU**: em Configurações do jogo, "Enable external plugins" precisa estar ligado.
- **AMS2**: ligue a memória compartilhada "Project CARS 2" nas opções de sistema.
- **AC EVO**: o Free Roam não publica voltas, então nada é gravado nele.

## O que faz

- **Voltas ilimitadas**: gravação automática de toda volta completa, com pedais, volante, marcha, posição e pneus.
- **Sessões**: toda análise parte de uma sessão. A lista filtra por jogo, circuito, classe, carro, tipo e período; cada sessão mostra as voltas, a volta teórica, a regularidade e o mapa com o tempo ganho ou perdido em cada curva.
- **Curva a curva**: traçado, gráficos, tempo da curva em cada volta da sessão e o Timekiller, que aponta a causa da perda. Sua volta e a referência podem ser trocadas em qualquer tela.
- **Coaching**: transforma as 3 piores curvas em etapas com meta; as voltas seguintes contam sozinhas.
- **Guia de pista**: guias prontos, curva a curva, para estudar antes de correr: todas as pistas do LMU e do AC EVO e 36 das 66 do AMS2. Depois da primeira volta limpa, entram também os seus números. Cada guia mostra as fontes e avisa quando não foi conferido com um guia publicado. 47 pistas têm mapa, com as curvas numeradas quando a posição é segura.
- **Reprodução em 3D**: os dois carros, em uma BMW M4 GT3 com a cor de cada volta, em perseguição, vista de cima ou onboard, por distância ou por tempo, com as linhas coloridas pelos pedais se quiser. É reconstruída da telemetria.
- **Overlay**: diferença ao vivo, próxima curva, pedais em barra e em linha, volante, mini mapa, pneus (temperatura e pressão), combustível (voltas restantes e consumo) e tempos de volta. Cada widget é arrastado, redimensionado e fixado onde você quiser (botão **Configurar overlay**, ou a engrenagem que aparece ao passar o mouse sobre um widget). **Ctrl+Alt+O** mostra e oculta; o atalho pode ser trocado.
- **Comparar com outros pilotos**: no LMU e no AMS2, guarda a volta do rival mais rápido de cada categoria em cada sessão (no LMU: Hypercar, LMP2, LMP2 ELMS, LMP3, GTE, GT3 e Innovative). Voltas também podem ser trocadas em arquivos `.srlap`.
- **Setup Manager**: importa arquivos, pastas e zips, reconhece jogo, carro e pista, e instala na pasta certa com backup.

![Overlay](docs/img/9-overlay.png)

## Limites

- **Setups e voltas de profissionais não vêm no app.** Os catálogos da Hymo e do Track Titan são conteúdo pago deles. O app instala os arquivos que você baixar.
- O overlay não aparece sobre jogos em tela cheia exclusiva: use janela sem bordas.
- O AMS2 não publica os pedais dos rivais; a comparação com eles é só de velocidade e traçado.
- A largura da pista no 3D é aproximada, e o carro é sempre a M4 GT3.
- Os traçados do guia vêm do f1-circuits (MIT) e do OpenStreetMap (© colaboradores do OpenStreetMap, ODbL). Créditos e licenças em [CREDITOS.md](crates/core/data/CREDITOS.md).
- O carro 3D é baseado em ["BMW M4 GT3"](https://sketchfab.com/3d-models/bmw-m4-gt3-cbf6fd3ea47f41b3aad3f385ee0ee853), de toddeppe, simplificado e recolorido, sob [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/) e não sob a MIT do projeto. Detalhes em [CREDITOS.md](crates/app/assets/m4gt3/CREDITOS.md).
- "Terços" são partes iguais da pista, não os setores oficiais.
- Os setups do AMS2 não se identificam: importe-os pelo botão próprio.

O app só lê a memória que os jogos publicam para esse fim. Não injeta código nem escreve no processo do jogo.

## Instalar

Baixe o instalador em [Releases](https://github.com/RafaelFelps/simracing-analysis/releases). Ele instala só para o seu usuário, sem pedir administrador. Ao desinstalar, suas voltas continuam em `%APPDATA%\SimRacingAnalysis`.

O instalador não tem assinatura digital, então o Windows pode avisar que o editor é desconhecido.

## Compilar

Requer [Rust](https://rustup.rs) e o Build Tools do Visual Studio com C++.

```powershell
cargo run --release -p simracing-analysis
```

### Interface nova

`crates/ui` é uma segunda interface para o mesmo núcleo, feita com [Dioxus](https://dioxuslabs.com) e componentes da [rust-ui](https://rust-ui.com) (MIT), com a fonte [Inter](https://rsms.me/inter/) (OFL). Usa o mesmo histórico, a mesma gravação e o overlay do app atual, que precisa estar na mesma pasta. Tem tudo o que o app atual tem; a reprodução em 3D usa a placa de vídeo (WebGL). Com os dois abertos, só um grava e só um atende o atalho.

```powershell
cargo run --release -p simracing-analysis-ui
```

O CSS já vai pronto. Só é preciso gerá-lo de novo, com Node, ao mudar as classes: `npm ci` e `npm run css` em `crates/ui`.

Para gerar o instalador em `dist`, com [Inno Setup 6](https://jrsoftware.org/isdl.php) e Python: `powershell -ExecutionPolicy Bypass -File instalador\gerar.ps1`.

Outros comandos:

```powershell
cargo test --workspace
```

```powershell
cargo run -p sra-core --example diagnostico
```

O diagnóstico mostra o que cada jogo aberto está publicando; é o primeiro passo se algo não for gravado.

## Código

- `crates/core`: leitores (`sims`), gravador, análise, coaching, setups e banco SQLite. Sem interface.
- `crates/app`: interface em egui e o overlay, que é o mesmo executável em outro processo.
- [docs/telemetria.md](docs/telemetria.md): origem e particularidades de cada formato.

As voltas ficam em `%APPDATA%\SimRacingAnalysis`. Licença MIT.
