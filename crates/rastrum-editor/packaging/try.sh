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
    # As the Finder opens a score. `open` keeps the environment out.
    config="$HOME/Library/Application Support/rastrum"
    mkdir -p "$config"
    RASTRUM_EDITOR_CONFIG="$config" settings true light
    open -a Rastrum "$work/minuet.ras"
    sleep 20
    screencapture -x "$shots/opened.png"
    pkill rastrum-editor
    RASTRUM_EDITOR_CONFIG="$config" settings false dark
    open -a Rastrum
    sleep 12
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
    look() {
      "$exe" "${@:2}" 2> "$shots/$1.log" &
      sleep 15
      powershell -NoProfile -Command "Add-Type -AssemblyName System.Windows.Forms,System.Drawing; \$b = [Windows.Forms.Screen]::PrimaryScreen.Bounds; \$i = New-Object Drawing.Bitmap \$b.Width, \$b.Height; [Drawing.Graphics]::FromImage(\$i).CopyFromScreen(0, 0, 0, 0, \$i.Size); \$i.Save('$(cygpath -w "$shots/$1.png")')"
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
