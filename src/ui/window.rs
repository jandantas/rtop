use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use async_channel::Receiver;
use gtk4::prelude::*;
use gtk4::{Box, Image, Label, Orientation, Stack, ToggleButton};
use libadwaita as adw;
use libadwaita::prelude::*;

use crate::config::AppConfig;
use crate::models::SystemSnapshot;
use crate::telemetry::SamplerController;
use crate::ui::pages::{AppsPage, PerformancePage, ServicesPage, SettingsPage};

const GLOBAL_CSS: &str = "
/* HeaderBar: Brand Pill discreto */
.brand-pill {
    border-radius: 999px;
    padding: 4px 10px;
    background-color: alpha(currentColor, 0.055);
    border: 1px solid alpha(currentColor, 0.09);
}
.app-brand {
    font-weight: 700;
    letter-spacing: 0.02em;
}

/* HeaderBar: Segmented Tab Switcher */
.tab-switcher {
    background-color: alpha(currentColor, 0.06);
    border-radius: 10px;
    padding: 3px;
}
.tab-switcher button.toggle,
.tab-switcher togglebutton {
    border-radius: 7px;
    padding: 4px 11px;
    border: 1px solid transparent;
    background-color: transparent;
    box-shadow: none;
    font-weight: 600;
    transition: background-color 160ms ease-in-out, color 160ms ease-in-out, border-color 160ms ease-in-out;
}
.tab-switcher button.toggle:hover,
.tab-switcher togglebutton:hover {
    background-color: alpha(currentColor, 0.06);
}
.tab-switcher button.toggle:checked,
.tab-switcher togglebutton:checked {
    background-color: alpha(@accent_bg_color, 0.18);
    color: @accent_color;
    border: 1px solid alpha(@accent_bg_color, 0.30);
    font-weight: 700;
}

/* Barra lateral de desempenho no padrão Mission Center */
.sidebar-pane {
    background-color: alpha(currentColor, 0.025);
}
.sidebar-section-title {
    letter-spacing: 0.06em;
    opacity: 0.55;
    font-size: 11px;
    font-weight: 700;
}
.navigation-sidebar {
    padding: 6px 8px;
    background-color: transparent;
}
.navigation-sidebar row {
    border-radius: 10px;
    margin: 2px 0;
    padding: 4px 6px;
    border: 1px solid transparent;
    transition: background-color 180ms ease-in-out, border-color 180ms ease-in-out, box-shadow 180ms ease-in-out;
}
.navigation-sidebar row:hover {
    background-color: alpha(currentColor, 0.05);
}
.navigation-sidebar row:selected {
    background-color: alpha(@accent_bg_color, 0.14);
    border: 1px solid alpha(@accent_bg_color, 0.30);
}
.navigation-sidebar row:selected:hover {
    background-color: alpha(@accent_bg_color, 0.18);
}

/* Cartões de métricas e gráficos */
.metric-card {
    background-color: alpha(currentColor, 0.04);
    border-radius: 12px;
    padding: 12px 16px;
    border: 1px solid alpha(currentColor, 0.09);
    transition: background-color 160ms ease-in-out, border-color 160ms ease-in-out;
}
.metric-card:hover {
    background-color: alpha(currentColor, 0.065);
    border-color: alpha(currentColor, 0.15);
}
.graph-card {
    background-color: alpha(currentColor, 0.03);
    border-radius: 12px;
    padding: 12px 14px;
    border: 1px solid alpha(currentColor, 0.08);
}

/* Tipografia Hero & Badges */
.hero-value {
    font-size: 26px;
    font-weight: 800;
    font-feature-settings: \"tnum\";
}
.badge-pill {
    border-radius: 999px;
    padding: 3px 10px;
    font-size: 11px;
    font-weight: 600;
    background-color: alpha(@accent_bg_color, 0.14);
    color: @accent_color;
}
.badge-pill.success {
    background-color: alpha(@success_color, 0.15);
    color: @success_color;
}
.badge-pill.error {
    background-color: alpha(@error_color, 0.15);
    color: @error_color;
}
.badge-pill.warning {
    background-color: alpha(@warning_color, 0.15);
    color: @warning_color;
}

