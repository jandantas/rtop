use gtk4::prelude::*;
use gtk4::{Box, Grid, Label, Orientation};
use crate::models::MemoryData;
use crate::ui::pages::{create_graph_card, create_legend_item, set_label_if_changed};
use crate::ui::utils::format_bytes;
use crate::ui::widgets::{ColorRgb, MemoryCompositionWidget, RealtimeGraph};
use super::{add_metric_card, sanitize_percent};

#[allow(dead_code)]
pub struct MemoryView {
    container: Box,
    title_label: Label,
    used_total_label: Label,
    percent_label: Label,
    main_graph: RealtimeGraph,
    comp_widget: MemoryCompositionWidget,

    lbl_in_use: Label,
    lbl_available: Label,
    lbl_cached_buffers: Label,
    lbl_swap: Label,
    lbl_speed: Label,
    lbl_mem_type: Label,
}

impl MemoryView {
    pub fn new() -> Self {
        let container = Box::new(Orientation::Vertical, 14);
        container.set_vexpand(true);
        container.set_hexpand(true);
        container.set_margin_start(20);
        container.set_margin_end(20);
        container.set_margin_top(16);
        container.set_margin_bottom(16);

        // 1. Cabeçalho
        let title_label = Label::new(Some("Memória"));
        title_label.add_css_class("title-2");
        title_label.set_halign(gtk4::Align::Start);
        container.append(&title_label);

        // 2. Sub-cabeçalho (.hero-value)
        let quick_box = Box::new(Orientation::Horizontal, 24);
        let used_total_label = Label::new(Some("0 B / 0 B"));
        used_total_label.add_css_class("hero-value");
        used_total_label.add_css_class("numeric");

        let percent_label = Label::new(Some("0%"));
        percent_label.add_css_class("hero-value");
        percent_label.add_css_class("dim-label");
        percent_label.add_css_class("numeric");

        quick_box.append(&used_total_label);
        quick_box.append(&percent_label);
        container.append(&quick_box);

        // 3. Gráfico em tempo real dentro de .graph-card
        let main_graph = RealtimeGraph::new(ColorRgb::PURPLE, None, Some(100.0), "%");
        main_graph.set_content_height(200);
        let graph_card = create_graph_card(
            "Histórico de Utilização",
            &[("legend-dot-purple", "Uso de Memória")],
            main_graph.widget(),
        );
        container.append(&graph_card);

        // 4. Barra de composição de memória em cartão limpo com legendas correspondentes ao Cairo
        let comp_card = Box::new(Orientation::Vertical, 10);
        comp_card.add_css_class("graph-card");
        comp_card.set_hexpand(true);
        comp_card.set_vexpand(false);

        let comp_header = Box::new(Orientation::Horizontal, 12);
        comp_header.set_hexpand(true);

        let comp_lbl = Label::new(Some("Composição da Memória"));
        comp_lbl.add_css_class("caption-heading");
        comp_lbl.add_css_class("dim-label");
        comp_lbl.set_halign(gtk4::Align::Start);
        comp_lbl.set_hexpand(true);

        let legend_box = Box::new(Orientation::Horizontal, 14);
        legend_box.set_valign(gtk4::Align::Center);
        legend_box.append(&create_legend_item("legend-dot-blue", "Em uso"));
        legend_box.append(&create_legend_item("legend-dot-light-blue", "Cache e Buffers"));
        legend_box.append(&create_legend_item("legend-dot-muted", "Disponível"));

        comp_header.append(&comp_lbl);
        comp_header.append(&legend_box);

        let comp_widget = MemoryCompositionWidget::new();

        comp_card.append(&comp_header);
        comp_card.append(comp_widget.widget());
        container.append(&comp_card);

        // 5. Grid de Métricas Detalhadas (simétrico 3×2 = 6 cartões)
        let details_grid = Grid::new();
        details_grid.set_column_spacing(12);
        details_grid.set_row_spacing(10);
        details_grid.set_column_homogeneous(true);
        details_grid.set_hexpand(true);

        let lbl_in_use = Label::new(Some("0 B"));
        let lbl_available = Label::new(Some("0 B"));
        let lbl_cached_buffers = Label::new(Some("0 B / 0 B"));
        let lbl_swap = Label::new(Some("N/A"));
        let lbl_speed = Label::new(Some("N/A"));
        let lbl_mem_type = Label::new(Some("N/A"));

        add_metric_card(&details_grid, 0, 0, "Em uso", &lbl_in_use);
        add_metric_card(&details_grid, 1, 0, "Disponível", &lbl_available);
        add_metric_card(&details_grid, 2, 0, "Cache / Buffers", &lbl_cached_buffers);

        add_metric_card(&details_grid, 0, 1, "Swap (Usada/Total)", &lbl_swap);
        add_metric_card(&details_grid, 1, 1, "Velocidade", &lbl_speed);
        add_metric_card(&details_grid, 2, 1, "Tipo de memória", &lbl_mem_type);

        container.append(&details_grid);

        Self {
            container,
            title_label,
            used_total_label,
            percent_label,
            main_graph,
            comp_widget,
            lbl_in_use,
            lbl_available,
            lbl_cached_buffers,
            lbl_swap,
            lbl_speed,
            lbl_mem_type,
        }
    }

    pub fn widget(&self) -> &Box {
        &self.container
    }

    pub fn update(&self, mem: &MemoryData) {
        set_label_if_changed(
            &self.used_total_label,
            &format!("{} / {}", format_bytes(mem.used_bytes), format_bytes(mem.total_bytes)),
        );
        set_label_if_changed(
            &self.percent_label,
            &format!("{:.0}%", sanitize_percent(mem.usage_percent)),
        );

        self.main_graph.update_series(&mem.history, None);
        self.comp_widget.update(mem);

        set_label_if_changed(&self.lbl_in_use, &format_bytes(mem.used_bytes));
        set_label_if_changed(&self.lbl_available, &format_bytes(mem.available_bytes));
        set_label_if_changed(
            &self.lbl_cached_buffers,
            &format!("{} / {}", format_bytes(mem.cached_bytes), format_bytes(mem.buffers_bytes)),
        );

        let swap_str = if mem.swap_total_bytes > 0 {
            format!("{} / {}", format_bytes(mem.swap_used_bytes), format_bytes(mem.swap_total_bytes))
        } else {
            "Desativada".to_string()
        };
        set_label_if_changed(&self.lbl_swap, &swap_str);

        let speed_str = mem
            .speed_mts
            .filter(|&s| s > 0)
            .map_or_else(|| "N/A".to_string(), |s| format!("{} MT/s", s));
        set_label_if_changed(&self.lbl_speed, &speed_str);

        let type_str = mem
            .mem_type
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map_or_else(|| "N/A".to_string(), str::to_string);
        set_label_if_changed(&self.lbl_mem_type, &type_str);
    }
}
