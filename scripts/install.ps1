# Installs the released «verifactu» for Windows into %USERPROFILE%\.local\bin, after checking it against the release's
# SHA256SUMS. The sums come from the same release: they catch a broken or altered download, not a release that somebody
# else made. It prints the path of the installed program.
#   powershell -ExecutionPolicy Bypass -File scripts\install.ps1
$ErrorActionPreference = 'Stop'
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12

$base = if ($env:VERIFACTU_BASE_URL) { $env:VERIFACTU_BASE_URL } else { 'https://github.com/denya/don-verifactu/releases/latest/download' }
$bin = if ($env:VERIFACTU_BIN_DIR) { $env:VERIFACTU_BIN_DIR } else { Join-Path $env:USERPROFILE '.local\bin' }
$name = 'verifactu-x86_64-pc-windows-msvc.zip'

$dir = Join-Path ([IO.Path]::GetTempPath()) ([Guid]::NewGuid().ToString())
New-Item -ItemType Directory -Path $dir | Out-Null
try {
  Invoke-WebRequest -UseBasicParsing -TimeoutSec 300 -Uri "$base/$name" -OutFile (Join-Path $dir $name)
  Invoke-WebRequest -UseBasicParsing -TimeoutSec 60 -Uri "$base/SHA256SUMS" -OutFile (Join-Path $dir 'SHA256SUMS')
  $wanted = Get-Content (Join-Path $dir 'SHA256SUMS') | ForEach-Object {
    $sum, $file = $_ -split '\s+', 2
    if ($file.TrimStart('*') -eq $name) { $sum }
  }
  $got = (Get-FileHash -Algorithm SHA256 (Join-Path $dir $name)).Hash
  if (-not $wanted -or $got -ne $wanted) { throw "the checksum of $name does not match SHA256SUMS: nothing installed" }
  Expand-Archive -Path (Join-Path $dir $name) -DestinationPath $dir
  New-Item -ItemType Directory -Force -Path $bin | Out-Null
  Move-Item -Force (Join-Path $dir 'verifactu.exe') (Join-Path $bin 'verifactu.exe')
  Write-Output (Join-Path $bin 'verifactu.exe')
} finally {
  Remove-Item -Recurse -Force $dir
}
