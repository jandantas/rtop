use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;
use gtk4::prelude::*;
use gtk4::{
    Box, DropDown, Label, Orientation, ScrolledWindow, Separator, StringList, Switch,
};
use libadwaita as adw;
use crate::config::AppConfig;
use crate::telemetry::SamplerController;
use crate::ui::pages::{cpu_logical_cores_mode, set_cpu_logical_cores_mode};

#[allow(dead_code)]
pub struct SettingsPage {
    container: ScrolledWindow,
    config: Rc<RefCell<AppConfig>>,
}

fn create_settings_row(
    title: &str,
    subtitle: &str,
    control: &impl IsA<gtk4::Widget>,
) -> Box {
    let row = Box::new(Orientation::Horizontal, 16);
    row.add_css_class("settings-row");
    row.set_hexpand(true);

    let text_box = Box::new(Orientation::Vertical, 3);
    text_box.set_hexpand(true);
    text_box.set_valign(gtk4::Align::Center);

    let title_lbl = Label::new(Some(title));
    title_lbl.add_css_class("heading");
    title_lbl.set_halign(gtk4::Align::Start);
    title_lbl.set_wrap(true);

    let sub_lbl = Label::new(Some(subtitle));
    sub_lbl.add_css_class("caption");
    sub_lbl.add_css_class("dim-label");
    sub_lbl.set_halign(gtk4::Align::Start);
    sub_lbl.set_wrap(true);
    sub_lbl.set_wrap_mode(gtk4::pango::WrapMode::WordChar);

    text_box.append(&title_lbl);
    text_box.append(&sub_lbl);

    control.set_valign(gtk4::Align::Center);
    control.set_halign(gtk4::Align::End);

    row.append(&text_box);
    row.append(control);
    row
}

