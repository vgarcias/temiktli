#!/usr/bin/env bash
# Genera el AppImage con cargo-packager (deja el archivo en dist/packager).
# Uso, desde la raíz del repositorio y con el binario ya compilado: scripts/appimage.sh
#
# cargo-packager 0.11.8 descarga AppRun con modo 0764, y el appimagetool que trae hoy
# linuxdeploy-plugin-appimage («continuous») rechaza un AppRun que otros usuarios no pueden
# ejecutar. Si AppRun ya está en su caché no lo vuelve a descargar: lo dejamos allí con 0755.
set -euo pipefail

tools="$HOME/.cache/.cargo-packager/AppImage"
mkdir -p "$tools"
curl -fsSL --retry 3 -o "$tools/AppRun-x86_64" \
  https://github.com/tauri-apps/binary-releases/releases/download/apprun-old/AppRun-x86_64
chmod 0755 "$tools/AppRun-x86_64"

export APPIMAGE_EXTRACT_AND_RUN=1
(cd crates/temiktli-shell && cargo packager --release --formats appimage)
