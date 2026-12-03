pub mod cpu_view;
pub mod disk_view;
pub mod gpu_view;
pub mod memory_view;
pub mod network_view;

use std::cell::RefCell;
use std::rc::Rc;
use gtk4::prelude::*;
use gtk4::{Box, Grid, Image, Label, ListBox, ListBoxRow, Orientation, ScrolledWindow, Separator, Stack};
use crate::config::AppConfig;
use crate::models::SystemSnapshot;
use crate::ui::pages::set_label_if_changed;
use crate::ui::utils::{format_bytes, format_rate_bits, format_rate_bytes};
use crate::ui::widgets::{ColorRgb, Sparkline};

use cpu_view::CpuView;
use disk_view::DiskView;
use gpu_view::GpuView;
use memory_view::MemoryView;
use network_view::NetworkView;

pub(super) fn add_metric_card(grid: &Grid, col: i32, row: i32, title: &str, lbl: &Label) {
    let card = Box::new(Orientation::Vertical, 4);
    card.add_css_class("metric-card");
    card.set_hexpand(true);

    let t = Label::new(Some(title));
    t.add_css_class("caption");
    t.add_css_class("dim-label");
    t.set_halign(gtk4::Align::Start);
    t.set_ellipsize(gtk4::pango::EllipsizeMode::End);

    lbl.add_css_class("heading");
    lbl.add_css_class("numeric");
    lbl.set_halign(gtk4::Align::Start);
    lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);

    card.append(&t);
    card.append(lbl);
    grid.attach(&card, col, row, 1, 1);
}

#[inline]
pub(super) fn sanitize_percent(val: f64) -> f64 {
    if val.is_finite() {
        val.clamp(0.0, 100.0)
    } else {
        0.0
    }
}

pub struct PerformancePage {
    container: Box,
    sidebar_list: ListBox,
    content_stack: Stack,
    page_names: Rc<RefCell<Vec<String>>>,
    initialized: bool,
    device_signature: (Vec<String>, Vec<String>, Vec<String>),

    // Views
    cpu_view: CpuView,
    memory_view: MemoryView,
    disk_views: Vec<DiskView>,
    network_views: Vec<NetworkView>,
    gpu_views: Vec<GpuView>,

    // Sparklines e labels da Sidebar
    cpu_sparkline: Sparkline,
    cpu_sidebar_lbl: Label,

    mem_sparkline: Sparkline,
    mem_sidebar_lbl: Label,

    disk_sidebar_items: Vec<(Sparkline, Label)>,
    net_sidebar_items: Vec<(Sparkline, Label)>,
    gpu_sidebar_items: Vec<(Sparkline, Label)>,
}

