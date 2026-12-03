use std::cell::RefCell;
use std::rc::Rc;
use gtk4::prelude::*;
use gtk4::{Box, Button, FlowBox, Grid, Label, Orientation, ScrolledWindow, Stack};
use crate::config::AppConfig;
use crate::models::CpuData;
use crate::ui::pages::{
    cpu_logical_cores_mode, create_graph_card, set_cpu_logical_cores_mode, set_label_if_changed,
};
use crate::ui::utils::format_uptime;
use crate::ui::widgets::{ColorRgb, RealtimeGraph, Sparkline};
use super::{add_metric_card, sanitize_percent};

#[allow(dead_code)]
pub struct CpuView {
    container: Box,
    title_label: Label,
    utilization_label: Label,
    speed_label: Label,
    lbl_temp: Label,
    main_graph: RealtimeGraph,
    core_sparklines: Vec<Sparkline>,
    core_flowbox: FlowBox,
    stack: Stack,
    toggle_mode_btn: Button,
    is_cores_view: Rc<RefCell<bool>>,
    last_mode_gen: u64,

    // Labels de métricas (grade simétrica 4×3 = 12 cartões)
    lbl_processes: Label,
    lbl_threads: Label,
    lbl_handles: Label,
    lbl_uptime: Label,
    lbl_base_speed: Label,
    lbl_sockets: Label,
    lbl_cores: Label,
    lbl_logical_processors: Label,
    lbl_virtualization: Label,
    lbl_l1: Label,
    lbl_l2: Label,
    lbl_l3: Label,
}