/* Pontos coloridos de legenda para gráficos e composição de memória */
.legend-dot-blue {
    color: #3584e4;
    font-size: 11px;
}
.legend-dot-light-blue {
    color: #78aeed;
    font-size: 11px;
}
.legend-dot-green {
    color: #2ec27e;
    font-size: 11px;
}
.legend-dot-orange {
    color: #e67e22;
    font-size: 11px;
}
.legend-dot-purple {
    color: #9141ac;
    font-size: 11px;
}
.legend-dot-teal {
    color: #1d999b;
    font-size: 11px;
}
.legend-dot-muted {
    color: alpha(currentColor, 0.35);
    font-size: 11px;
}

/* Tela de Configurações */
.settings-card {
    background-color: alpha(currentColor, 0.03);
    border-radius: 12px;
    border: 1px solid alpha(currentColor, 0.08);
}
.settings-row {
    padding: 14px 16px;
}

/* Tabelas de Processos e Serviços */
.data-table {
    border-radius: 10px;
    border: 1px solid alpha(currentColor, 0.08);
}
.data-table row {
    transition: background-color 120ms ease-in-out;
}
";

pub struct MainWindow {
    window: adw::ApplicationWindow,
}

fn create_tab_button(icon_name: &str, label_text: &str) -> ToggleButton {
    let btn = ToggleButton::new();
    btn.add_css_class("flat");

    let content = Box::new(Orientation::Horizontal, 6);
    content.set_valign(gtk4::Align::Center);

    let icon = Image::from_icon_name(icon_name);
    icon.set_pixel_size(15);

    let label = Label::new(Some(label_text));
    content.append(&icon);
    content.append(&label);

    btn.set_child(Some(&content));
    btn
}

fn connect_tab_button(
    btn: &ToggleButton,
    tab_name: &'static str,
    stack: &Stack,
    config: &Rc<RefCell<AppConfig>>,
) {
    let stack = stack.clone();
    let config = config.clone();
    btn.connect_toggled(move |b| {
        if b.is_active() {
            stack.set_visible_child_name(tab_name);
            config.borrow_mut().update_last_tab(tab_name);
        }
    });
}

