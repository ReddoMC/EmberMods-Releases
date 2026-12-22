param([Parameter(Mandatory=$true)][string]$Source)
$ErrorActionPreference='Stop'
$manifest=Get-Content legacy-builds.json -Raw | ConvertFrom-Json
foreach ($release in $manifest.PSObject.Properties) {
 $tag=$release.Name
 if ($tag -notmatch '^v0\.[1-5]\.0$') { throw 'Unexpected legacy tag' }
 $version=$tag.Substring(1)
 $inputFolder=Join-Path $Source $tag
 foreach ($file in $release.Value.PSObject.Properties) {
  $path=Join-Path $inputFolder $file.Name
  if ((Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash.ToLowerInvariant() -ne $file.Value) { throw "Original legacy file changed: $tag/$($file.Name)" }
 }
 $out=Join-Path (Get-Location) "builds/$tag"
 New-Item -ItemType Directory -Force $out | Out-Null
 $portable=Join-Path $out "EmberMods-$tag-Windows-x64.zip"
 $originalZip=Join-Path $inputFolder "EmberMods-$tag-Windows-x64.zip"
 if (Test-Path $originalZip) { Copy-Item $originalZip $portable } else {
  $files=Get-ChildItem $inputFolder -File | Where-Object Extension -NE '.msi'
  Compress-Archive -LiteralPath $files.FullName -DestinationPath $portable
 }
 $uploads=@($portable)
 $originalMsi=Join-Path $inputFolder "EmberMods-Setup-$version-x64.msi"
 if (Test-Path $originalMsi) { $msi=Join-Path $out (Split-Path $originalMsi -Leaf);Copy-Item $originalMsi $msi;$uploads+=@($msi) }
 $sums=Join-Path $out 'SHA256SUMS.txt'
 $uploads | ForEach-Object { ((Get-FileHash $_ -Algorithm SHA256).Hash.ToLowerInvariant()+'  '+(Split-Path $_ -Leaf)) } | Set-Content $sums -Encoding ascii
 $notes=Join-Path $out 'notes.md'
 @"
Legacy Ember Mods $version, archived from the original project files. Application executables are unchanged. The portable ZIP includes the original application and its supporting files. Version 0.5.0 also includes its original MSI installer.

The developer version chooser in current EmberMods downloads and opens this portable legacy app separately with its own local data. It does not uninstall or replace your current app, which stays open. These five legacy versions (0.1.0–0.5.0) do not have the modern updater and are labelled [LEGACY].

This archival release is not promoted to latest and does not trigger stable update notifications. Checksums are included.
"@ | Set-Content $notes -Encoding utf8
 gh release view $tag --json isDraft --jq .isDraft 2>$null | Out-Null
 if ($LASTEXITCODE -eq 0) { throw "Release $tag already exists; refusing to overwrite" }
 gh release create $tag --draft --title "Ember Mods $version [LEGACY]" --target $env:LEGACY_SOURCE_SHA --notes-file $notes
 if ($LASTEXITCODE) { throw "Cannot create $tag" }
 gh release upload $tag @uploads $sums
 if ($LASTEXITCODE) { throw "Cannot upload $tag" }
 $assets=gh release view $tag --json assets --jq '.assets[].name'
 if ($LASTEXITCODE -or $assets.Count -lt ($uploads.Count+1)) { throw "Incomplete upload for $tag" }
 gh release edit $tag --draft=false --latest=false
 if ($LASTEXITCODE) { throw "Cannot publish $tag" }
}
