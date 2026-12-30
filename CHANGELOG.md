# Novidades

## 0.2.0

- Primeira versão para Linux, com gravação das voltas dos jogos que rodam no Proton: Le Mans Ultimate, Assetto Corsa EVO, Assetto Corsa e Automobilista 2.
- Análise, reprodução em 3D, coaching, guia de pista, overlay e setups, como no Windows.
- No Windows, nada muda em relação à 0.1.1.

**Windows:** baixe o arquivo `setup.exe` e abra. Se já tiver o app, feche-o antes; as voltas e configurações continuam as mesmas. Se o Windows mostrar um aviso, clique em **Mais informações** e em **Executar assim mesmo**.

**Linux:**

- Ubuntu 22.04, Mint 21, Debian 12 ou mais novos: baixe o `.deb` e rode `sudo apt install ./SimRacing-Analysis-0.2.0-linux-x86_64.deb`.
- Outras distribuições: baixe o `.tar.gz`, extraia e rode `./install.sh`.
- Para gravar as voltas, copie a linha do cartão **Jogos no Linux**, em **Configurações**, e cole na Steam, em cada jogo: **Propriedades > Geral > Opções de inicialização**. Sem isso, o app não enxerga o jogo.
- Ainda não testado: a leitura foi conferida no Wine com jogos simulados, e não com um jogo real no Proton. O overlay foi testado no X11; no Wayland, ele usa o XWayland.