impl MainWindow {
    pub fn new(
        app: &adw::Application,
        initial_tab: Option<&str>,
        rx_snapshots: Receiver<SystemSnapshot>,
        sampler: Arc<SamplerController>,
    ) -> Self {
        let config = Rc::new(RefCell::new(AppConfig::load()));

        // Aplicar CSS customizado adaptativo para temas claro e escuro
        let provider = gtk4::CssProvider::new();
        provider.load_from_string(GLOBAL_CSS);
        if let Some(display) = gtk4::gdk::Display::default() {
            gtk4::style_context_add_provider_for_display(
                &display,
                &provider,
                gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
            );
        }

        let window = adw::ApplicationWindow::builder()
            .application(app)
            .title("rtop - Monitor de Sistema")
            .default_width(1100)
            .default_height(740)
            .build();
        window.set_size_request(860, 560);

        let main_box = Box::new(Orientation::Vertical, 0);
        main_box.set_vexpand(true);
        main_box.set_hexpand(true);

        // 1. Libadwaita HeaderBar com marca discreta no início e seletor segmentado no centro
        let header = adw::HeaderBar::new();

        let brand_icon_name = gtk4::gdk::Display::default()
            .map(|d| gtk4::IconTheme::for_display(&d))
            .filter(|theme| theme.has_icon("rtop"))
            .map(|_| "rtop")
            .unwrap_or("utilities-system-monitor-symbolic");

        let brand_pill = Box::new(Orientation::Horizontal, 6);
        brand_pill.add_css_class("brand-pill");
        brand_pill.set_valign(gtk4::Align::Center);

        let brand_icon = Image::from_icon_name(brand_icon_name);
        brand_icon.set_pixel_size(14);

        let brand_label = Label::new(Some("rtop"));
        brand_label.add_css_class("app-brand");
        brand_label.add_css_class("heading");
        brand_label.add_css_class("dim-label");

        brand_pill.append(&brand_icon);
        brand_pill.append(&brand_label);
        header.pack_start(&brand_pill);

        let tabs_box = Box::new(Orientation::Horizontal, 4);
        tabs_box.add_css_class("tab-switcher");
        tabs_box.set_valign(gtk4::Align::Center);

        let btn_perf = create_tab_button("utilities-system-monitor-symbolic", "Desempenho");
        let btn_apps = create_tab_button("application-x-executable-symbolic", "Aplicativos");
        let btn_serv = create_tab_button("system-run-symbolic", "Serviços");
        let btn_sett = create_tab_button("emblem-system-symbolic", "Configurações");

        btn_apps.set_group(Some(&btn_perf));
        btn_serv.set_group(Some(&btn_perf));
        btn_sett.set_group(Some(&btn_perf));

        tabs_box.append(&btn_perf);
        tabs_box.append(&btn_apps);
        tabs_box.append(&btn_serv);
        tabs_box.append(&btn_sett);

        header.set_title_widget(Some(&tabs_box));
        main_box.append(&header);

        // 2. Pilha de Páginas (Stack)
        let stack = Stack::new();
        stack.set_vexpand(true);
        stack.set_hexpand(true);
        stack.set_transition_type(gtk4::StackTransitionType::Crossfade);

        let perf_page = Rc::new(RefCell::new(PerformancePage::new(config.clone())));
        let apps_page = Rc::new(RefCell::new(AppsPage::new()));
        let serv_page = Rc::new(RefCell::new(ServicesPage::new()));
        let sett_page = Rc::new(RefCell::new(SettingsPage::new(config.clone(), sampler)));

        stack.add_named(perf_page.borrow().widget(), Some("performance"));
        stack.add_named(apps_page.borrow().widget(), Some("apps"));
        stack.add_named(serv_page.borrow().widget(), Some("services"));
        stack.add_named(sett_page.borrow().widget(), Some("settings"));

        main_box.append(&stack);
        window.set_content(Some(&main_box));

        // Determinar aba inicial ANTES dos listeners para liberar o borrow
        let tab_to_open = {
            let cfg = config.borrow();
            if let Some(tab) = initial_tab.filter(|t| !t.is_empty()) {
                tab.to_string()
            } else if cfg.remember_last_tab && !cfg.last_tab.is_empty() {
                cfg.last_tab.clone()
            } else {
                "performance".to_string()
            }
        };

        // 3. Conectar Botões de Navegação
        connect_tab_button(&btn_perf, "performance", &stack, &config);
        connect_tab_button(&btn_apps, "apps", &stack, &config);
        connect_tab_button(&btn_serv, "services", &stack, &config);
        connect_tab_button(&btn_sett, "settings", &stack, &config);

        // Ativar aba inicial
        match tab_to_open.as_str() {
            "apps" => btn_apps.set_active(true),
            "services" => btn_serv.set_active(true),
            "settings" => btn_sett.set_active(true),
            _ => btn_perf.set_active(true),
        }

        // 4. Receber snapshots do canal assíncrono na thread principal do GTK
        let p_perf = perf_page;
        let p_apps = apps_page;
        let cfg_listener = config;

        glib::spawn_future_local(async move {
            while let Ok(snapshot) = rx_snapshots.recv().await {
                let show_bits = cfg_listener.borrow().network_in_bits;
                p_perf.borrow_mut().update(&snapshot, show_bits);
                p_apps.borrow().update_processes(&snapshot.processes);
            }
        });

        Self { window }
    }

    pub fn present(&self) {
        self.window.present();
    }
}
