#!/usr/bin/env bash
# SPDX-License-Identifier: MIT OR Apache-2.0
#
# Packages native libraries built by `cargo ndk` into a signed debug APK, using the Android
# SDK build tools directly (aapt2, zipalign, apksigner): no Gradle needed for pure-native apps.
#
# Usage:
#   scripts/android-apk.sh <AndroidManifest.xml> <jniLibs dir> <output.apk>
#
# Environment:
#   ANDROID_HOME          Android SDK (default: ~/Library/Android/sdk, then /usr/local/lib/android/sdk)
#   ANDROID_BUILD_TOOLS   build-tools version (default: newest installed)
#   ANDROID_PLATFORM      platform providing android.jar, e.g. android-35 (default: newest installed)
#   MIN_SDK               minimum Android API level (default: 29, Android 10, rule R7)
#   JAVA_HOME             JDK for apksigner/keytool (default: Android Studio's bundled JBR on macOS)
set -euo pipefail

if [[ $# -ne 3 ]]; then
  echo "usage: $0 <AndroidManifest.xml> <jniLibs dir> <output.apk>" >&2
  exit 2
fi
manifest=$1
libs=$2
out=$3

sdk=${ANDROID_HOME:-}
for candidate in "$sdk" "$HOME/Library/Android/sdk" /usr/local/lib/android/sdk; do
  if [[ -n "$candidate" && -d "$candidate/build-tools" ]]; then sdk=$candidate; break; fi
done
[[ -d "$sdk/build-tools" ]] || { echo "Android SDK not found (set ANDROID_HOME)" >&2; exit 1; }

newest() { ls -1 "$1" | sort -V | tail -n 1; }
tools="$sdk/build-tools/${ANDROID_BUILD_TOOLS:-$(newest "$sdk/build-tools")}"
platform=${ANDROID_PLATFORM:-$(newest "$sdk/platforms")}
android_jar="$sdk/platforms/$platform/android.jar"
target_sdk=${platform#android-}
target_sdk=${target_sdk%%.*}
min_sdk=${MIN_SDK:-29}

if ! java -version >/dev/null 2>&1; then
  jbr="/Applications/Android Studio.app/Contents/jbr/Contents/Home"
  if [[ -z "${JAVA_HOME:-}" && -d "$jbr" ]]; then export JAVA_HOME=$jbr; fi
  [[ -n "${JAVA_HOME:-}" ]] && export PATH="$JAVA_HOME/bin:$PATH"
fi

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

echo "build-tools: $(basename "$tools"), platform: $platform (target SDK $target_sdk, min SDK $min_sdk)"
"$tools/aapt2" link -o "$work/base.apk" --manifest "$manifest" -I "$android_jar" \
  --min-sdk-version "$min_sdk" --target-sdk-version "$target_sdk"

mkdir -p "$work/stage/lib"
cp -R "$libs"/. "$work/stage/lib/"
(cd "$work/stage" && zip -qr "$work/base.apk" lib)

"$tools/zipalign" -P 16 -f 4 "$work/base.apk" "$work/aligned.apk"

keystore=${ANDROID_DEBUG_KEYSTORE:-$HOME/.android/debug.keystore}
if [[ ! -f "$keystore" ]]; then
  mkdir -p "$(dirname "$keystore")"
  keytool -genkeypair -keystore "$keystore" -storepass android -keypass android \
    -alias androiddebugkey -keyalg RSA -keysize 2048 -validity 10000 \
    -dname "CN=Android Debug,O=Android,C=US" >/dev/null
fi
mkdir -p "$(dirname "$out")"
"$tools/apksigner" sign --ks "$keystore" --ks-pass pass:android --key-pass pass:android \
  --out "$out" "$work/aligned.apk"
"$tools/apksigner" verify "$out"
echo "APK: $out ($(du -h "$out" | cut -f1))"
