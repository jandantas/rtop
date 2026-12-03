use std::cell::RefCell;
use gtk4::prelude::*;
use gtk4::{Box, Grid, Label, Orientation};
use crate::models::NetworkDevice;
use crate::ui::pages::{create_graph_card, set_label_if_changed};
use crate::ui::utils::{format_rate_bits, format_rate_bytes};
use crate::ui::widgets::{ColorRgb, RealtimeGraph};
use super::add_metric_card;

pub struct NetworkView {
    container: Box,
    title_label: Label,
    type_badge: Label,
    quick_rate_label: Label,
    rate_graph: RealtimeGraph,

    lbl_send: Label,
    lbl_receive: Label,
    lbl_link_speed: Label,
    lbl_ipv4: Label,
    lbl_ipv6: Label,
    lbl_mac: Label,
    show_bits: bool,
    rx_bits_buf: RefCell<Vec<f64>>,
    tx_bits_buf: RefCell<Vec<f64>>,
}

impl NetworkView {
    pub fn new() -> Self {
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

        let title_label = Label::new(Some("Rede"));
        title_label.add_css_class("title-2");
        title_label.set_halign(gtk4::Align::Start);
        title_label.set_hexpand(true);
        title_label.set_ellipsize(gtk4::pango::EllipsizeMode::End);

        let type_badge = Label::new(Some("Rede"));
        type_badge.add_css_class("badge-pill");
        type_badge.set_valign(gtk4::Align::Center);

        header_box.append(&title_label);
        header_box.append(&type_badge);
        container.append(&header_box);

        // 2. Sub-cabeçalho (.hero-value)
        let quick_rate_label = Label::new(Some("↓ 0 B/s  ↑ 0 B/s"));
        quick_rate_label.add_css_class("hero-value");
        quick_rate_label.add_css_class("numeric");
        quick_rate_label.set_halign(gtk4::Align::Start);
        container.append(&quick_rate_label);

        // 3. Gráfico Duplo em Tempo Real dentro de .graph-card (Download: Verde | Upload: Azul)
        let rate_graph = RealtimeGraph::new(ColorRgb::GREEN, Some(ColorRgb::BLUE), None, "B/s");
        rate_graph.set_content_height(210);
        let rate_card = create_graph_card(
            "Taxa de Rede",
            &[
                ("legend-dot-green", "Download"),
                ("legend-dot-blue", "Upload"),
            ],
            rate_graph.widget(),
        );
        container.append(&rate_card);

        // 4. Grid de Métricas (simétrico 3×2 = 6 cartões)
        let details_grid = Grid::new();
        details_grid.set_column_spacing(12);
        details_grid.set_row_spacing(10);
        details_grid.set_column_homogeneous(true);
        details_grid.set_hexpand(true);

        let lbl_send = Label::new(Some("0 B/s"));
        let lbl_receive = Label::new(Some("0 B/s"));
        let lbl_link_speed = Label::new(Some("N/A"));
        let lbl_ipv4 = Label::new(Some("N/A"));
        let lbl_ipv6 = Label::new(Some("N/A"));
        let lbl_mac = Label::new(Some("N/A"));

        add_metric_card(&details_grid, 0, 0, "Envio (Upload)", &lbl_send);
        add_metric_card(&details_grid, 1, 0, "Recebimento (Download)", &lbl_receive);
        add_metric_card(&details_grid, 2, 0, "Velocidade do link", &lbl_link_speed);

        add_metric_card(&details_grid, 0, 1, "Endereço IPv4", &lbl_ipv4);
        add_metric_card(&details_grid, 1, 1, "Endereço IPv6", &lbl_ipv6);
        add_metric_card(&details_grid, 2, 1, "Endereço físico (MAC)", &lbl_mac);

        container.append(&details_grid);

        Self {
            container,
            title_label,
            type_badge,
            quick_rate_label,
            rate_graph,
            lbl_send,
            lbl_receive,
            lbl_link_speed,
            lbl_ipv4,
            lbl_ipv6,
            lbl_mac,
            show_bits: false,
            rx_bits_buf: RefCell::new(Vec::with_capacity(60)),
            tx_bits_buf: RefCell::new(Vec::with_capacity(60)),
        }
    }

    pub fn widget(&self) -> &Box {
        &self.container
    }

    pub fn set_show_bits(&mut self, in_bits: bool) {
        if self.show_bits != in_bits {
            self.show_bits = in_bits;
            self.rate_graph.set_unit_label(if in_bits { "bps" } else { "B/s" });
        }
    }

    pub fn update(&self, net: &NetworkDevice) {
        set_label_if_changed(&self.title_label, &format!("{} - {}", net.display_name, net.name));

        let badge_str = if net.is_wireless {
            "Wi-Fi"
        } else if net.name.starts_with("tun") || net.name.starts_with("wg") || net.name.starts_with("tap") {
            "VPN"
        } else {
            "Ethernet"
        };
        set_label_if_changed(&self.type_badge, badge_str);

        let format_fn = if self.show_bits {
            format_rate_bits
        } else {
            format_rate_bytes
        };

        set_label_if_changed(
            &self.quick_rate_label,
            &format!("↓ {}  ↑ {}", format_fn(net.rx_bytes_per_sec), format_fn(net.tx_bytes_per_sec)),
        );

        // Gráfico: Série 1 = RX, Série 2 = TX
        if self.show_bits {
            let mut rx_buf = self.rx_bits_buf.borrow_mut();
            rx_buf.clear();
            rx_buf.extend(
                net.rx_history
                    .iter()
                    .map(|&v| if v.is_finite() { (v * 8.0).max(0.0) } else { 0.0 }),
            );
            let mut tx_buf = self.tx_bits_buf.borrow_mut();
            tx_buf.clear();
            tx_buf.extend(
                net.tx_history
                    .iter()
                    .map(|&v| if v.is_finite() { (v * 8.0).max(0.0) } else { 0.0 }),
            );
            self.rate_graph.update_series(&rx_buf, Some(&tx_buf));
        } else {
            self.rate_graph.update_series(&net.rx_history, Some(&net.tx_history));
        }

        set_label_if_changed(&self.lbl_receive, &format_fn(net.rx_bytes_per_sec));
        set_label_if_changed(&self.lbl_send, &format_fn(net.tx_bytes_per_sec));

        let speed_str = net
            .link_speed_mbps
            .filter(|&s| s > 0)
            .map_or_else(|| "N/A".to_string(), |s| {
                if s >= 1000 {
                    format!("{:.1} Gbps", s as f64 / 1000.0)
                } else {
                    format!("{} Mbps", s)
                }
            });
        set_label_if_changed(&self.lbl_link_speed, &speed_str);

        set_label_if_changed(&self.lbl_ipv4, net.ipv4.as_deref().filter(|s| !s.is_empty()).unwrap_or("N/A"));
        set_label_if_changed(&self.lbl_ipv6, net.ipv6.as_deref().filter(|s| !s.is_empty()).unwrap_or("N/A"));
        set_label_if_changed(&self.lbl_mac, net.mac.as_deref().filter(|s| !s.is_empty()).unwrap_or("N/A"));
    }
}