impl PerformancePage {
    pub fn new(config: Rc<RefCell<AppConfig>>) -> Self {
        let container = Box::new(Orientation::Horizontal, 0);
        container.set_hexpand(true);
        container.set_vexpand(true);

        // Barra Lateral de Dispositivos (Sidebar)
        let sidebar_box = Box::new(Orientation::Vertical, 0);
        sidebar_box.set_width_request(290);
        sidebar_box.set_hexpand(false);
        sidebar_box.set_vexpand(true);
        sidebar_box.add_css_class("sidebar-pane");

        let sidebar_header = Label::new(Some("RECURSOS"));
        sidebar_header.add_css_class("caption-heading");
        sidebar_header.add_css_class("dim-label");
        sidebar_header.add_css_class("sidebar-section-title");
        sidebar_header.set_halign(gtk4::Align::Start);
        sidebar_header.set_margin_start(16);
        sidebar_header.set_margin_end(12);
        sidebar_header.set_margin_top(14);
        sidebar_header.set_margin_bottom(4);
        sidebar_box.append(&sidebar_header);

        let sidebar_list = ListBox::new();
        sidebar_list.add_css_class("navigation-sidebar");
        sidebar_list.set_selection_mode(gtk4::SelectionMode::Single);
        sidebar_list.set_vexpand(true);
        sidebar_list.set_hexpand(true);

        let sidebar_scroll = ScrolledWindow::new();
        sidebar_scroll.set_hscrollbar_policy(gtk4::PolicyType::Never);
        sidebar_scroll.set_vscrollbar_policy(gtk4::PolicyType::Automatic);
        sidebar_scroll.set_vexpand(true);
        sidebar_scroll.set_hexpand(true);
        sidebar_scroll.set_min_content_width(280);
        sidebar_scroll.set_min_content_height(400);
        sidebar_scroll.set_child(Some(&sidebar_list));
        sidebar_box.append(&sidebar_scroll);

        // Divisor visual entre a sidebar e o conteúdo principal
        let separator = Separator::new(Orientation::Vertical);

        // Pilha de Conteúdo Principal
        let content_stack = Stack::new();
        content_stack.set_hexpand(true);
        content_stack.set_vexpand(true);
        content_stack.set_transition_type(gtk4::StackTransitionType::Crossfade);

        // 1. CPU
        let cpu_view = CpuView::new(config);
        let cpu_scroll = ScrolledWindow::new();
        cpu_scroll.set_hscrollbar_policy(gtk4::PolicyType::Never);
        cpu_scroll.set_vscrollbar_policy(gtk4::PolicyType::Automatic);
        cpu_scroll.set_hexpand(true);
        cpu_scroll.set_vexpand(true);
        cpu_scroll.set_min_content_height(400);
        cpu_scroll.set_child(Some(cpu_view.widget()));
        content_stack.add_named(&cpu_scroll, Some("cpu"));

        let (cpu_row, cpu_sparkline, cpu_sidebar_lbl) = Self::create_sidebar_row(
            "utilities-system-monitor-symbolic",
            "CPU",
            "0%",
            ColorRgb::BLUE,
            Some(100.0),
        );
        sidebar_list.append(&cpu_row);

        // 2. Memória
        let memory_view = MemoryView::new();
        let mem_scroll = ScrolledWindow::new();
        mem_scroll.set_hscrollbar_policy(gtk4::PolicyType::Never);
        mem_scroll.set_vscrollbar_policy(gtk4::PolicyType::Automatic);
        mem_scroll.set_hexpand(true);
        mem_scroll.set_vexpand(true);
        mem_scroll.set_min_content_height(400);
        mem_scroll.set_child(Some(memory_view.widget()));
        content_stack.add_named(&mem_scroll, Some("memory"));

        let (mem_row, mem_sparkline, mem_sidebar_lbl) = Self::create_sidebar_row(
            "media-flash-symbolic",
            "Memória",
            "0% (0 B)",
            ColorRgb::PURPLE,
            Some(100.0),
        );
        sidebar_list.append(&mem_row);

        container.append(&sidebar_box);
        container.append(&separator);
        container.append(&content_stack);

        let page_names = Rc::new(RefCell::new(vec!["cpu".to_string(), "memory".to_string()]));

        // Handler de seleção da sidebar
        let stack_clone = content_stack.clone();
        let pages_clone = page_names.clone();

        sidebar_list.connect_row_selected(move |_, row| {
            let Some(r) = row else {
                return;
            };
            if let Ok(idx) = usize::try_from(r.index()) {
                if let Some(target) = pages_clone.borrow().get(idx) {
                    stack_clone.set_visible_child_name(target);
                }
            }
        });

        // Seleciona CPU inicialmente
        if let Some(r0) = sidebar_list.row_at_index(0) {
            sidebar_list.select_row(Some(&r0));
        }

        Self {
            container,
            sidebar_list,
            content_stack,
            page_names,
            initialized: false,
            device_signature: (Vec::new(), Vec::new(), Vec::new()),
            cpu_view,
            memory_view,
            disk_views: Vec::new(),
            network_views: Vec::new(),
            gpu_views: Vec::new(),
            cpu_sparkline,
            cpu_sidebar_lbl,
            mem_sparkline,
            mem_sidebar_lbl,
            disk_sidebar_items: Vec::new(),
            net_sidebar_items: Vec::new(),
            gpu_sidebar_items: Vec::new(),
        }
    }

    pub fn widget(&self) -> &Box {
        &self.container
    }

