$env:CARGO_HOME="$PSScriptRoot\.dependencies\cargo"
$env:RUSTUP_HOME="$PSScriptRoot\.dependencies\rustup"
$env:Path="$env:CARGO_HOME\bin;$PSScriptRoot\.dependencies\mingw64\bin;$env:RUSTUP_HOME\toolchains\stable-x86_64-pc-windows-gnu\lib\rustlib\x86_64-pc-windows-gnu\bin\self-contained;$env:Path"
cargo @args
exit $LASTEXITCODE



