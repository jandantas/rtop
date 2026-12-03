use gtk4::prelude::*;
use gtk4::{Box, Button, Grid, Label, Orientation, ScrolledWindow, Separator, Window};
use crate::models::ProcessInfo;
use crate::ui::pages::add_static_metric_card;
use crate::ui::utils::{format_bytes, format_rate_bytes};

pub fn show_process_details(parent: &Window, proc: &ProcessInfo) {
    let window = Window::new();
    window.set_transient_for(Some(parent));
    window.set_modal(true);
    window.set_title(Some(&format!("Detalhes do Processo - {}", proc.name)));
    window.set_default_size(560, 520);

    let container = Box::new(Orientation::Vertical, 14);
    container.set_margin_start(20);
    container.set_margin_end(20);
    container.set_margin_top(20);
    container.set_margin_bottom(20);

    // 1. Cabeçalho
    let header_row = Box::new(Orientation::Horizontal, 12);
    header_row.set_hexpand(true);

    let header_text = Box::new(Orientation::Vertical, 4);
    header_text.set_hexpand(true);

    let name_lbl = Label::new(Some(&proc.name));
    name_lbl.add_css_class("title-2");
    name_lbl.set_halign(gtk4::Align::Start);
    name_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);

    let pid_lbl = Label::new(Some(&format!(
        "PID: {} · PPID: {} · Usuário: {}",
        proc.pid, proc.ppid, proc.user
    )));
    pid_lbl.add_css_class("caption");
    pid_lbl.add_css_class("dim-label");
    pid_lbl.add_css_class("numeric");
    pid_lbl.set_halign(gtk4::Align::Start);

    header_text.append(&name_lbl);
    header_text.append(&pid_lbl);

    let status_badge = Label::new(Some(if proc.status.is_empty() {
        "Desconhecido"
    } else {
        &proc.status
    }));
    status_badge.add_css_class("badge-pill");
    status_badge.set_valign(gtk4::Align::Center);

    header_row.append(&header_text);
    header_row.append(&status_badge);
    container.append(&header_row);

    // 2. Cartões de métricas principais (.metric-card 2×2)
    let metrics_grid = Grid::new();
    metrics_grid.set_column_spacing(10);
    metrics_grid.set_row_spacing(10);
    metrics_grid.set_column_homogeneous(true);
    metrics_grid.set_hexpand(true);

    let cpu_str = if proc.cpu_percent.is_finite() {
        format!("{:.1}%", proc.cpu_percent.max(0.0))
    } else {
        "0.0%".to_string()
    };

    add_static_metric_card(&metrics_grid, 0, 0, "Uso de CPU", &cpu_str);
    add_static_metric_card(
        &metrics_grid,
        1,
        0,
        "Memória RSS",
        &format_bytes(proc.memory_rss_bytes),
    );
    add_static_metric_card(
        &metrics_grid,
        0,
        1,
        "Leitura de Disco",
        &format_rate_bytes(proc.disk_read_bytes_per_sec),
    );
    add_static_metric_card(
        &metrics_grid,
        1,
        1,
        "Gravação de Disco",
        &format_rate_bytes(proc.disk_write_bytes_per_sec),
    );
    container.append(&metrics_grid);

    // 3. Lista detalhada em cartão rolável
    let details_card = Box::new(Orientation::Vertical, 0);
    details_card.add_css_class("graph-card");
    details_card.set_vexpand(true);
    details_card.set_hexpand(true);

    let scroll = ScrolledWindow::new();
    scroll.set_vexpand(true);
    scroll.set_hexpand(true);
    scroll.set_hscrollbar_policy(gtk4::PolicyType::Never);

    let list_box = Box::new(Orientation::Vertical, 8);
    list_box.set_margin_top(4);
    list_box.set_margin_bottom(4);

    let rows = [
        ("Status", proc.status.as_str()),
        ("Usuário", proc.user.as_str()),
    ];

    let add_row = |parent_box: &Box, label: &str, value: &str, with_sep: bool| {
        if with_sep {
            parent_box.append(&Separator::new(Orientation::Horizontal));
        }
        let row = Box::new(Orientation::Horizontal, 12);
        row.set_margin_top(2);
        row.set_margin_bottom(2);

        let l = Label::new(Some(label));
        l.add_css_class("caption");
        l.add_css_class("dim-label");
        l.set_width_request(140);
        l.set_halign(gtk4::Align::Start);
        l.set_valign(gtk4::Align::Start);

        let v = Label::new(Some(if value.is_empty() { "N/A" } else { value }));
        v.set_wrap(true);
        v.set_wrap_mode(gtk4::pango::WrapMode::WordChar);
        v.set_halign(gtk4::Align::Start);
        v.set_hexpand(true);
        v.set_selectable(true);

        row.append(&l);
        row.append(&v);
        parent_box.append(&row);
    };

    for (idx, (label, value)) in rows.iter().enumerate() {
        add_row(&list_box, label, value, idx > 0);
    }
    let threads_str = proc.threads.to_string();
    add_row(&list_box, "Threads", &threads_str, true);
    add_row(&list_box, "Caminho Executável", &proc.exe_path, true);
    add_row(
        &list_box,
        "Linha de Comando",
        if proc.cmdline.is_empty() { &proc.name } else { &proc.cmdline },
        true,
    );

    scroll.set_child(Some(&list_box));
    details_card.append(&scroll);
    container.append(&details_card);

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
