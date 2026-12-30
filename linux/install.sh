#!/bin/sh
# Instala o SimRacing Analysis só para o seu usuário. Para atualizar, rode o da versão nova.
#   ./install.sh              instala
#   ./install.sh --uninstall  remove o app e mantém as suas voltas
set -eu
here=$(dirname "$(readlink -f "$0")")
data=${XDG_DATA_HOME:-$HOME/.local/share}
app=$HOME/.local/opt/simracing-analysis
bin=$HOME/.local/bin
menu=$data/applications/simracing-analysis.desktop
icon=$data/icons/hicolor/256x256/apps/simracing-analysis.png

if [ "${1:-}" = "--uninstall" ]; then
    for f in simracing-analysis simracing-analysis-game bridge.exe libxdo.so.3 LICENSES.txt; do rm -f "$app/$f"; done
    rmdir "$app" 2>/dev/null || true
    rm -f "$bin/simracing-analysis" "$bin/simracing-analysis-game" "$menu" "$icon"
    rm -f "$data/simracing-analysis/bridge.exe"
    echo "Removido. As suas voltas continuam em $data/SimRacingAnalysis."
    echo "Tire também a linha do simracing-analysis-game das opções de inicialização dos jogos na Steam."
    exit 0
fi

missing=$(ldd "$here/simracing-analysis" | awk '/not found/ { print $1 }' | sort -u)
# O overlay só procura estas na hora de abrir.
known=$(PATH=$PATH:/usr/sbin:/sbin ldconfig -p 2>/dev/null || true)
if [ -n "$known" ]; then
    for l in libxkbcommon-x11.so.0 libX11-xcb.so.1 libXcursor.so.1 libXi.so.6 libEGL.so.1; do
        case $known in *"$l"*) ;; *) missing="$missing $l" ;; esac
    done
fi
if [ -n "$missing" ]; then
    echo "Faltam bibliotecas no sistema:" $missing
    echo "Instale os pacotes e rode de novo:"
    echo "  Arch, CachyOS, Manjaro:  sudo pacman -S webkit2gtk-4.1 libxkbcommon-x11 libxcursor libxi"
    echo "  Fedora, Nobara:          sudo dnf install webkit2gtk4.1 libxkbcommon-x11 libXcursor libXi"
    echo "  openSUSE:                sudo zypper install libwebkit2gtk-4_1-0 libxkbcommon-x11-0 libXcursor1 libXi6"
    echo "  Ubuntu, Mint, Debian:    use o pacote .deb"
    exit 1
fi

mkdir -p "$app" "$bin" "$(dirname "$menu")" "$(dirname "$icon")"
for f in simracing-analysis simracing-analysis-game bridge.exe libxdo.so.3 LICENSES.txt; do
    # Copiar e trocar, porque o app pode estar aberto.
    cp "$here/$f" "$app/$f.new"
    mv -f "$app/$f.new" "$app/$f"
done
ln -sf "$app/simracing-analysis" "$app/simracing-analysis-game" "$bin/"
cp "$here/simracing-analysis.png" "$icon"
sed "s|^Exec=.*|Exec=\"$app/simracing-analysis\"|" "$here/simracing-analysis.desktop" > "$menu"
echo "Instalado. Abra o SimRacing Analysis pelo menu de aplicativos."
echo "Para gravar as voltas, siga o cartão \"Jogos no Linux\" em Configurações."
