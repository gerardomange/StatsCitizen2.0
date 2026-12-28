# Downloads the protoc version the Star Citizen SDK needs into tools/protoc.
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$dir = Join-Path $PSScriptRoot 'protoc'
$zip = Join-Path ([IO.Path]::GetTempPath()) "protoc-29.3-$PID.zip"
Invoke-WebRequest -UseBasicParsing 'https://github.com/protocolbuffers/protobuf/releases/download/v29.3/protoc-29.3-win64.zip' -OutFile $zip
Expand-Archive $zip $dir -Force
Remove-Item $zip
$hash = (Get-FileHash "$dir\bin\protoc.exe" -Algorithm SHA256).Hash
if ($hash -ne 'DAEA6BFD3D3304665835C694CEEAB304E4E0C3EE52D653428FDCDE3B6E4D19E1') {
    Remove-Item "$dir\bin\protoc.exe"
    throw "protoc.exe does not match the expected hash"
}
& "$dir\bin\protoc.exe" --version