impl CpuView {
    pub fn new(config: Rc<RefCell<AppConfig>>) -> Self {
        let container = Box::new(Orientation::Vertical, 14);
        container.set_vexpand(true);
        container.set_hexpand(true);
        container.set_margin_start(20);
        container.set_margin_end(20);
        container.set_margin_top(16);
        container.set_margin_bottom(16);

        // 1. Cabeçalho
        let header_box = Box::new(Orientation::Horizontal, 12);
        header_box.set_hexpand(true);

        let title_label = Label::new(Some("CPU"));
        title_label.add_css_class("title-2");
        title_label.set_halign(gtk4::Align::Start);
        title_label.set_hexpand(true);
        title_label.set_ellipsize(gtk4::pango::EllipsizeMode::End);

        let lbl_temp = Label::new(Some("Temp: N/A"));
        lbl_temp.add_css_class("badge-pill");
        lbl_temp.add_css_class("numeric");
        lbl_temp.set_valign(gtk4::Align::Center);

        let toggle_mode_btn = Button::with_label("Todos os Núcleos");
        toggle_mode_btn.add_css_class("flat");
        toggle_mode_btn.set_valign(gtk4::Align::Center);

        header_box.append(&title_label);
        header_box.append(&lbl_temp);
        header_box.append(&toggle_mode_btn);
        container.append(&header_box);

        // 2. Sub-cabeçalho de métricas dinâmicas rápidas (.hero-value)
        let quick_box = Box::new(Orientation::Horizontal, 24);
        let utilization_label = Label::new(Some("0%"));
        utilization_label.add_css_class("hero-value");
        utilization_label.add_css_class("numeric");

        let speed_label = Label::new(Some("N/A"));
        speed_label.add_css_class("hero-value");
        speed_label.add_css_class("dim-label");
        speed_label.add_css_class("numeric");

        quick_box.append(&utilization_label);
        quick_box.append(&speed_label);
        container.append(&quick_box);

        // 3. Stack para alternar entre Gráfico Geral e Grade de Núcleos dentro de .graph-card
        let stack = Stack::new();
        stack.set_vexpand(true);
        stack.set_hexpand(true);

        let main_graph = RealtimeGraph::new(ColorRgb::BLUE, None, Some(100.0), "%");
        main_graph.set_content_height(200);
        let overall_card = create_graph_card(
            "Utilização da CPU",
            &[("legend-dot-blue", "Utilização")],
            main_graph.widget(),
        );
        stack.add_named(&overall_card, Some("overall"));

        let core_flowbox = FlowBox::new();
        core_flowbox.set_valign(gtk4::Align::Start);
        core_flowbox.set_max_children_per_line(8);
        core_flowbox.set_selection_mode(gtk4::SelectionMode::None);

        let scroll_cores = ScrolledWindow::new();
        scroll_cores.set_vexpand(true);
        scroll_cores.set_hexpand(true);
        scroll_cores.set_hscrollbar_policy(gtk4::PolicyType::Never);
        scroll_cores.set_vscrollbar_policy(gtk4::PolicyType::Automatic);
        scroll_cores.set_min_content_height(200);
        scroll_cores.set_child(Some(&core_flowbox));
        let cores_card = create_graph_card(
            "Utilização por Núcleo Lógico",
            &[("legend-dot-blue", "Núcleos")],
            &scroll_cores,
        );
        stack.add_named(&cores_card, Some("cores"));

        container.append(&stack);

        let (mut mode_gen, mut initial_cores) = cpu_logical_cores_mode();
        if mode_gen == 0 {
            initial_cores = config.borrow().cpu_logical_cores;
            set_cpu_logical_cores_mode(initial_cores);
            mode_gen = cpu_logical_cores_mode().0;
        }
        if initial_cores {
            stack.set_visible_child_name("cores");
            toggle_mode_btn.set_label("Utilização Geral");
        } else {
            stack.set_visible_child_name("overall");
            toggle_mode_btn.set_label("Todos os Núcleos");
        }

        let is_cores_view = Rc::new(RefCell::new(initial_cores));
        let stack_clone = stack.clone();
        let btn_clone = toggle_mode_btn.clone();
        let is_cores_clone = is_cores_view.clone();
        let cfg_clone = config;

        toggle_mode_btn.connect_clicked(move |_| {
            let show_cores = {
                let mut val = is_cores_clone.borrow_mut();
                *val = !*val;
                *val
            };
            if show_cores {
                stack_clone.set_visible_child_name("cores");
                btn_clone.set_label("Utilização Geral");
            } else {
                stack_clone.set_visible_child_name("overall");
                btn_clone.set_label("Todos os Núcleos");
            }
            {
                let mut cfg = cfg_clone.borrow_mut();
                cfg.cpu_logical_cores = show_cores;
                cfg.save();
            }
            set_cpu_logical_cores_mode(show_cores);
        });

        // 4. Grid de Métricas Detalhadas (simétrico 4×3 = 12 cartões)
        let details_grid = Grid::new();
        details_grid.set_column_spacing(12);
        details_grid.set_row_spacing(10);
        details_grid.set_column_homogeneous(true);
        details_grid.set_hexpand(true);

        let lbl_processes = Label::new(Some("0"));
        let lbl_threads = Label::new(Some("0"));
        let lbl_handles = Label::new(Some("0"));
        let lbl_uptime = Label::new(Some("00:00:00"));
        let lbl_base_speed = Label::new(Some("N/A"));
        let lbl_sockets = Label::new(Some("1"));
        let lbl_cores = Label::new(Some("0"));
        let lbl_logical_processors = Label::new(Some("0"));
        let lbl_virtualization = Label::new(Some("N/A"));
        let lbl_l1 = Label::new(Some("N/A"));
        let lbl_l2 = Label::new(Some("N/A"));
        let lbl_l3 = Label::new(Some("N/A"));

        // Linha 0
        add_metric_card(&details_grid, 0, 0, "Processos", &lbl_processes);
        add_metric_card(&details_grid, 1, 0, "Threads", &lbl_threads);
        add_metric_card(&details_grid, 2, 0, "Handles", &lbl_handles);
        add_metric_card(&details_grid, 3, 0, "Tempo de atividade", &lbl_uptime);

        // Linha 1
        add_metric_card(&details_grid, 0, 1, "Velocidade base", &lbl_base_speed);
        add_metric_card(&details_grid, 1, 1, "Soquetes", &lbl_sockets);
        add_metric_card(&details_grid, 2, 1, "Núcleos físicos", &lbl_cores);
        add_metric_card(&details_grid, 3, 1, "Processadores lógicos", &lbl_logical_processors);

        // Linha 2
        add_metric_card(&details_grid, 0, 2, "Virtualização", &lbl_virtualization);
        add_metric_card(&details_grid, 1, 2, "Cache L1", &lbl_l1);
        add_metric_card(&details_grid, 2, 2, "Cache L2", &lbl_l2);
        add_metric_card(&details_grid, 3, 2, "Cache L3", &lbl_l3);

        container.append(&details_grid);

        Self {
            container,
            title_label,
            utilization_label,
            speed_label,
            lbl_temp,
            main_graph,
            core_sparklines: Vec::new(),
            core_flowbox,
            stack,
            toggle_mode_btn,
            is_cores_view,
            last_mode_gen: mode_gen,
            lbl_processes,
            lbl_threads,
            lbl_handles,
            lbl_uptime,
            lbl_base_speed,
            lbl_sockets,
            lbl_cores,
            lbl_logical_processors,
            lbl_virtualization,
            lbl_l1,
            lbl_l2,
            lbl_l3,
        }
    }

