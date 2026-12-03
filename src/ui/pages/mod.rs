pub mod apps;
pub mod performance;
pub mod services;
pub mod settings;

pub use apps::AppsPage;
pub use performance::PerformancePage;
pub use services::ServicesPage;
pub use settings::SettingsPage;

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use gtk4::prelude::*;
use gtk4::{Box, Button, Grid, Image, Label, Orientation, SignalListItemFactory};

static CPU_LOGICAL_CORES_GEN: AtomicU64 = AtomicU64::new(0);
static CPU_LOGICAL_CORES_VAL: AtomicBool = AtomicBool::new(false);

pub(crate) fn set_label_if_changed(lbl: &Label, text: &str) {
    if lbl.text().as_str() != text {
        lbl.set_label(text);
    }
}

pub(crate) fn set_cpu_logical_cores_mode(enabled: bool) {
    CPU_LOGICAL_CORES_VAL.store(enabled, Ordering::Relaxed);
    CPU_LOGICAL_CORES_GEN.fetch_add(1, Ordering::Release);
}

pub(crate) fn cpu_logical_cores_mode() -> (u64, bool) {
    let gen = CPU_LOGICAL_CORES_GEN.load(Ordering::Acquire);
    let val = CPU_LOGICAL_CORES_VAL.load(Ordering::Relaxed);
    (gen, val)
}

pub(crate) fn create_legend_item(dot_css_class: &str, text: &str) -> Box {
    let item = Box::new(Orientation::Horizontal, 5);
    item.set_valign(gtk4::Align::Center);

    let dot = Label::new(Some("●"));
    dot.add_css_class(dot_css_class);
    dot.set_valign(gtk4::Align::Center);

    let lbl = Label::new(Some(text));
    lbl.add_css_class("caption");
    lbl.add_css_class("dim-label");
    lbl.set_valign(gtk4::Align::Center);

    item.append(&dot);
    item.append(&lbl);
    item
}

pub(crate) fn create_graph_card(
    title: &str,
    legend_items: &[(&str, &str)],
    content: &impl IsA<gtk4::Widget>,
) -> Box {
    let card = Box::new(Orientation::Vertical, 8);
    card.add_css_class("graph-card");
    card.set_hexpand(true);
    card.set_vexpand(true);

    let header = Box::new(Orientation::Horizontal, 12);
    header.set_hexpand(true);

    let title_lbl = Label::new(Some(title));
    title_lbl.add_css_class("caption-heading");
    title_lbl.add_css_class("dim-label");
    title_lbl.set_halign(gtk4::Align::Start);
    title_lbl.set_hexpand(true);
    header.append(&title_lbl);

    if !legend_items.is_empty() {
        let legend_box = Box::new(Orientation::Horizontal, 12);
        legend_box.set_valign(gtk4::Align::Center);
        for &(dot_css, text) in legend_items {
            legend_box.append(&create_legend_item(dot_css, text));
        }
        header.append(&legend_box);
    }

    card.append(&header);
    card.append(content);
    card
}

pub(crate) fn create_icon_button(icon_name: &str, label_text: &str) -> Button {
    let btn = Button::new();
    let content = Box::new(Orientation::Horizontal, 6);
    content.set_valign(gtk4::Align::Center);

    let icon = Image::from_icon_name(icon_name);
    icon.set_pixel_size(16);

    let lbl = Label::new(Some(label_text));
    content.append(&icon);
    content.append(&lbl);

    btn.set_child(Some(&content));
    btn
}

pub(crate) fn add_static_metric_card(
    grid: &Grid,
    col: i32,
    row: i32,
    title: &str,
    value: &str,
) {
    let card = Box::new(Orientation::Vertical, 4);
    card.add_css_class("metric-card");
    card.set_hexpand(true);

    let t = Label::new(Some(title));
    t.add_css_class("caption");
    t.add_css_class("dim-label");
    t.set_halign(gtk4::Align::Start);
    t.set_ellipsize(gtk4::pango::EllipsizeMode::End);

    let v = Label::new(Some(value));
    v.add_css_class("heading");
    v.add_css_class("numeric");
    v.set_halign(gtk4::Align::Start);
    v.set_ellipsize(gtk4::pango::EllipsizeMode::End);
    v.set_selectable(true);

    card.append(&t);
    card.append(&v);
    grid.attach(&card, col, row, 1, 1);
}

pub(crate) fn attach_row_updater<T, F>(factory: &SignalListItemFactory, apply: F)
where
    T: IsA<glib::Object> + Clone + 'static,
    F: Fn(&gtk4::ListItem, &T) + Clone + 'static,
{
    let handlers: Rc<RefCell<HashMap<usize, (T, glib::SignalHandlerId)>>> =
        Rc::new(RefCell::new(HashMap::new()));

    let h_bind = handlers.clone();
    factory.connect_bind(move |_, list_item| {
        let Some(item) = list_item.downcast_ref::<gtk4::ListItem>() else {
            return;
        };
        let Some(row) = item.item().and_downcast::<T>() else {
            return;
        };
        apply(item, &row);

        let key = item.as_ptr() as usize;
        if let Some((old_row, old_id)) = h_bind.borrow_mut().remove(&key) {
            old_row.disconnect(old_id);
        }

        let item_weak = item.downgrade();
        let apply_cb = apply.clone();
        let id = row.connect_local("updated", false, move |args| {
            if let (Some(it), Some(val)) = (item_weak.upgrade(), args.first()) {
                if let Ok(r) = val.get::<T>() {
                    apply_cb(&it, &r);
                }
            }
            None
        });
        h_bind.borrow_mut().insert(key, (row, id));
    });

    factory.connect_unbind(move |_, list_item| {
        let Some(item) = list_item.downcast_ref::<gtk4::ListItem>() else {
            return;
        };
        let key = item.as_ptr() as usize;
        if let Some((old_row, old_id)) = handlers.borrow_mut().remove(&key) {
            old_row.disconnect(old_id);
        }
    });
}
