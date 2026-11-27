// Regenerate crates/pxui/src/icons.rs from assets/icons/*.png.
//
// cargo run -p fluyer-pxui --release --example gen_icons

#[path = "../gen/icons.rs"]
mod gen;

fn main() {
    gen::run();
}
