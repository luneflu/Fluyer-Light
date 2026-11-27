// cargo run -p fluyer-audio --example probe -- <file>...
fn main() {
    assert!(fluyer_audio::init(), "device init failed");
    for p in std::env::args().skip(1) {
        let ok = fluyer_audio::play(&p);
        let (pos, len) = fluyer_audio::progress();
        println!("{ok:5} len={len:8.2}s pos={pos:6.2}s {p}");
        std::thread::sleep(std::time::Duration::from_millis(300));
        let (pos2, _) = fluyer_audio::progress();
        println!("      advanced to {pos2:6.3}s playing={}", fluyer_audio::is_playing());
        fluyer_audio::seek(len / 2.0);
        std::thread::sleep(std::time::Duration::from_millis(150));
        println!("      after seek {:6.3}s", fluyer_audio::progress().0);
    }
    fluyer_audio::quit();
}
