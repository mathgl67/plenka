//! escil-gui: the film interface. For now, the light table of a roll
//! already scanned: its frames rendered with the roll's settings, which
//! are edited here, saved in the roll's `escil.toml` and exported as
//! positives the way `escil convert` makes them.

mod app;
mod rects;
mod scan;
#[cfg(test)]
mod testroll;
mod work;

fn main() -> eframe::Result {
    let dir = std::env::args_os().nth(1).map(std::path::PathBuf::from);
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default().with_inner_size([1400.0, 900.0]).with_title("escil"),
        ..Default::default()
    };
    eframe::run_native("escil", options, Box::new(|cc| Ok(Box::new(app::App::new(cc, dir)))))
}
