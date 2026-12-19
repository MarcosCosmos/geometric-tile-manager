pub mod playground;

use playground::Playground;
fn main() {
    let native_options = eframe::NativeOptions::default();
    eframe::run_native(
        "My egui App",
        native_options,
        Box::new(|_cc| Ok(Box::new(Playground::new()))),
    )
    .unwrap();
}
