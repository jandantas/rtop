use clap::Parser;

#[derive(Parser, Debug)]
#[command(
    name = "rtop",
    author = "rtop developers",
    version,
    about = "Monitor de sistema e gerenciador de tarefas 100% em Rust inspirado no Mission Center"
)]
pub struct CliArgs {
    /// Aba inicial para abrir (performance, apps, services, settings)
    #[arg(short, long)]
    pub tab: Option<String>,

    /// Intervalo de amostragem em milissegundos (ex: 500, 1000, 2000)
    #[arg(short, long)]
    pub interval: Option<u64>,
}