impl SettingsPage {
    pub fn new(config: Rc<RefCell<AppConfig>>, sampler: Arc<SamplerController>) -> Self {
        let container = ScrolledWindow::new();
        container.set_vexpand(true);
        container.set_hexpand(true);
        container.set_hscrollbar_policy(gtk4::PolicyType::Never);
        container.set_vscrollbar_policy(gtk4::PolicyType::Automatic);

        let clamp = adw::Clamp::new();
        clamp.set_maximum_size(640);
        clamp.set_tightening_threshold(480);
        clamp.set_margin_start(20);
        clamp.set_margin_end(20);
        clamp.set_margin_top(24);
        clamp.set_margin_bottom(24);

        let content_box = Box::new(Orientation::Vertical, 16);
        content_box.set_hexpand(true);

        // Cabeçalho da página
        let header_box = Box::new(Orientation::Vertical, 4);
        let title = Label::new(Some("Configurações"));
        title.add_css_class("title-2");
        title.set_halign(gtk4::Align::Start);

        let subtitle = Label::new(Some(
            "Personalize a taxa de amostragem, unidades de rede e comportamento da interface.",
        ));
        subtitle.add_css_class("caption");
        subtitle.add_css_class("dim-label");
        subtitle.set_halign(gtk4::Align::Start);
        subtitle.set_wrap(true);

        header_box.append(&title);
        header_box.append(&subtitle);
        content_box.append(&header_box);

        // Container agrupado em estilo Libadwaita (.card + .settings-card)
        let card = Box::new(Orientation::Vertical, 0);
        card.add_css_class("card");
        card.add_css_class("settings-card");
        card.set_hexpand(true);

        // 1. Velocidade de Atualização
        let speed_options = StringList::new(&[
            "Muito rápida (0.5s)",
            "Normal (1s)",
            "Lenta (2s)",
            "Muito lenta (5s)",
            "Pausada",
        ]);
        let dropdown_speed = DropDown::new(Some(speed_options), None::<gtk4::Expression>);

        let init_idx = match config.borrow().interval_ms {
            500 => 0,
            1000 => 1,
            2000 => 2,
            5000 => 3,
            0 => 4,
            _ => 1,
        };
        dropdown_speed.set_selected(init_idx);

        let cfg_speed = config.clone();
        let samp_speed = sampler;
        dropdown_speed.connect_selected_notify(move |dd| {
            let (ms, paused) = match dd.selected() {
                0 => (500, false),
                1 => (1000, false),
                2 => (2000, false),
                3 => (5000, false),
                4 => (0, true),
                _ => (1000, false),
            };
            samp_speed.set_interval_ms(ms);
            samp_speed.set_paused(paused);
            cfg_speed.borrow_mut().update_interval(ms);
        });

        card.append(&create_settings_row(
            "Velocidade de atualização",
            "Define o intervalo entre coletas de CPU, memória, disco, rede e processos.",
            &dropdown_speed,
        ));
        card.append(&Separator::new(Orientation::Horizontal));

        // 2. Unidades de Rede
        let net_options = StringList::new(&[
            "Bytes por segundo (MB/s, KB/s)",
            "Bits por segundo (Mbps, Kbps)",
        ]);
        let dropdown_net = DropDown::new(Some(net_options), None::<gtk4::Expression>);
        let init_net = config.borrow().network_in_bits;
        dropdown_net.set_selected(if init_net { 1 } else { 0 });

        let cfg_net = config.clone();
        dropdown_net.connect_selected_notify(move |dd| {
            let in_bits = dd.selected() == 1;
            cfg_net.borrow_mut().update_network_units(in_bits);
        });

        card.append(&create_settings_row(
            "Unidades de taxa de rede",
            "Alterna a exibição das velocidades de download e upload entre bytes e bits.",
            &dropdown_net,
        ));
        card.append(&Separator::new(Orientation::Horizontal));

        // 3. Modo de Exibição da CPU
        let cpu_options = StringList::new(&[
            "Utilização geral",
            "Todos os núcleos lógicos",
        ]);
        let dropdown_cpu = DropDown::new(Some(cpu_options), None::<gtk4::Expression>);
        let init_cpu_cores = config.borrow().cpu_logical_cores;
        set_cpu_logical_cores_mode(init_cpu_cores);
        dropdown_cpu.set_selected(if init_cpu_cores { 1 } else { 0 });

        let syncing_cpu = Rc::new(Cell::new(false));
        let syncing_notify = syncing_cpu.clone();
        let cfg_cpu = config.clone();
        dropdown_cpu.connect_selected_notify(move |dd| {
            if syncing_notify.get() {
                return;
            }
            let show_cores = dd.selected() == 1;
            {
                let mut cfg = cfg_cpu.borrow_mut();
                cfg.cpu_logical_cores = show_cores;
                cfg.save();
            }
            set_cpu_logical_cores_mode(show_cores);
        });

        let dd_cpu_sync = dropdown_cpu.clone();
        container.connect_map(move |_| {
            let (_, show_cores) = cpu_logical_cores_mode();
            let target = if show_cores { 1 } else { 0 };
            if dd_cpu_sync.selected() != target {
                syncing_cpu.set(true);
                dd_cpu_sync.set_selected(target);
                syncing_cpu.set(false);
            }
        });

        card.append(&create_settings_row(
            "Modo de exibição da CPU",
            "Exibe o gráfico agregado do processador ou sparklines individuais por núcleo.",
            &dropdown_cpu,
        ));
        card.append(&Separator::new(Orientation::Horizontal));

        // 4. Lembrar Última Aba Aberta
        let switch_remember = Switch::new();
        let init_rem = config.borrow().remember_last_tab;
        switch_remember.set_active(init_rem);

        let cfg_rem = config.clone();
        switch_remember.connect_active_notify(move |sw| {
            cfg_rem.borrow_mut().update_remember_last_tab(sw.is_active());
        });

        card.append(&create_settings_row(
            "Lembrar última aba aberta",
            "Restaura automaticamente a última aba acessada ao iniciar sem argumentos de CLI.",
            &switch_remember,
        ));

        content_box.append(&card);
        clamp.set_child(Some(&content_box));
        container.set_child(Some(&clamp));

        Self { container, config }
    }

    pub fn widget(&self) -> &ScrolledWindow {
        &self.container
    }
}
