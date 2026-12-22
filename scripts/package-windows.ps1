# Produce the portable ZIP and smoke-test its extracted executable.
$ErrorActionPreference = 'Stop'
Set-Location (Join-Path $PSScriptRoot '..')
$version = (Get-Content -Raw package.json | ConvertFrom-Json).version
$hostTriple = ((rustc -vV | Select-String '^host: ').Line -split ' ')[1]
if ($hostTriple -ne 'x86_64-pc-windows-msvc') { throw "Unsupported Windows target $hostTriple" }
$package = "pinrefs-$version-$hostTriple"
$stage = Join-Path ([System.IO.Path]::GetTempPath()) "$package-$([guid]::NewGuid())"
$root = Join-Path $stage $package
$archive = Join-Path $PWD "target/$package.zip"
New-Item -ItemType Directory -Path $root -Force | Out-Null
try {
  Copy-Item -Path @('target/release/pinrefs.exe', 'skills', 'docs', 'README.md', 'LICENSE', 'THIRD_PARTY_NOTICES.txt', 'CONTRIBUTING.md', 'SECURITY.md') -Destination $root -Recurse
  Compress-Archive -Path $root -DestinationPath $archive -Force
  Expand-Archive -Path $archive -DestinationPath "$stage/test"
  $exe = "$stage/test/$package/pinrefs.exe"
  if ((Get-FileHash $exe).Hash -ne (Get-FileHash target/release/pinrefs.exe).Hash) {
    throw 'The ZIP contains a different executable.'
  }
  $actual = & $exe --version
  if ($LASTEXITCODE -ne 0 -or $actual -ne "pinrefs $version") { throw 'Version check failed.' }
  Get-FileHash -Algorithm SHA256 $archive
} finally {
  Remove-Item -Recurse -Force $stage
}
