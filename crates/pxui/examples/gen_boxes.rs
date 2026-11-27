// Regenerate crates/pxui/src/boxes.rs from assets/box/*.png.
//
// cargo run -p fluyer-pxui --release --example gen_boxes

#[path = "../gen/boxes.rs"]
mod gen;

fn main() {
    gen::run();
}
