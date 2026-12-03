use gtk4::prelude::*;
use gtk4::{Box, Button, Grid, Label, Orientation, ScrolledWindow, Separator, Window};
use crate::models::ServiceUnit;
use crate::ui::pages::add_static_metric_card;

pub fn show_service_details(parent: &Window, s: &ServiceUnit) {
    let window = Window::new();
    window.set_transient_for(Some(parent));
    window.set_modal(true);
    window.set_title(Some(&format!("Detalhes do Serviço - {}", s.id)));
    window.set_default_size(520, 380);

    let container = Box::new(Orientation::Vertical, 14);
    container.set_margin_start(20);
    container.set_margin_end(20);
    container.set_margin_top(20);
    container.set_margin_bottom(20);

    // 1. Cabeçalho
    let header_row = Box::new(Orientation::Horizontal, 12);
    header_row.set_hexpand(true);

    let name_lbl = Label::new(Some(&s.id));
    name_lbl.add_css_class("title-2");
    name_lbl.set_halign(gtk4::Align::Start);
    name_lbl.set_hexpand(true);
    name_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);

    let state_badge = Label::new(Some(&s.active_state));
    state_badge.add_css_class("badge-pill");
    match s.active_state.as_str() {
        "active" => state_badge.add_css_class("success"),
        "failed" => state_badge.add_css_class("error"),
        _ => state_badge.add_css_class("dim-label"),
    }
    state_badge.set_valign(gtk4::Align::Center);

    header_row.append(&name_lbl);
    header_row.append(&state_badge);
    container.append(&header_row);

    // 2. Cartões de métricas principais (.metric-card 2×2)
    let metrics_grid = Grid::new();
    metrics_grid.set_column_spacing(10);
    metrics_grid.set_row_spacing(10);
    metrics_grid.set_column_homogeneous(true);
    metrics_grid.set_hexpand(true);

    let pid_str = if s.main_pid > 0 {
        s.main_pid.to_string()
    } else {
        "N/A".to_string()
    };

    add_static_metric_card(&metrics_grid, 0, 0, "Estado Ativo", &s.active_state);
    add_static_metric_card(&metrics_grid, 1, 0, "Sub-estado", &s.sub_state);
    add_static_metric_card(&metrics_grid, 0, 1, "Estado de Carga", &s.load_state);
    add_static_metric_card(&metrics_grid, 1, 1, "PID Principal", &pid_str);
    container.append(&metrics_grid);

    // 3. Descrição da Unidade em cartão
    let desc_card = Box::new(Orientation::Vertical, 6);
    desc_card.add_css_class("graph-card");
    desc_card.set_vexpand(true);
    desc_card.set_hexpand(true);

    let desc_title = Label::new(Some("Descrição"));
    desc_title.add_css_class("caption-heading");
    desc_title.add_css_class("dim-label");
    desc_title.set_halign(gtk4::Align::Start);

    let scroll = ScrolledWindow::new();
    scroll.set_vexpand(true);
    scroll.set_hscrollbar_policy(gtk4::PolicyType::Never);

    let desc_lbl = Label::new(Some(if s.description.is_empty() {
        "Sem descrição disponível."
    } else {
        &s.description
    }));
    desc_lbl.set_halign(gtk4::Align::Start);
    desc_lbl.set_valign(gtk4::Align::Start);
    desc_lbl.set_wrap(true);
    desc_lbl.set_wrap_mode(gtk4::pango::WrapMode::WordChar);
    desc_lbl.set_selectable(true);

    scroll.set_child(Some(&desc_lbl));
    desc_card.append(&desc_title);
    desc_card.append(&scroll);
    container.append(&desc_card);

    // 4. Rodapé com separador e botão Fechar alinhado à direita
    container.append(&Separator::new(Orientation::Horizontal));

    let footer_box = Box::new(Orientation::Horizontal, 8);
    footer_box.set_hexpand(true);
    footer_box.set_halign(gtk4::Align::End);

    let btn_close = Button::with_label("Fechar");
    btn_close.add_css_class("suggested-action");
    let win_weak = window.downgrade();
    btn_close.connect_clicked(move |_| {
        if let Some(w) = win_weak.upgrade() {
            w.close();
        }
    });

    footer_box.append(&btn_close);
    container.append(&footer_box);

    window.set_child(Some(&container));
    window.present();
}
