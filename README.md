# SimRacing Analysis

App para Windows e Linux, em Rust, que grava a telemetria dos simuladores, mostra onde você perde tempo e gerencia seus setups. Tudo fica no seu computador: não há conta nem servidor.

Funciona com **Le Mans Ultimate**, **Assetto Corsa EVO**, **Assetto Corsa** e **Automobilista 2**.

![Uma sessão](docs/img/3-sessao.png)

## Funcionalidades

### Análise

- **Voltas ilimitadas**: grava sozinho toda volta completa, com pedais, volante, marcha, posição e pneus.
- **Sessões**: a análise parte da sessão que você escolher, com filtros por jogo, circuito, categoria, carro, tipo e período. Cada uma mostra as voltas, a volta teórica, a regularidade e o mapa com o tempo ganho ou perdido em cada curva.
- **Curva a curva**: gráficos com zoom, o tempo da curva em cada volta e o Timekiller, que aponta a causa da perda e o que fazer.
- **Reprodução em 3D**: a sua volta e a referência lado a lado, em perseguição, de cima ou onboard, no mesmo ponto da pista ou no mesmo instante.
- **Comparação com outros pilotos**: no LMU e no AMS2, guarda a volta do rival mais rápido de cada categoria. Voltas também podem ser trocadas em arquivos `.srlap`.

![Uma curva da sessão](docs/img/4-curva.png)

### Treino

- **Coaching**: transforma as 3 piores curvas em etapas com meta, e as voltas seguintes contam sozinhas.
- **Guia de pista**: dicas curva a curva para estudar antes de correr, com mapa e curvas numeradas na maioria das pistas. Depois da primeira volta limpa, entram também os seus números.

![Guia de pista](docs/img/5-guia.png)

### Overlay

- **Widgets**: diferença ao vivo, próxima curva, pedais em barra e em linha, volante, mini mapa, pneus, combustível e tempos de volta.
- **Do seu jeito**: arraste, redimensione e fixe cada widget onde quiser.
- **Atalho**: **Ctrl+Alt+O** mostra e oculta, e a combinação pode ser trocada.

![Overlay](docs/img/9-overlay.png)

### Setups

- **Importação**: aceita arquivos, pastas e zips, inclusive soltos na janela ou de uma pasta vigiada.
- **Instalação**: reconhece jogo, carro e pista e instala na pasta certa, com backup.

## Instalar

### Windows

Baixe o instalador na página de [Releases](https://github.com/RafaelFelps/simracing-analysis/releases/latest) e abra. Ele instala só para o seu usuário e não pede administrador.

O arquivo não tem assinatura digital, então o Windows pode mostrar um aviso do SmartScreen. Para continuar, clique em **Mais informações** e em **Executar assim mesmo**.

### Linux

Os arquivos ficam na mesma página de [Releases](https://github.com/RafaelFelps/simracing-analysis/releases/latest).

- **Ubuntu 22.04, Mint 21, Debian 12 ou mais novos**: baixe o `.deb` e instale com `sudo apt install ./SimRacing-Analysis-*.deb`.
- **Outras distribuições**: baixe o `.tar.gz`, extraia e rode `./install.sh`. Ele instala só para o seu usuário e avisa se faltar alguma biblioteca. Para remover, `./install.sh --uninstall`.

Os jogos rodam pelo Proton, e o app só os enxerga se eles abrirem junto com a ponte de telemetria. Em **Configurações**, copie a linha do cartão **Jogos no Linux** e cole na Steam, em cada jogo: **Propriedades > Geral > Opções de inicialização**.

No Wayland, o overlay e o atalho usam o XWayland, e o atalho funciona com o jogo em foco.

Desinstalar o app não apaga as suas voltas, no Windows nem no Linux.

## Como usar

1. Abra o app antes de sair para a pista. A gravação começa sozinha.
2. Para o overlay, use o jogo em janela sem bordas e clique em **Ligar overlay**.
3. Depois de dirigir, abra **Sessões** e escolha a que quer analisar.

Alguns jogos precisam de um ajuste:

- **Le Mans Ultimate**: ligue "Enable external plugins" nas configurações.
- **Automobilista 2**: ligue a memória compartilhada "Project CARS 2" nas opções de sistema.
- **Assetto Corsa EVO**: use um circuito. O Free Roam não publica voltas.

O app só lê a memória que os jogos publicam para esse fim. Não injeta código nem escreve no processo do jogo. As voltas ficam em `%APPDATA%\SimRacingAnalysis` no Windows e em `~/.local/share/SimRacingAnalysis` no Linux.

## Compilar

Requer [Rust](https://rustup.rs) e, em cada sistema:

- **Windows**: o Build Tools do Visual Studio com C++. A interface usa o WebView2, que já vem no Windows 11.
- **Linux**: `libwebkit2gtk-4.1-dev`, `libxdo-dev` e `libssl-dev`, com os nomes do Ubuntu.

```sh
cargo run --release -p simracing-analysis
```

```sh
cargo test --workspace
```

O CSS já vai pronto. Só é preciso gerá-lo de novo, com Node, ao mudar as classes: `npm ci` e `npm run css` em `crates/app`.

O código se divide em quatro partes:

- `crates/core`: leitura dos jogos, gravação, análise, coaching, setups e banco SQLite.
- `crates/overlay`: o overlay, em [egui](https://github.com/emilk/egui).
- `crates/app`: a interface, em [Dioxus](https://dioxuslabs.com).
- `crates/bridge`: a ponte que, no Linux, copia a telemetria do Proton para o app.

A origem dos dados de cada jogo está em [docs/telemetria.md](docs/telemetria.md).

Para gerar o instalador, com Python e [Inno Setup 6](https://jrsoftware.org/isinfo.php): `powershell -ExecutionPolicy Bypass -File instalador/gerar.ps1`.

Para gerar os pacotes do Linux, com Python, `gcc-mingw-w64-x86-64` e o alvo `x86_64-pc-windows-gnu` do Rust: `linux/build.sh`. Rode no Ubuntu 22.04, para os pacotes servirem também em sistemas mais antigos.

As versões são publicadas pelo GitHub Actions: mude a versão no `Cargo.toml` e no `Cargo.lock`, descreva-a no `CHANGELOG.md` e leve à `main`. Ele compila, testa e publica os arquivos do Windows e do Linux.

## Créditos

- Carro 3D: ["BMW M4 GT3"](https://sketchfab.com/3d-models/bmw-m4-gt3-cbf6fd3ea47f41b3aad3f385ee0ee853), de toddeppe, simplificado e recolorido, sob [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/) ([detalhes](crates/app/assets/m4gt3/CREDITOS.md)).
- Traçados do guia: [f1-circuits](https://github.com/bacinger/f1-circuits) (MIT) e © colaboradores do [OpenStreetMap](https://www.openstreetmap.org/copyright) (ODbL) ([detalhes](crates/core/data/CREDITOS.md)).
- Interface: componentes da [rust-ui](https://rust-ui.com) (MIT) e fonte [Inter](https://rsms.me/inter/) (OFL).

O código do projeto está sob a licença [MIT](LICENSE).

## Roadmap

- [ ] Guias para as pistas do Automobilista 2 que ainda não têm
