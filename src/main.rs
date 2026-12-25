mod app;
mod browser;
mod downloader;
mod model;

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("BROWSEMEgg")
            .with_inner_size([1080.0, 720.0])
            .with_min_inner_size([760.0, 480.0]),
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };

    eframe::run_native(
        "BROWSEMEgg",
        options,
        Box::new(|creation_context| {
            Ok(Box::new(app::BrowserApp::new(creation_context)))
        }),
    )
}
