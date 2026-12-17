// SPDX-License-Identifier: AGPL-3.0-only
//! Desktop and Web entry point of the G0 smoke test (see the library documentation).

fn main() {
    #[cfg(target_arch = "wasm32")]
    {
        std::panic::set_hook(Box::new(console_error_panic_hook::hook));
        if console_log::init_with_level(log::Level::Info).is_err() {
            // Logging is best effort in the browser.
        }
    }
    // On Android the entry point is `android_main` in the library; this binary is unused there.
    #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();

    let result = hello_wgpu::event_loop().and_then(hello_wgpu::run);
    if let Err(e) = result {
        log::error!("hello-wgpu stopped: {e}");
        #[cfg(not(target_arch = "wasm32"))]
        std::process::exit(1);
    }
}
