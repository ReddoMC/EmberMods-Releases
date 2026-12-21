$ErrorActionPreference="Stop"
Push-Location $PSScriptRoot
try {
 $version=(Get-Content Cargo.toml|Select-String '^version\s*=\s*"([^"]+)"').Matches.Groups[1].Value
 if ($version -notmatch '^\d+\.\d+\.\d+$'){throw "Invalid version"}
 $destination="builds/v$version"
 ./cargo.ps1 build --release --locked -j 4
 if($LASTEXITCODE){throw "Compilation failed"}
 $loader=Get-Item .dependencies/cargo/registry/src/*/webview2-com-sys-0.38.2/x64/WebView2Loader.dll |Select-Object -First 1
 Copy-Item -LiteralPath $loader.FullName -Destination target/release/WebView2Loader.dll
 New-Item -ItemType Directory -Force $destination|Out-Null
 Copy-Item target/release/embermods-preview.exe "$destination/EmberMods.exe"
 Copy-Item target/release/WebView2Loader.dll,src/LICENSE-catalog.txt,src/assets/Poppins-LICENSE.txt,README.txt -Destination $destination
 Write-Host "Packaged $destination"
}finally{Pop-Location}