    pub fn content_stack(&self) -> &Stack {
        &self.content_stack
    }

    fn devices_match(&self, snapshot: &SystemSnapshot) -> bool {
        let disks_match = self.device_signature.0.len() == snapshot.disks.len()
            && self
                .device_signature
                .0
                .iter()
                .zip(snapshot.disks.iter())
                .all(|(sig, d)| sig == &d.name);
        let nets_match = self.device_signature.1.len() == snapshot.networks.len()
            && self
                .device_signature
                .1
                .iter()
                .zip(snapshot.networks.iter())
                .all(|(sig, n)| sig == &n.name);
        let gpus_match = self.device_signature.2.len() == snapshot.gpus.len()
            && self
                .device_signature
                .2
                .iter()
                .zip(snapshot.gpus.iter())
                .all(|(sig, g)| sig == &g.id);
        disks_match && nets_match && gpus_match
    }

    pub fn update_active_view(&mut self, snapshot: &SystemSnapshot, show_bits: bool) {
        let Some(visible) = self.content_stack.visible_child_name() else {
            return;
        };
        let page = visible.as_str();
        if page == "cpu" {
            self.cpu_view.update(&snapshot.cpu);
        } else if page == "memory" {
            self.memory_view.update(&snapshot.memory);
        } else if let Some(disk_name) = page.strip_prefix("disk_") {
            if let Some((idx, d)) = snapshot
                .disks
                .iter()
                .enumerate()
                .find(|(_, d)| d.name == disk_name)
            {
                if let Some(dv) = self.disk_views.get(idx) {
                    dv.update(d);
                }
            }
        } else if let Some(net_name) = page.strip_prefix("net_") {
            if let Some((idx, n)) = snapshot
                .networks
                .iter()
                .enumerate()
                .find(|(_, n)| n.name == net_name)
            {
                if let Some(nv) = self.network_views.get_mut(idx) {
                    nv.set_show_bits(show_bits);
                    nv.update(n);
                }
            }
        } else if let Some(gpu_id) = page.strip_prefix("gpu_") {
            if let Some((idx, g)) = snapshot
                .gpus
                .iter()
                .enumerate()
                .find(|(_, g)| g.id == gpu_id)
            {
                if let Some(gv) = self.gpu_views.get(idx) {
                    gv.update(g);
                }
            }
        }
    }

    pub fn update(&mut self, snapshot: &SystemSnapshot, show_bits: bool) {
        // Inicializar ou reconciliar dispositivos de hardware quando conectados/desconectados
        if !self.initialized || !self.devices_match(snapshot) {
            self.rebuild_hardware_devices(snapshot, show_bits);
            self.device_signature = (
                snapshot.disks.iter().map(|d| d.name.clone()).collect(),
                snapshot.networks.iter().map(|n| n.name.clone()).collect(),
                snapshot.gpus.iter().map(|g| g.id.clone()).collect(),
            );
            self.initialized = true;
        }

        // 1. Sidebar: atualizar sparklines e rótulos (leve, mantém visão geral viva)
        self.cpu_sparkline.update(&snapshot.cpu.history);
        let cpu_usage = sanitize_percent(snapshot.cpu.overall_usage);
        let cpu_sub = if snapshot.cpu.current_freq_ghz.is_finite() && snapshot.cpu.current_freq_ghz > 0.0 {
            format!("{:.0}% · {:.2} GHz", cpu_usage, snapshot.cpu.current_freq_ghz)
        } else {
            format!("{:.0}%", cpu_usage)
        };
        set_label_if_changed(&self.cpu_sidebar_lbl, &cpu_sub);

        self.mem_sparkline.update(&snapshot.memory.history);
        let mem_pct = sanitize_percent(snapshot.memory.usage_percent);
        set_label_if_changed(
            &self.mem_sidebar_lbl,
            &format!("{:.0}% ({})", mem_pct, format_bytes(snapshot.memory.used_bytes)),
        );

        for (i, d) in snapshot.disks.iter().enumerate() {
            if let Some((sp, lbl)) = self.disk_sidebar_items.get(i) {
                sp.update(&d.active_history);
                let active_pct = sanitize_percent(d.active_time_percent);
                set_label_if_changed(lbl, &format!("{:.0}% Ativo", active_pct));
            }
        }

        for (i, n) in snapshot.networks.iter().enumerate() {
            if let Some((sp, lbl)) = self.net_sidebar_items.get(i) {
                sp.update(&n.rx_history);
                let rate_str = if show_bits {
                    format_rate_bits(n.rx_bytes_per_sec)
                } else {
                    format_rate_bytes(n.rx_bytes_per_sec)
                };
                set_label_if_changed(lbl, &rate_str);
            }
        }

        for (i, g) in snapshot.gpus.iter().enumerate() {
            if let Some((sp, lbl)) = self.gpu_sidebar_items.get(i) {
                sp.update(&g.usage_history);
                let gpu_pct = sanitize_percent(g.usage_percent);
                set_label_if_changed(lbl, &format!("{:.0}%", gpu_pct));
            }
        }

        // 2. Atualizar somente a view principal atualmente visível no content_stack
        self.update_active_view(snapshot, show_bits);
    }

