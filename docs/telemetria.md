# Formatos de telemetria

Todos os jogos publicam um bloco de memória compartilhada. Os leitores em `crates/core/src/sims` copiam o bloco, leem campos por offset e devolvem um `Frame` comum.

## No Linux

O bloco existe só dentro do Wine em que o jogo roda. O `simracing-analysis-game`, nas opções de inicialização da Steam, põe a ponte (`crates/bridge`) no lugar do jogo; ela abre o jogo e copia cada bloco para `/dev/shm/simracing-analysis-<uid>`, onde os mesmos leitores o encontram. O contêiner da Steam compartilha essa pasta com o sistema.

Para testar sem um jogo, no Wine: `simracing-analysis-game wine jogo_falso.exe 60`, com o exemplo `jogo_falso` de `crates/bridge`.

## Le Mans Ultimate

- Bloco `LMU_Data`, 324.824 bytes, alinhamento de 4 bytes.
- Fonte: `Support/SharedMemoryInterface` na instalação do jogo. O header proíbe redistribuição, por isso **não está neste repositório**. Os offsets saíram de um programa C++ que o inclui e imprime `offsetof`. Depois de uma atualização do jogo, repita isso.
- `mLapDist` atualiza a cerca de 5 Hz. Entre atualizações, a distância é integrada pela velocidade.
- A trava do jogo exige escrita na memória dele. Em vez dela, a cópia é refeita se o relógio do jogador mudou durante a leitura.

## Assetto Corsa EVO

- Blocos `acevo_pmf_physics` (800 bytes), `acevo_pmf_graphics` e `acevo_pmf_static`.
- Fontes: [guia no Steam](https://steamcommunity.com/sharedfiles/filedetails/?id=3707421508), [live-telemetry-evo](https://github.com/albertowd/live-telemetry-evo/blob/develop/docs/SHARED_MEMORY.md) e [acevo-shared-memory](https://github.com/dSyncro/acevo-shared-memory).

Observado na versão 0.10.2:

- As temperaturas interna, média e externa do pneu (368 a 415) vêm zeradas; `tyreCoreTemperature` funciona.
- `steering_percent` passa de 1; usamos `steer_degrees` (positivo = direita, conferido em Monza).
- Em Free Roam, `npos`, tempo de volta e comprimento da pista ficam em zero.

A troca de volta é detectada pelo cronômetro voltando a zero.

## Assetto Corsa

- Blocos `acpmf_physics`, `acpmf_graphics` e `acpmf_static`. O Competizione usa os mesmos nomes com outro layout; a versão do bloco estático (menor que 1.8) os separa.
- O jogo não publica se a volta é válida. O app anula a volta com 3 ou mais rodas fora, que é a regra padrão.

## Automobilista 2

- Bloco `$pcars2$`, herdado do Project CARS 2, versões 9 a 14. O contador `mSequenceNumber` ímpar indica escrita em andamento.
- Os offsets são calculados da ordem dos campos e conferidos em teste.

## Lateralidade

Os jogos usam sistemas de coordenadas diferentes. O gravador compara o sentido das curvas no traçado com o volante e espelha o eixo z quando preciso, para que direita seja sempre direita no mapa.
