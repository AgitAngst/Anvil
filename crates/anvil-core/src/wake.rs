//! Общий сигнал «разбуди окно» для фоновых потоков: без `egui::Context`.

pub type Wake = std::sync::Arc<dyn Fn() + Send + Sync + 'static>;
