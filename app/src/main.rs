mod graph;
mod sim;

fn main() {
    let options = eframe::NativeOptions::default();
    eframe::run_native("Synapse", options, Box::new(|_cc| Ok(Box::new(App)))).unwrap();
}

struct App;

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.label("hello synapse");
        });
    }
}
