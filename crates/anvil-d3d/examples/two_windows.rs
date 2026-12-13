// Два окна подряд в одном процессе: проверка повторного использования цикла winit.
// Первое окно — через `run`, второе — через `run_with_options`: оба API идут через
// один внутренний запуск с переиспользуемым `EventLoop`, второй цикл не создаётся.
// `cargo run -p anvil-d3d --example two_windows`. Каждое окно само закрывается
// после трёх показанных кадров, без человека.

#[cfg(windows)]
fn main() -> Result<(), String> {
    struct Auto {
        ctx: egui::Context,
        frames: u32,
    }

    impl anvil_d3d::Content for Auto {
        fn ui(&mut self, ui: &mut egui::Ui) {
            egui::CentralPanel::default().show(ui, |ui| {
                ui.label("smoke");
            });
        }

        fn after_present(&mut self) {
            self.frames += 1;
            if self.frames >= 3 {
                self.ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            } else {
                self.ctx.request_repaint();
            }
        }
    }

    let config = anvil_d3d::Config { title: "one".into(), size: [320.0, 160.0], ..Default::default() };
    anvil_d3d::run(
        config,
        Box::new(|ctx, _hwnd| Ok(Box::new(Auto { ctx: ctx.clone(), frames: 0 }) as Box<dyn anvil_d3d::Content>)),
    )?;
    println!("window one closed");

    let config = anvil_d3d::Config { title: "two".into(), size: [320.0, 160.0], ..Default::default() };
    let options = anvil_d3d::WindowOptions { min_size: Some([320.0, 160.0]), centered: true, ..Default::default() };
    anvil_d3d::run_with_options(
        config,
        options,
        Box::new(|ctx, _handle| Ok(Box::new(Auto { ctx: ctx.clone(), frames: 0 }) as Box<dyn anvil_d3d::Content>)),
    )?;
    println!("window two closed");

    println!("smoke ok");
    Ok(())
}

#[cfg(not(windows))]
fn main() {
    eprintln!("anvil-d3d: only Windows");
}
