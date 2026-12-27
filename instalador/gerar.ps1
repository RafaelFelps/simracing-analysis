# Compila o app e gera o instalador em dist\. Requer Rust, Python e Inno Setup 6.
$ErrorActionPreference = 'Stop'
Set-Location (Split-Path $PSScriptRoot)
$iscc = @("$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe", "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe", $env:ISCC) |
    Where-Object { $_ -and (Test-Path $_) } | Select-Object -First 1
if (-not $iscc) { throw 'Inno Setup 6 não encontrado: https://jrsoftware.org/isdl.php' }
$versao = (Select-String -Path Cargo.toml -Pattern '^version = "(.+)"').Matches[0].Groups[1].Value
cargo build --release --locked -p simracing-analysis
if ($LASTEXITCODE) { throw 'A compilação falhou' }
$alvo = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { "$PWD\target" }
$origem = [IO.Path]::GetFullPath("$alvo\release")
$licencas = "$origem\licencas.txt"
python -I instalador\licencas.py $licencas
if ($LASTEXITCODE) { throw 'Falha ao juntar as licenças' }
& $iscc /Qp "/DVersao=$versao" "/DOrigem=$origem" "/DLicencas=$licencas" instalador\simracing-analysis.iss
if ($LASTEXITCODE) { throw 'O Inno Setup falhou' }
$saida = "dist\SimRacing-Analysis-$versao-instalador.exe"
(Get-FileHash $saida -Algorithm SHA256).Hash.ToLower() + "  $(Split-Path $saida -Leaf)"
