"""Junta as licenças das bibliotecas usadas: `python instalador/licencas.py saida.txt [alvo]`."""
import json, pathlib, subprocess, sys

alvo = sys.argv[2] if len(sys.argv) > 2 else "x86_64-pc-windows-msvc"
cmd = ["cargo", "metadata", "--format-version", "1", "--locked", "--filter-platform", alvo]
meta = json.loads(subprocess.run(cmd, capture_output=True, check=True).stdout)
usados = {n["id"] for n in meta["resolve"]["nodes"]}
textos, indice, sem, semtexto = {}, [], [], []
for p in sorted(meta["packages"], key=lambda p: p["name"]):
    if p["id"] not in usados or p["source"] is None:
        continue
    nome = f"{p['name']} {p['version']}"
    indice.append(f"{nome}: {p['license'] or p['license_file']} ({p['repository'] or 'crates.io'})")
    pasta = pathlib.Path(p["manifest_path"]).parent
    achou = [a for a in pasta.rglob("*") if a.is_file() and a.suffix.lower() in ("", ".txt", ".md")
             and any(t in a.name.upper() for t in ("LICENSE", "LICENCE", "COPYING", "NOTICE", "OFL", "UFL", "UNLICENSE"))]
    if not achou:
        sem.append(nome)
        autores = ", ".join(p["authors"]) or f"os autores de {p['name']}"
        semtexto.append(f"{nome} ({p['license'] or p['license_file']}): {autores}")
    for a in achou:
        textos.setdefault(a.read_text("utf-8", "replace").strip(), []).append(nome)
linha = "\n" + "=" * 78 + "\n"
partes = ["Bibliotecas usadas pelo SimRacing Analysis e suas licenças.\n\n" + "\n".join(indice)]
partes += [", ".join(sorted(set(n))) + "\n\n" + t for t, n in textos.items()]
if semtexto:
    # O pacote não traz o arquivo de licença: vai o texto padrão, com os autores declarados.
    mit = (pathlib.Path(__file__).parent.parent / "LICENSE").read_text("utf-8").split("Permission is", 1)[1]
    partes.append("Bibliotecas sem arquivo de licença no pacote, com os autores que elas declaram. As que "
                  "permitem a licença MIT são usadas sob ela:\n\n" + "\n".join(semtexto) + "\n\nMIT License\n\nPermission is" + mit)
pathlib.Path(sys.argv[1]).write_text(linha.join(partes) + "\n", "utf-8")
print(len(indice), "bibliotecas;", len(textos), "textos; sem arquivo de licença:", ", ".join(sem) or "nenhuma")