    fn rebuild_hardware_devices(&mut self, snapshot: &SystemSnapshot, show_bits: bool) {
        let prev_page = self.content_stack.visible_child_name().map(|s| s.to_string());

        // Remover linhas dinâmicas da sidebar (índices >= 2, preservando CPU e Memória)
        while let Some(row) = self.sidebar_list.row_at_index(2) {
            self.sidebar_list.remove(&row);
        }

        // Remover páginas dinâmicas do content_stack
        let old_pages: Vec<String> = self.page_names.borrow().iter().skip(2).cloned().collect();
        for name in old_pages {
            if let Some(child) = self.content_stack.child_by_name(&name) {
                self.content_stack.remove(&child);
            }
        }
        self.page_names.borrow_mut().truncate(2);
        self.disk_views.clear();
        self.network_views.clear();
        self.gpu_views.clear();
        self.disk_sidebar_items.clear();
        self.net_sidebar_items.clear();
        self.gpu_sidebar_items.clear();

        // Discos
        for (i, d) in snapshot.disks.iter().enumerate() {
            let dv = DiskView::new();
            dv.update(d);
            let page_name = format!("disk_{}", d.name);

            let scroll = ScrolledWindow::new();
            scroll.set_hscrollbar_policy(gtk4::PolicyType::Never);
            scroll.set_vscrollbar_policy(gtk4::PolicyType::Automatic);
            scroll.set_hexpand(true);
            scroll.set_vexpand(true);
            scroll.set_min_content_height(400);
            scroll.set_child(Some(dv.widget()));

            self.content_stack.add_named(&scroll, Some(&page_name));
            self.page_names.borrow_mut().push(page_name);
            self.disk_views.push(dv);

            let (row, sp, lbl) = Self::create_sidebar_row(
                "drive-harddisk-symbolic",
                &format!("Disco {} ({})", i, d.name),
                "0% Ativo",
                ColorRgb::TEAL,
                Some(100.0),
            );
            self.sidebar_list.append(&row);
            self.disk_sidebar_items.push((sp, lbl));
        }

        // Redes
        for n in snapshot.networks.iter() {
            let mut nv = NetworkView::new();
            nv.set_show_bits(show_bits);
            nv.update(n);
            let page_name = format!("net_{}", n.name);

            let scroll = ScrolledWindow::new();
            scroll.set_hscrollbar_policy(gtk4::PolicyType::Never);
            scroll.set_vscrollbar_policy(gtk4::PolicyType::Automatic);
            scroll.set_hexpand(true);
            scroll.set_vexpand(true);
            scroll.set_min_content_height(400);
            scroll.set_child(Some(nv.widget()));

            self.content_stack.add_named(&scroll, Some(&page_name));
            self.page_names.borrow_mut().push(page_name);
            self.network_views.push(nv);

            let icon = if n.is_wireless {
                "network-wireless-symbolic"
            } else {
                "network-wired-symbolic"
            };

            let (row, sp, lbl) = Self::create_sidebar_row(
                icon,
                &n.display_name,
                if show_bits { "0 bps" } else { "0 B/s" },
                ColorRgb::GREEN,
                None,
            );
            let sp = sp.with_min_floor(1024.0);
            self.sidebar_list.append(&row);
            self.net_sidebar_items.push((sp, lbl));
        }

        // GPUs
        for (i, g) in snapshot.gpus.iter().enumerate() {
            let gv = GpuView::new();
            gv.update(g);
            let page_name = format!("gpu_{}", g.id);

            let scroll = ScrolledWindow::new();
            scroll.set_hscrollbar_policy(gtk4::PolicyType::Never);
            scroll.set_vscrollbar_policy(gtk4::PolicyType::Automatic);
            scroll.set_hexpand(true);
            scroll.set_vexpand(true);
            scroll.set_min_content_height(400);
            scroll.set_child(Some(gv.widget()));

            self.content_stack.add_named(&scroll, Some(&page_name));
            self.page_names.borrow_mut().push(page_name);
            self.gpu_views.push(gv);

            let lower_name = g.name.to_lowercase();
            let gpu_title = if lower_name.contains("nvidia") {
                format!("GPU {} (NVIDIA)", i)
            } else if lower_name.contains("intel") {
                format!("GPU {} (Intel)", i)
            } else if lower_name.contains("amd") {
                format!("GPU {} (AMD)", i)
            } else {
                format!("GPU {}", i)
            };

            let (row, sp, lbl) = Self::create_sidebar_row(
                "video-display-symbolic",
                &gpu_title,
                "0%",
                ColorRgb::ORANGE,
                Some(100.0),
            );
            self.sidebar_list.append(&row);
            self.gpu_sidebar_items.push((sp, lbl));
        }

        // Restaurar seleção anterior se o dispositivo ainda existir
        let target_idx = prev_page
            .and_then(|name| self.page_names.borrow().iter().position(|p| p == &name))
            .unwrap_or(0);
        if let Some(row) = self.sidebar_list.row_at_index(target_idx as i32) {
            self.sidebar_list.select_row(Some(&row));
        }
    }

