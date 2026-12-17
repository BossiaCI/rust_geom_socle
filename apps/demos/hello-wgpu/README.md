# hello-wgpu: milestone G0 smoke test

A rotating cube with a depth buffer and a reverse-Z perspective camera (rule R8, ADR-019), built from a single code base for desktop, Android and the Web. It checks the whole graphics chain early (PLAN-GLOBAL.md §2.5).

| Platform | Backend | Command (from `apps/`) |
|---|---|---|
| Desktop | Metal / Vulkan / DX12 | `cargo run -p hello-wgpu` |
| Web | WebGPU, WebGL2 fallback | `cd demos/hello-wgpu && trunk serve --release`, then open http://127.0.0.1:8080 (add `?backend=webgl` to force WebGL2) |
| Android | Vulkan, GLES 3 fallback | see below |

## Android

Requirements: Android SDK with an NDK, build-tools and a platform (`ANDROID_HOME`, `ANDROID_NDK_HOME`), `cargo install cargo-ndk`.

```sh
cargo ndk -t arm64-v8a -t armeabi-v7a -o target/jniLibs build -p hello-wgpu --lib --release
../scripts/android-apk.sh demos/hello-wgpu/android/AndroidManifest.xml target/jniLibs target/apk/hello-wgpu.apk
adb install -r target/apk/hello-wgpu.apk
adb shell am start -n io.github.bossiaci.hellowgpu/android.app.NativeActivity
adb logcat -s hello-wgpu
```

No Gradle: `NativeActivity` loads `libhello_wgpu.so` directly, and the script packages it with the SDK tools (`aapt2`, `zipalign`, `apksigner`, debug key).

## Behavior worth knowing

- **Backend order on Android**: Vulkan alone first, then GLES alone. Enabling both in one instance makes EGL fail with `BadAlloc` on the shared native window.
- **Colors are identical on every backend**: an sRGB surface is used when offered; otherwise `plat-render` encodes sRGB in its shaders (GLES and browser canvases often have no sRGB surface).
- **Android lifecycle**: the GPU surface is dropped on `suspended` and recreated on `resumed`.
- The CI builds the APK and the Web bundle (`apps-ci`, artifacts `hello-wgpu-apk` and `hello-wgpu-web`), and checks the offscreen rendering with software Vulkan (lavapipe).
