use gtk4::prelude::*;
use gtk4::{Box, Grid, Label, Orientation};
use crate::models::GpuDevice;
use crate::ui::pages::{create_graph_card, set_label_if_changed};
use crate::ui::utils::format_bytes;
use crate::ui::widgets::{ColorRgb, RealtimeGraph};
use super::{add_metric_card, sanitize_percent};

pub struct GpuView {
    container: Box,
    title_label: Label,
    driver_badge: Label,
    quick_usage_label: Label,
    quick_vram_label: Label,

    usage_graph: RealtimeGraph,
    vram_graph: RealtimeGraph,

    lbl_usage: Label,
    lbl_vram: Label,
    lbl_temp: Label,
    lbl_power: Label,
    lbl_core_clock: Label,
    lbl_mem_clock: Label,
}

impl GpuView {
    pub fn new() -> Self {
        let container = Box::new(Orientation::Vertical, 14);
        container.set_vexpand(true);
        container.set_hexpand(true);
        container.set_margin_start(20);
        container.set_margin_end(20);
        container.set_margin_top(16);
        container.set_margin_bottom(16);

        // 1. Cabeçalho com badge de driver
        let header_box = Box::new(Orientation::Horizontal, 12);
        header_box.set_hexpand(true);

        let title_label = Label::new(Some("GPU"));
        title_label.add_css_class("title-2");
        title_label.set_halign(gtk4::Align::Start);
        title_label.set_hexpand(true);
        title_label.set_ellipsize(gtk4::pango::EllipsizeMode::End);

        let driver_badge = Label::new(Some("N/A"));
        driver_badge.add_css_class("badge-pill");
        driver_badge.set_valign(gtk4::Align::Center);

        header_box.append(&title_label);
        header_box.append(&driver_badge);
        container.append(&header_box);

        // 2. Sub-cabeçalho (.hero-value)
        let quick_box = Box::new(Orientation::Horizontal, 24);
        let quick_usage_label = Label::new(Some("0%"));
        quick_usage_label.add_css_class("hero-value");
        quick_usage_label.add_css_class("numeric");

        let quick_vram_label = Label::new(Some("VRAM: 0 B / 0 B"));
        quick_vram_label.add_css_class("title-3");
        quick_vram_label.add_css_class("dim-label");
        quick_vram_label.add_css_class("numeric");
        quick_vram_label.set_valign(gtk4::Align::Center);

        quick_box.append(&quick_usage_label);
        quick_box.append(&quick_vram_label);
        container.append(&quick_box);

        // 3. Gráficos em .graph-card: Utilização e VRAM
        let graphs_box = Box::new(Orientation::Vertical, 12);
        graphs_box.set_vexpand(true);
        graphs_box.set_hexpand(true);

        let usage_graph = RealtimeGraph::new(ColorRgb::ORANGE, None, Some(100.0), "%");
        usage_graph.set_content_height(145);
        let usage_card = create_graph_card(
            "Utilização da GPU",
            &[("legend-dot-orange", "Núcleo GPU")],
            usage_graph.widget(),
        );

        let vram_graph = RealtimeGraph::new(ColorRgb::PURPLE, None, Some(100.0), "%");
        vram_graph.set_content_height(145);
        let vram_card = create_graph_card(
            "Uso de Memória de Vídeo Dedicada (VRAM)",
            &[("legend-dot-purple", "VRAM")],
            vram_graph.widget(),
        );

        graphs_box.append(&usage_card);
        graphs_box.append(&vram_card);
        container.append(&graphs_box);

        // 4. Grid de Métricas Detalhadas (simétrico 3×2 = 6 cartões)
        let details_grid = Grid::new();
        details_grid.set_column_spacing(12);
        details_grid.set_row_spacing(10);
        details_grid.set_column_homogeneous(true);
        details_grid.set_hexpand(true);

        let lbl_usage = Label::new(Some("0%"));
        let lbl_vram = Label::new(Some("N/A"));
        let lbl_temp = Label::new(Some("N/A"));
        let lbl_power = Label::new(Some("N/A"));
        let lbl_core_clock = Label::new(Some("N/A"));
        let lbl_mem_clock = Label::new(Some("N/A"));

        add_metric_card(&details_grid, 0, 0, "Utilização da GPU", &lbl_usage);
        add_metric_card(&details_grid, 1, 0, "Memória da GPU", &lbl_vram);
        add_metric_card(&details_grid, 2, 0, "Temperatura", &lbl_temp);

        add_metric_card(&details_grid, 0, 1, "Consumo de energia", &lbl_power);
        add_metric_card(&details_grid, 1, 1, "Clock do núcleo", &lbl_core_clock);
        add_metric_card(&details_grid, 2, 1, "Clock da memória", &lbl_mem_clock);

        container.append(&details_grid);

        Self {
            container,
            title_label,
            driver_badge,
            quick_usage_label,
            quick_vram_label,
            usage_graph,
            vram_graph,
            lbl_usage,
            lbl_vram,
            lbl_temp,
            lbl_power,
            lbl_core_clock,
            lbl_mem_clock,
        }
    }

    pub fn widget(&self) -> &Box {
        &self.container
    }

    pub fn update(&self, gpu: &GpuDevice) {
        set_label_if_changed(
            &self.title_label,
            if gpu.name.trim().is_empty() { "GPU" } else { gpu.name.trim() },
        );
        set_label_if_changed(
            &self.driver_badge,
            if gpu.driver.trim().is_empty() { "N/A" } else { gpu.driver.trim() },
        );

        let usage = sanitize_percent(gpu.usage_percent);
        set_label_if_changed(&self.quick_usage_label, &format!("{:.0}%", usage));

        let vram_str = if gpu.vram_total_bytes > 0 {
            format!(
                "{} / {}",
                format_bytes(gpu.vram_used_bytes),
                format_bytes(gpu.vram_total_bytes)
            )
        } else {
            "Memória compartilhada".to_string()
        };
        set_label_if_changed(&self.quick_vram_label, &format!("VRAM: {}", vram_str));

        self.usage_graph.update_series(&gpu.usage_history, None);
        self.vram_graph.update_series(&gpu.vram_history, None);

        set_label_if_changed(&self.lbl_usage, &format!("{:.0}%", usage));
        set_label_if_changed(&self.lbl_vram, &vram_str);
        set_label_if_changed(
            &self.lbl_temp,
            &gpu.temp_c
                .filter(|t| t.is_finite())
                .map_or_else(|| "N/A".to_string(), |t| format!("{:.0} °C", t)),
        );
        set_label_if_changed(
            &self.lbl_power,
            &gpu.power_w
                .filter(|p| p.is_finite() && *p >= 0.0)
                .map_or_else(|| "N/A".to_string(), |p| format!("{:.1} W", p)),
        );
        set_label_if_changed(
            &self.lbl_core_clock,
            &gpu.core_clock_mhz.map_or_else(|| "N/A".to_string(), |c| format!("{} MHz", c)),
        );
        set_label_if_changed(
            &self.lbl_mem_clock,
            &gpu.mem_clock_mhz.map_or_else(|| "N/A".to_string(), |m| format!("{} MHz", m)),
        );
    }
}
