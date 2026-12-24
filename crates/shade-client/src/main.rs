//! The native client: `cargo run -p shade-client --release`.

fn main() {
    #[cfg(not(target_arch = "wasm32"))]
    shade_client::run();
}
