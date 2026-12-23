#!/bin/zsh
cd "${0:A:h}" || exit 1
for mode in debug release; do
  bundle="$PWD/target/$mode/bundle/macos/Atrium.app"
  if [[ -d "$bundle" ]]; then
    exec /usr/bin/open "$bundle"
  fi
done
echo 'Build Atrium first with npm run tauri -- build --debug --bundles app --ci.' >&2
exit 1
