#!/usr/bin/env bash
# Installs the editor made by package.sh, opens a score with it and takes a
# picture of the screen: the check that an installer works. For the
# machines that build them; it changes the system it runs on.
set -euxo pipefail
cd "$(dirname "$0")/../../.."
shots="$PWD/target/screenshots"
mkdir -p "$shots"
work=$(mktemp -d)
cp examples/minuet.ras "$work/"
cp -R examples/suite "$work/"

# The setup window opens the first time only: this is the second.
export RASTRUM_EDITOR_CONFIG="$work/config"
mkdir -p "$RASTRUM_EDITOR_CONFIG"
settings() { echo "{ \"setUp\": $1, \"theme\": \"$2\", \"window\": [1180, 740] }" > "$RASTRUM_EDITOR_CONFIG/editor.json"; }

case "$(uname -s)" in
  Linux)
    sudo apt-get update -q
    sudo apt-get install -y -q ./target/installers/*.deb xvfb imagemagick openbox xdotool
    test -f /usr/lib/rastrum-editor/rastrum-files/docs/index.html
    export ICED_BACKEND=tiny-skia
    look() { xvfb-run -a -s "-screen 0 1280x800x24" bash -c 'openbox & sleep 1; "$@" & sleep 12; import -window root "'"$shots/$1.png"'"; kill %2 2> /dev/null' _ "${@:2}"; }
    settings true light
    look deb rastrum-editor "$work" "$work/minuet.ras"
    settings false dark
    look setup rastrum-editor "$work" "$work/minuet.ras"
    settings true light
    chmod +x target/installers/*.AppImage
    APPIMAGE_EXTRACT_AND_RUN=1 look appimage "$PWD"/target/installers/*.AppImage "$work" "$work/minuet.ras"
    ;;
  Darwin)
    hdiutil attach -nobrowse -mountpoint "$work/dmg" target/installers/*.dmg
    cp -R "$work/dmg/Rastrum.app" /Applications/
    hdiutil detach "$work/dmg"
    codesign --verify --verbose /Applications/Rastrum.app
    test -f /Applications/Rastrum.app/Contents/Resources/rastrum-files/docs/index.html
    /Applications/Rastrum.app/Contents/Resources/rastrum-files/bin/rastrum --version
    # As the Finder opens a score: by a message to the application. The path
    # is for `open`, which takes a while to know a new application by name.
    unset RASTRUM_EDITOR_CONFIG
    config="$HOME/Library/Application Support/rastrum"
    mkdir -p "$config"
    RASTRUM_EDITOR_CONFIG="$config" settings true light
    open -a /Applications/Rastrum.app "$work/minuet.ras"
    sleep 15
    sample rastrum-editor 2 -file "$shots/opened.txt" > /dev/null || true
    screencapture -x "$shots/opened.png"
    sleep 20
    screencapture -x "$shots/later.png"
    pkill rastrum-editor
    sleep 5
    RASTRUM_EDITOR_CONFIG="$config" settings false dark
    open -a /Applications/Rastrum.app "$work/minuet.ras"
    sleep 15
    screencapture -x "$shots/setup.png"
    pkill rastrum-editor
    ;;
  *)
    installer=$(ls target/installers/*-setup.exe)
    MSYS_NO_PATHCONV=1 "$installer" /S
    exe=$(cygpath "$LOCALAPPDATA")/Rastrum/rastrum-editor.exe
    for _ in $(seq 30); do [ -f "$exe" ] && break; sleep 2; done
    test -f "$(dirname "$exe")/rastrum-files/docs/index.html"
    "$(dirname "$exe")/rastrum-files/bin/rastrum.exe" --version
    # The window itself: Windows' own first-run screens may cover it.
    cat > "$work/shot.ps1" <<'PS'
param($out)
Add-Type -ReferencedAssemblies System.Drawing -TypeDefinition @"
using System; using System.Drawing; using System.Runtime.InteropServices;
public static class Shot {
  [StructLayout(LayoutKind.Sequential)] struct Rect { public int L, T, R, B; }
  [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr w, out Rect r);
  [DllImport("user32.dll")] static extern bool PrintWindow(IntPtr w, IntPtr dc, uint flags);
  public static void Save(IntPtr w, string path) {
    Rect r; GetWindowRect(w, out r);
    using (var b = new Bitmap(r.R - r.L, r.B - r.T)) {
      using (var g = Graphics.FromImage(b)) { var dc = g.GetHdc(); PrintWindow(w, dc, 2); g.ReleaseHdc(dc); }
      b.Save(path);
    }
  }
}
"@
$p = Get-Process rastrum-editor | Where-Object MainWindowHandle -ne 0 | Select-Object -First 1
Write-Output "window: $($p.MainWindowTitle)"
[Shot]::Save($p.MainWindowHandle, $out)
PS
    look() {
      "$exe" "${@:2}" 2> "$shots/$1.log" &
      sleep 15
      powershell -NoProfile -ExecutionPolicy Bypass -File "$(cygpath -w "$work/shot.ps1")" "$(cygpath -w "$shots/$1.png")"
      test -f "$shots/$1.png"
      taskkill //F //IM rastrum-editor.exe
    }
    export RASTRUM_EDITOR_CONFIG=$(cygpath -w "$RASTRUM_EDITOR_CONFIG")
    settings true light
    look opened "$(cygpath -w "$work/minuet.ras")"
    settings false dark
    look setup "$(cygpath -w "$work/minuet.ras")"
    ;;
esac
ls -l "$shots"
