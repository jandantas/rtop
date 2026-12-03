mod cli;
mod config;
mod models;
mod services;
mod telemetry;
mod ui;

use std::sync::Arc;
use clap::Parser;
use libadwaita as adw;
use libadwaita::prelude::*;

use cli::CliArgs;
use config::AppConfig;
use models::SystemSnapshot;
use telemetry::Sampler;
use ui::MainWindow;

fn main() {
    let args = CliArgs::parse();
    let config = AppConfig::load();

    // Determina o intervalo inicial (CLI tem prioridade sobre config)
    let initial_interval = args.interval.unwrap_or(config.interval_ms).max(200);

    // Canal assíncrono limitado entre a thread coletora e a UI
    let (tx_snapshots, rx_snapshots) = async_channel::bounded::<SystemSnapshot>(2);

    // Inicia a thread de telemetria em segundo plano
    let sampler_controller = Arc::new(Sampler::start(initial_interval, tx_snapshots));

    // Inicialização da aplicação Libadwaita
    let app = adw::Application::builder()
        .application_id("io.github.rtop.Rtop")
        .build();

    let tab_arg = args.tab.clone();
    let rx_clone = rx_snapshots.clone();
    let sampler_clone = sampler_controller.clone();
    let initial_config = std::cell::RefCell::new(Some(config));

    app.connect_activate(move |application| {
        if let Some(win) = application.active_window() {
            win.present();
            return;
        }
        let cfg = initial_config.borrow_mut().take().unwrap_or_else(AppConfig::load);
        let win = MainWindow::new(
            application,
            cfg,
            tab_arg.as_deref(),
            rx_clone.clone(),
            sampler_clone.clone(),
        );
        win.present();
    });

    app.run();
}
