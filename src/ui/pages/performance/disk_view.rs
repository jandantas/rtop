use gtk4::prelude::*;
use gtk4::{Box, Grid, Label, Orientation};
use crate::models::DiskDevice;
use crate::ui::pages::{create_graph_card, set_label_if_changed};
use crate::ui::utils::{format_bytes, format_rate_bytes};
use crate::ui::widgets::{ColorRgb, RealtimeGraph};
use super::{add_metric_card, sanitize_percent};

pub struct DiskView {
    container: Box,
    title_label: Label,
    type_badge: Label,
    quick_rate_label: Label,
    quick_active_label: Label,

    active_graph: RealtimeGraph,
    rate_graph: RealtimeGraph,

    lbl_capacity: Label,
    lbl_active_time: Label,
    lbl_read_speed: Label,
    lbl_write_speed: Label,
    lbl_disk_type: Label,
    lbl_mount_points: Label,
}

impl DiskView {
    pub fn new() -> Self {
        let container = Box::new(Orientation::Vertical, 14);
        container.set_vexpand(true);
        container.set_hexpand(true);
        container.set_margin_start(20);
        container.set_margin_end(20);
        container.set_margin_top(16);
        container.set_margin_bottom(16);

        // 1. Cabeçalho com badge de tipo de disco
        let header_box = Box::new(Orientation::Horizontal, 12);
        header_box.set_hexpand(true);

        let title_label = Label::new(Some("Disco"));
        title_label.add_css_class("title-2");
        title_label.set_halign(gtk4::Align::Start);
        title_label.set_hexpand(true);
        title_label.set_ellipsize(gtk4::pango::EllipsizeMode::End);

        let type_badge = Label::new(Some("N/A"));
        type_badge.add_css_class("badge-pill");
        type_badge.set_valign(gtk4::Align::Center);

        header_box.append(&title_label);
        header_box.append(&type_badge);
        container.append(&header_box);

        // 2. Sub-cabeçalho (.hero-value)
        let quick_box = Box::new(Orientation::Horizontal, 24);
        let quick_rate_label = Label::new(Some("R: 0 B/s | W: 0 B/s"));
        quick_rate_label.add_css_class("hero-value");
        quick_rate_label.add_css_class("numeric");

        let quick_active_label = Label::new(Some("0% Tempo Ativo"));
        quick_active_label.add_css_class("title-3");
        quick_active_label.add_css_class("dim-label");
        quick_active_label.add_css_class("numeric");
        quick_active_label.set_valign(gtk4::Align::Center);

        quick_box.append(&quick_rate_label);
        quick_box.append(&quick_active_label);
        container.append(&quick_box);

        // 3. Gráficos envolvidos em .graph-card: Tempo Ativo (%) e Taxa de Transferência (MB/s)
        let graphs_box = Box::new(Orientation::Vertical, 12);
        graphs_box.set_vexpand(true);
        graphs_box.set_hexpand(true);

        let active_graph = RealtimeGraph::new(ColorRgb::TEAL, None, Some(100.0), "%");
        active_graph.set_content_height(145);
        let active_card = create_graph_card(
            "Tempo Ativo",
            &[("legend-dot-teal", "Atividade")],
            active_graph.widget(),
        );

        let rate_graph = RealtimeGraph::new(ColorRgb::GREEN, Some(ColorRgb::ORANGE), None, "MB/s");
        rate_graph.set_content_height(145);
        let rate_card = create_graph_card(
            "Taxa de Transferência",
            &[
                ("legend-dot-green", "Leitura"),
                ("legend-dot-orange", "Gravação"),
            ],
            rate_graph.widget(),
        );

        graphs_box.append(&active_card);
        graphs_box.append(&rate_card);
        container.append(&graphs_box);

        // 4. Grid de Métricas (simétrico 3×2 = 6 cartões)
        let details_grid = Grid::new();
        details_grid.set_column_spacing(12);
        details_grid.set_row_spacing(10);
        details_grid.set_column_homogeneous(true);
        details_grid.set_hexpand(true);

        let lbl_capacity = Label::new(Some("N/A"));
        let lbl_active_time = Label::new(Some("0%"));
        let lbl_read_speed = Label::new(Some("0 B/s"));
        let lbl_write_speed = Label::new(Some("0 B/s"));
        let lbl_disk_type = Label::new(Some("N/A"));
        let lbl_mount_points = Label::new(Some("Nenhum"));

        add_metric_card(&details_grid, 0, 0, "Capacidade", &lbl_capacity);
        add_metric_card(&details_grid, 1, 0, "Tempo ativo", &lbl_active_time);
        add_metric_card(&details_grid, 2, 0, "Tipo de disco", &lbl_disk_type);

        add_metric_card(&details_grid, 0, 1, "Velocidade de leitura", &lbl_read_speed);
        add_metric_card(&details_grid, 1, 1, "Velocidade de gravação", &lbl_write_speed);
        add_metric_card(&details_grid, 2, 1, "Pontos de montagem", &lbl_mount_points);

        container.append(&details_grid);

        Self {
            container,
            title_label,
            type_badge,
            quick_rate_label,
            quick_active_label,
            active_graph,
            rate_graph,
            lbl_capacity,
            lbl_active_time,
            lbl_read_speed,
            lbl_write_speed,
            lbl_disk_type,
            lbl_mount_points,
        }
    }

    pub fn widget(&self) -> &Box {
        &self.container
    }

    pub fn update(&self, disk: &DiskDevice) {
        let title = if disk.model.is_empty() {
            disk.name.clone()
        } else {
            format!("{} ({})", disk.model, disk.name)
        };
        set_label_if_changed(&self.title_label, &title);

        let disk_type = if disk.disk_type.trim().is_empty() {
            "N/A"
        } else {
            disk.disk_type.trim()
        };
        set_label_if_changed(&self.type_badge, disk_type);

        set_label_if_changed(
            &self.quick_rate_label,
            &format!(
                "R: {} | W: {}",
                format_rate_bytes(disk.read_bytes_per_sec),
                format_rate_bytes(disk.write_bytes_per_sec)
            ),
        );

        let active_pct = sanitize_percent(disk.active_time_percent);
        set_label_if_changed(&self.quick_active_label, &format!("{:.0}% Tempo Ativo", active_pct));

        self.active_graph.update_series(&disk.active_history, None);
        self.rate_graph.update_series(&disk.read_history, Some(&disk.write_history));

        let cap_str = if disk.total_bytes > 0 {
            format_bytes(disk.total_bytes)
        } else {
            "N/A".to_string()
        };
        set_label_if_changed(&self.lbl_capacity, &cap_str);
        set_label_if_changed(&self.lbl_active_time, &format!("{:.0}%", active_pct));
        set_label_if_changed(&self.lbl_read_speed, &format_rate_bytes(disk.read_bytes_per_sec));
        set_label_if_changed(&self.lbl_write_speed, &format_rate_bytes(disk.write_bytes_per_sec));
        set_label_if_changed(&self.lbl_disk_type, disk_type);

        let mnts = if disk.mount_points.is_empty() {
            "Não montado".to_string()
        } else {
            disk.mount_points.join(", ")
        };
        set_label_if_changed(&self.lbl_mount_points, &mnts);
    }
}
