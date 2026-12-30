#!/bin/sh
# Mostra a seção de uma versão no CHANGELOG.md; falha se ela não existir ou estiver vazia.
set -eu
cd "$(dirname "$0")/../.."
awk -v title="## $1" '
    /^## / { on = ($0 == title); next }
    on && (started || NF) { started = 1; print }
    END { if (!started) exit 1 }
' CHANGELOG.md || { echo "Falta a seção \"## $1\" no CHANGELOG.md" >&2; exit 1; }