    fn create_sidebar_row(
        icon_name: &str,
        title: &str,
        subtitle: &str,
        color: ColorRgb,
        max_value: Option<f64>,
    ) -> (ListBoxRow, Sparkline, Label) {
        let row = ListBoxRow::new();
        row.set_margin_top(2);
        row.set_margin_bottom(2);
        row.set_margin_start(4);
        row.set_margin_end(4);
        row.set_size_request(-1, 60);

        let hbox = Box::new(Orientation::Horizontal, 12);
        hbox.set_margin_start(8);
        hbox.set_margin_end(8);
        hbox.set_margin_top(6);
        hbox.set_margin_bottom(6);
        hbox.set_valign(gtk4::Align::Center);
        hbox.set_hexpand(true);

        let icon = Image::from_icon_name(icon_name);
        icon.set_pixel_size(24);
        icon.set_valign(gtk4::Align::Center);

        let text_box = Box::new(Orientation::Vertical, 2);
        text_box.set_hexpand(true);
        text_box.set_valign(gtk4::Align::Center);

        let t_lbl = Label::new(Some(title));
        t_lbl.add_css_class("heading");
        t_lbl.set_halign(gtk4::Align::Start);
        t_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);

        let s_lbl = Label::new(Some(subtitle));
        s_lbl.add_css_class("caption");
        s_lbl.add_css_class("dim-label");
        s_lbl.add_css_class("numeric");
        s_lbl.set_halign(gtk4::Align::Start);
        s_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);

        text_box.append(&t_lbl);
        text_box.append(&s_lbl);

        let sparkline = Sparkline::new(color, max_value, 76, 36);
        sparkline.widget().set_valign(gtk4::Align::Center);
        sparkline.widget().set_halign(gtk4::Align::End);

        hbox.append(&icon);
        hbox.append(&text_box);
        hbox.append(sparkline.widget());

        row.set_child(Some(&hbox));
        (row, sparkline, s_lbl)
    }
}
