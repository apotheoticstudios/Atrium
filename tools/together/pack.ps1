# pack.ps1 <atrium.exe> <folder with the four programs> <folder with both DLLs> <new folder>
# Puts Atrium and its tools together, with the licences and where the source is.
param($Atrium, $Programs, $Engines, $To)
$ErrorActionPreference = 'Stop'
$root = "$PSScriptRoot/../.."
mkdir "$To/licences" | Out-Null
cp $Atrium "$To/atrium.exe"
foreach ($tool in 'outfits', 'clothing', 'looks', 'settings') { cp "$Programs/atrium-$tool.exe" $To }
foreach ($name in 'AtriumLooks', 'AtriumSettings') {
  $engine = "$root/tools/$($name.Substring(6).ToLower())/engine"
  cp "$Engines/$name.dll" $To
  cp "$engine/LICENSE" "$To/licences/$name.txt"
  cp "$engine/EXCEPTIONS.md" "$To/licences/$name exceptions.md"
  cp "$engine/README.md" "$To/licences/$name.md"
}
cp "$root/tools/looks/engine/licenses/*" "$To/licences"
cp "$root/LICENSE" "$To/licences/Atrium.txt"
$source = "https://github.com/apotheoticstudios/Atrium/tree/$(git -C $root rev-parse HEAD)"
(cat "$PSScriptRoot/README.txt") + $source | Set-Content "$To/README.txt"
ls -r $To | % FullName