    pub fn widget(&self) -> &Box {
        &self.container
    }

    pub fn update(&mut self, cpu: &CpuData) {
        // Sincronizar dinamicamente caso o usuário altere o modo em Configurações
        let (mode_gen, mode_cores) = cpu_logical_cores_mode();
        if mode_gen != self.last_mode_gen {
            self.last_mode_gen = mode_gen;
            *self.is_cores_view.borrow_mut() = mode_cores;
            if mode_cores {
                self.stack.set_visible_child_name("cores");
                self.toggle_mode_btn.set_label("Utilização Geral");
            } else {
                self.stack.set_visible_child_name("overall");
                self.toggle_mode_btn.set_label("Todos os Núcleos");
            }
        }

        let title = if cpu.model_name.is_empty() {
            "CPU"
        } else {
            &cpu.model_name
        };
        set_label_if_changed(&self.title_label, title);
        set_label_if_changed(
            &self.utilization_label,
            &format!("{:.0}%", sanitize_percent(cpu.overall_usage)),
        );

        let speed_str = if cpu.current_freq_ghz.is_finite() && cpu.current_freq_ghz > 0.0 {
            format!("{:.2} GHz", cpu.current_freq_ghz)
        } else {
            "N/A".to_string()
        };
        set_label_if_changed(&self.speed_label, &speed_str);

        let temp_str = cpu
            .temperature_c
            .filter(|t| t.is_finite())
            .map_or_else(|| "Temp: N/A".to_string(), |t| format!("Temp: {:.0} °C", t));
        set_label_if_changed(&self.lbl_temp, &temp_str);

        // Atualizar gráfico geral
        self.main_graph.update_series(&cpu.history, None);

        // Atualizar ou criar sparklines dos núcleos
        if self.core_sparklines.len() != cpu.core_usages.len() {
            self.core_sparklines.clear();
            while let Some(child) = self.core_flowbox.first_child() {
                self.core_flowbox.remove(&child);
            }

            for i in 0..cpu.core_usages.len() {
                let cell = Box::new(Orientation::Vertical, 4);
                cell.add_css_class("metric-card");
                cell.set_margin_start(4);
                cell.set_margin_end(4);
                cell.set_margin_top(4);
                cell.set_margin_bottom(4);

                let core_lbl = Label::new(Some(&format!("CPU {}", i)));
                core_lbl.add_css_class("caption");
                core_lbl.add_css_class("dim-label");
                core_lbl.add_css_class("numeric");
                core_lbl.set_halign(gtk4::Align::Start);

                let sp = Sparkline::new(ColorRgb::BLUE, Some(100.0), 90, 48);
                cell.append(&core_lbl);
                cell.append(sp.widget());

                self.core_flowbox.append(&cell);
                self.core_sparklines.push(sp);
            }
        }

        for (i, sp) in self.core_sparklines.iter().enumerate() {
            if let Some(hist) = cpu.core_histories.get(i) {
                sp.update(hist);
            }
        }

        // Atualizar métricas detalhadas
        set_label_if_changed(&self.lbl_processes, &cpu.total_processes.to_string());
        set_label_if_changed(&self.lbl_threads, &cpu.total_threads.to_string());
        set_label_if_changed(&self.lbl_handles, &cpu.total_handles.to_string());
        set_label_if_changed(&self.lbl_uptime, &format_uptime(cpu.uptime_seconds));
        let base_str = if cpu.base_freq_ghz.is_finite() && cpu.base_freq_ghz > 0.0 {
            format!("{:.2} GHz", cpu.base_freq_ghz)
        } else {
            "N/A".to_string()
        };
        set_label_if_changed(&self.lbl_base_speed, &base_str);
        set_label_if_changed(&self.lbl_sockets, &cpu.sockets.to_string());
        set_label_if_changed(&self.lbl_cores, &cpu.physical_cores.to_string());
        set_label_if_changed(&self.lbl_logical_processors, &cpu.logical_cores.to_string());
        set_label_if_changed(
            &self.lbl_virtualization,
            if cpu.virtualization_enabled {
                "Habilitada"
            } else {
                "Desabilitada"
            },
        );
        set_label_if_changed(&self.lbl_l1, if cpu.l1_cache.is_empty() { "N/A" } else { &cpu.l1_cache });
        set_label_if_changed(&self.lbl_l2, if cpu.l2_cache.is_empty() { "N/A" } else { &cpu.l2_cache });
        set_label_if_changed(&self.lbl_l3, if cpu.l3_cache.is_empty() { "N/A" } else { &cpu.l3_cache });
    }
}
