pub mod details_dialog;

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::OnceLock;
use gtk4::prelude::*;
use gtk4::{
    Box, Button, ColumnView, ColumnViewColumn, CustomFilter, FilterListModel, Image, Label,
    Orientation, ScrolledWindow, SearchEntry, Separator, SignalListItemFactory, SingleSelection,
    ToggleButton,
};
use glib::subclass::prelude::*;
use glib::subclass::Signal;
use glib::Object;

use crate::models::ServiceUnit;
use crate::services::SystemdService;
use crate::ui::pages::{create_icon_button, set_label_if_changed};
use details_dialog::show_service_details;

mod imp {
    use super::*;
    use std::cell::RefCell;

    #[derive(Default)]
    pub struct ServiceRowObject {
        pub id: RefCell<String>,
        pub description: RefCell<String>,
        pub active_state: RefCell<String>,
        pub sub_state: RefCell<String>,
        pub unit: RefCell<ServiceUnit>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for ServiceRowObject {
        const NAME: &'static str = "RtopServiceRowObject";
        type Type = super::ServiceRowObject;
        type ParentType = glib::Object;
    }

    impl ObjectImpl for ServiceRowObject {
        fn signals() -> &'static [Signal] {
            static SIGNALS: OnceLock<Vec<Signal>> = OnceLock::new();
            SIGNALS.get_or_init(|| vec![Signal::builder("updated").build()])
        }
    }
}

glib::wrapper! {
    pub struct ServiceRowObject(ObjectSubclass<imp::ServiceRowObject>);
}

impl ServiceRowObject {
    pub fn new(unit: ServiceUnit) -> Self {
        let obj: Self = Object::builder().build();
        *obj.imp().id.borrow_mut() = unit.id.clone();
        *obj.imp().description.borrow_mut() = unit.description.clone();
        *obj.imp().active_state.borrow_mut() = unit.active_state.clone();
        *obj.imp().sub_state.borrow_mut() = unit.sub_state.clone();
        *obj.imp().unit.borrow_mut() = unit;
        obj
    }

    pub fn update(&self, unit: ServiceUnit) -> bool {
        let imp = self.imp();
        let desc_changed = *imp.description.borrow() != unit.description;
        let act_changed = *imp.active_state.borrow() != unit.active_state;
        let sub_changed = *imp.sub_state.borrow() != unit.sub_state;

        if desc_changed {
            *imp.description.borrow_mut() = unit.description.clone();
        }
        if act_changed {
            *imp.active_state.borrow_mut() = unit.active_state.clone();
        }
        if sub_changed {
            *imp.sub_state.borrow_mut() = unit.sub_state.clone();
        }
        *imp.unit.borrow_mut() = unit;

        if desc_changed || act_changed || sub_changed {
            self.emit_by_name::<()>("updated", &[]);
            true
        } else {
            false
        }
    }

    pub fn id(&self) -> String {
        self.imp().id.borrow().clone()
    }

    pub fn description(&self) -> String {
        self.imp().description.borrow().clone()
    }

    pub fn active_state(&self) -> String {
        self.imp().active_state.borrow().clone()
    }

    pub fn sub_state(&self) -> String {
        self.imp().sub_state.borrow().clone()
    }

    pub fn unit(&self) -> ServiceUnit {
        self.imp().unit.borrow().clone()
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum FilterStatus {
    All,
    Running,
    Stopped,
    Failed,
}

#[derive(Clone, Copy)]
enum ServiceAction {
    Start,
    Stop,
    Restart,
}

#[derive(Clone)]
struct ReloadContext {
    store: gio::ListStore,
    h1: Label,
    filter: CustomFilter,
    selection: SingleSelection,
    scrolled: ScrolledWindow,
    selected_service: Rc<RefCell<Option<ServiceUnit>>>,
    btn_start: Button,
    btn_stop: Button,
    btn_restart: Button,
    btn_details: Button,
}

fn attach_service_row_updater<F>(factory: &SignalListItemFactory, apply: F)
where
    F: Fn(&gtk4::ListItem, &ServiceRowObject) + Clone + 'static,
{
    let handlers: Rc<RefCell<HashMap<usize, (ServiceRowObject, glib::SignalHandlerId)>>> =
        Rc::new(RefCell::new(HashMap::new()));

    let h_bind = handlers.clone();
    factory.connect_bind(move |_, list_item| {
        let Some(item) = list_item.downcast_ref::<gtk4::ListItem>() else {
            return;
        };
        let Some(row) = item.item().and_downcast::<ServiceRowObject>() else {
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
                if let Ok(r) = val.get::<ServiceRowObject>() {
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

fn apply_state_css_class(widget: &impl IsA<gtk4::Widget>, active_state: &str) {
    widget.remove_css_class("success");
    widget.remove_css_class("error");
    widget.remove_css_class("dim-label");
    match active_state {
        "active" => widget.add_css_class("success"),
        "failed" => widget.add_css_class("error"),
        _ => widget.add_css_class("dim-label"),
    }
}

#[allow(dead_code)]
pub struct ServicesPage {
    container: Box,
    h1_label: Label,
    search_entry: SearchEntry,
    list_store: gio::ListStore,
    selection_model: SingleSelection,
    selected_service: Rc<RefCell<Option<ServiceUnit>>>,
    current_filter: Rc<RefCell<FilterStatus>>,

    btn_start: Button,
    btn_stop: Button,
    btn_restart: Button,
    btn_details: Button,
    btn_refresh: Button,
}

impl ServicesPage {
    pub fn new() -> Self {
        let container = Box::new(Orientation::Vertical, 12);
        container.set_vexpand(true);
        container.set_hexpand(true);
        container.set_margin_start(20);
        container.set_margin_end(20);
        container.set_margin_top(16);
        container.set_margin_bottom(16);

        // 1. Cabeçalho e Filtros agrupados com .linked
        let top_box = Box::new(Orientation::Horizontal, 16);

        let count_box = Box::new(Orientation::Vertical, 6);
        count_box.set_hexpand(true);

        let h1_label = Label::new(Some("Serviços"));
        h1_label.add_css_class("title-3");
        h1_label.set_halign(gtk4::Align::Start);

        let filter_buttons = Box::new(Orientation::Horizontal, 0);
        filter_buttons.add_css_class("linked");
        filter_buttons.set_halign(gtk4::Align::Start);

        let btn_filter_all = ToggleButton::with_label("Todos");
        let btn_filter_running = ToggleButton::with_label("Em execução");
        let btn_filter_stopped = ToggleButton::with_label("Parados");
        let btn_filter_failed = ToggleButton::with_label("Com falha");

        btn_filter_running.set_group(Some(&btn_filter_all));
        btn_filter_stopped.set_group(Some(&btn_filter_all));
        btn_filter_failed.set_group(Some(&btn_filter_all));
        btn_filter_all.set_active(true);

        filter_buttons.append(&btn_filter_all);
        filter_buttons.append(&btn_filter_running);
        filter_buttons.append(&btn_filter_stopped);
        filter_buttons.append(&btn_filter_failed);

        count_box.append(&h1_label);
        count_box.append(&filter_buttons);

        let search_entry = SearchEntry::new();
        search_entry.set_placeholder_text(Some("Buscar serviços..."));
        search_entry.set_width_request(240);
        search_entry.set_valign(gtk4::Align::Center);

        let btn_refresh = Button::from_icon_name("view-refresh-symbolic");
        btn_refresh.set_tooltip_text(Some("Recarregar serviços"));
        btn_refresh.set_valign(gtk4::Align::Center);

        top_box.append(&count_box);
        top_box.append(&search_entry);
        top_box.append(&btn_refresh);
        container.append(&top_box);

        // 2. Modelo de Dados e Filtro
        let list_store = gio::ListStore::new::<ServiceRowObject>();
        let current_filter = Rc::new(RefCell::new(FilterStatus::All));

        let cur_filter_clone = current_filter.clone();
        let search_clone = search_entry.clone();

        let custom_filter = CustomFilter::new(move |obj| {
            let Some(row) = obj.downcast_ref::<ServiceRowObject>() else {
                return false;
            };
            let status = *cur_filter_clone.borrow();
            let act = row.active_state();

            let matches_status = match status {
                FilterStatus::All => true,
                FilterStatus::Running => act == "active",
                FilterStatus::Stopped => act == "inactive",
                FilterStatus::Failed => act == "failed",
            };

            if !matches_status {
                return false;
            }

            let query = search_clone.text().to_lowercase();
            if query.is_empty() {
                return true;
            }

            let id = row.id().to_lowercase();
            let desc = row.description().to_lowercase();
            id.contains(&query) || desc.contains(&query)
        });

        let filter_model = FilterListModel::new(Some(list_store.clone()), Some(custom_filter.clone()));
        let selection_model = SingleSelection::new(Some(filter_model));
        selection_model.set_autoselect(false);
        selection_model.set_can_unselect(true);

        // Conectar botões de filtro
        let connect_filter_btn = |btn: &ToggleButton, status: FilterStatus| {
            let cf = custom_filter.clone();
            let cur = current_filter.clone();
            btn.connect_toggled(move |b| {
                if b.is_active() {
                    *cur.borrow_mut() = status;
                    cf.changed(gtk4::FilterChange::Different);
                }
            });
        };

        connect_filter_btn(&btn_filter_all, FilterStatus::All);
        connect_filter_btn(&btn_filter_running, FilterStatus::Running);
        connect_filter_btn(&btn_filter_stopped, FilterStatus::Stopped);
        connect_filter_btn(&btn_filter_failed, FilterStatus::Failed);

        let cf_srch = custom_filter.clone();
        search_entry.connect_search_changed(move |_| {
            cf_srch.changed(gtk4::FilterChange::Different);
        });

        // 3. Tabela ColumnView
        let column_view = ColumnView::new(Some(selection_model.clone()));
        column_view.add_css_class("data-table");
        column_view.set_vexpand(true);
        column_view.set_hexpand(true);

        // Coluna 1: Nome da Unidade
        let col_id_factory = SignalListItemFactory::new();
        col_id_factory.connect_setup(|_, list_item| {
            let Some(item) = list_item.downcast_ref::<gtk4::ListItem>() else {
                return;
            };
            let hbox = Box::new(Orientation::Horizontal, 8);
            let img = Image::from_icon_name("system-run-symbolic");
            img.set_pixel_size(16);
            let lbl = Label::new(None);
            lbl.set_halign(gtk4::Align::Start);
            lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
            hbox.append(&img);
            hbox.append(&lbl);
            item.set_child(Some(&hbox));
        });
        attach_service_row_updater(&col_id_factory, |item, row| {
            let Some(hbox) = item.child().and_downcast::<Box>() else {
                return;
            };
            let Some(lbl) = hbox.last_child().and_downcast::<Label>() else {
                return;
            };
            let Some(img) = hbox.first_child().and_downcast::<Image>() else {
                return;
            };

            let state = row.active_state();
            let icon = if state == "active" {
                "emblem-ok-symbolic"
            } else if state == "failed" {
                "dialog-error-symbolic"
            } else {
                "media-playback-stop-symbolic"
            };
            if img.icon_name().as_deref() != Some(icon) {
                img.set_icon_name(Some(icon));
            }
            apply_state_css_class(&img, &state);
            set_label_if_changed(&lbl, &row.id());
        });
        let col_id = ColumnViewColumn::new(Some("Nome da Unidade"), Some(col_id_factory));
        col_id.set_expand(true);
        col_id.set_resizable(true);
        column_view.append_column(&col_id);

        // Coluna 2: Descrição
        let col_desc_factory = SignalListItemFactory::new();
        col_desc_factory.connect_setup(|_, list_item| {
            let Some(item) = list_item.downcast_ref::<gtk4::ListItem>() else {
                return;
            };
            let lbl = Label::new(None);
            lbl.set_halign(gtk4::Align::Start);
            lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
            item.set_child(Some(&lbl));
        });
        attach_service_row_updater(&col_desc_factory, |item, row| {
            let Some(lbl) = item.child().and_downcast::<Label>() else {
                return;
            };
            set_label_if_changed(&lbl, &row.description());
        });
        let col_desc = ColumnViewColumn::new(Some("Descrição"), Some(col_desc_factory));
        col_desc.set_expand(true);
        col_desc.set_resizable(true);
        column_view.append_column(&col_desc);

        // Coluna 3: Status com cor dinâmica (.success, .error, .dim-label)
        let col_stat_factory = SignalListItemFactory::new();
        col_stat_factory.connect_setup(|_, list_item| {
            let Some(item) = list_item.downcast_ref::<gtk4::ListItem>() else {
                return;
            };
            let lbl = Label::new(None);
            lbl.set_halign(gtk4::Align::Start);
            lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
            item.set_child(Some(&lbl));
        });
        attach_service_row_updater(&col_stat_factory, |item, row| {
            let Some(lbl) = item.child().and_downcast::<Label>() else {
                return;
            };
            let state = row.active_state();
            apply_state_css_class(&lbl, &state);
            set_label_if_changed(&lbl, &format!("{} ({})", state, row.sub_state()));
        });
        let col_stat = ColumnViewColumn::new(Some("Status"), Some(col_stat_factory));
        col_stat.set_fixed_width(150);
        column_view.append_column(&col_stat);

        let scrolled = ScrolledWindow::new();
        scrolled.set_vexpand(true);
        scrolled.set_hexpand(true);
        scrolled.set_min_content_height(350);
        scrolled.set_hscrollbar_policy(gtk4::PolicyType::Automatic);
        scrolled.set_vscrollbar_policy(gtk4::PolicyType::Automatic);
        scrolled.set_child(Some(&column_view));
        container.append(&scrolled);

        // Separador acima da barra de ações inferior
        container.append(&Separator::new(Orientation::Horizontal));

        // 4. Barra de Ações
        let action_bar = Box::new(Orientation::Horizontal, 8);

        let btn_start = create_icon_button("media-playback-start-symbolic", "Iniciar");
        btn_start.add_css_class("suggested-action");
        btn_start.set_sensitive(false);

        let btn_stop = create_icon_button("media-playback-stop-symbolic", "Parar");
        btn_stop.add_css_class("destructive-action");
        btn_stop.set_sensitive(false);

        let btn_restart = create_icon_button("view-refresh-symbolic", "Reiniciar");
        btn_restart.add_css_class("flat");
        btn_restart.set_sensitive(false);

        let btn_details = create_icon_button("dialog-information-symbolic", "Detalhes do Serviço");
        btn_details.add_css_class("flat");
        btn_details.set_sensitive(false);

        action_bar.append(&btn_start);
        action_bar.append(&btn_stop);
        action_bar.append(&btn_restart);
        action_bar.append(&btn_details);
        container.append(&action_bar);

        let selected_service = Rc::new(RefCell::new(None));

        let sel_srv_clone = selected_service.clone();
        let b_start = btn_start.clone();
        let b_stop = btn_stop.clone();
        let b_rest = btn_restart.clone();
        let b_det = btn_details.clone();

        selection_model.connect_selected_item_notify(move |sel| {
            if let Some(obj) = sel.selected_item() {
                if let Ok(row) = obj.downcast::<ServiceRowObject>() {
                    let u = row.unit();
                    let active_state = u.active_state.clone();
                    *sel_srv_clone.borrow_mut() = Some(u);
                    b_restart_handle(&b_start, &b_stop, &b_rest, &active_state);
                    b_det.set_sensitive(true);
                    return;
                }
            }
            *sel_srv_clone.borrow_mut() = None;
            b_start.set_sensitive(false);
            b_stop.set_sensitive(false);
            b_rest.set_sensitive(false);
            b_det.set_sensitive(false);
        });

        let reload_ctx = ReloadContext {
            store: list_store.clone(),
            h1: h1_label.clone(),
            filter: custom_filter,
            selection: selection_model.clone(),
            scrolled,
            selected_service: selected_service.clone(),
            btn_start: btn_start.clone(),
            btn_stop: btn_stop.clone(),
            btn_restart: btn_restart.clone(),
            btn_details: btn_details.clone(),
        };

        // Ações de Iniciar, Parar e Reiniciar com reload automático na thread principal após concluir
        let connect_action = |btn: &Button, action: ServiceAction| {
            let ctx = reload_ctx.clone();
            btn.connect_clicked(move |_| {
                let Some(ref s) = *ctx.selected_service.borrow() else {
                    return;
                };
                let id = s.id.clone();

                ctx.btn_start.set_sensitive(false);
                ctx.btn_stop.set_sensitive(false);
                ctx.btn_restart.set_sensitive(false);

                let (tx, rx) = async_channel::bounded::<()>(1);
                std::thread::spawn(move || {
                    let _ = match action {
                        ServiceAction::Start => SystemdService::start_service(&id),
                        ServiceAction::Stop => SystemdService::stop_service(&id),
                        ServiceAction::Restart => SystemdService::restart_service(&id),
                    };
                    let _ = tx.send_blocking(());
                });

                let ctx_reload = ctx.clone();
                glib::spawn_future_local(async move {
                    let _ = rx.recv().await;
                    Self::reload_services(ctx_reload);
                });
            });
        };

        connect_action(&btn_start, ServiceAction::Start);
        connect_action(&btn_stop, ServiceAction::Stop);
        connect_action(&btn_restart, ServiceAction::Restart);

        let sel_det = selected_service.clone();
        let root_box = container.clone();
        btn_details.connect_clicked(move |_| {
            if let Some(ref s) = *sel_det.borrow() {
                if let Some(root) = root_box.root() {
                    if let Ok(win) = root.downcast::<gtk4::Window>() {
                        show_service_details(&win, s);
                    }
                }
            }
        });

        let ctx_refresh = reload_ctx.clone();
        btn_refresh.connect_clicked(move |_| {
            Self::reload_services(ctx_refresh.clone());
        });

        // Carga inicial assíncrona
        Self::reload_services(reload_ctx);

        Self {
            container,
            h1_label,
            search_entry,
            list_store,
            selection_model,
            selected_service,
            current_filter,
            btn_start,
            btn_stop,
            btn_restart,
            btn_details,
            btn_refresh,
        }
    }

    pub fn widget(&self) -> &Box {
        &self.container
    }

    fn reload_services(ctx: ReloadContext) {
        glib::spawn_future_local(async move {
            match SystemdService::list_services().await {
                Ok(services) => {
                    let total = services.len();
                    let running = services.iter().filter(|s| s.active_state == "active").count();
                    let failed = services.iter().filter(|s| s.active_state == "failed").count();

                    set_label_if_changed(
                        &ctx.h1,
                        &format!("{} Serviços ({} em execução, {} com falha)", total, running, failed),
                    );

                    let selected_id = ctx
                        .selection
                        .selected_item()
                        .and_downcast::<ServiceRowObject>()
                        .map(|r| r.id());
                    let vadj = ctx.scrolled.vadjustment();
                    let saved_scroll = vadj.value();

                    let mut incoming: HashMap<String, ServiceUnit> =
                        services.iter().cloned().map(|s| (s.id.clone(), s)).collect();
                    let mut any_changed = false;

                    for i in (0..ctx.store.n_items()).rev() {
                        if let Some(obj) = ctx.store.item(i) {
                            if let Ok(row) = obj.downcast::<ServiceRowObject>() {
                                if let Some(unit) = incoming.remove(&row.id()) {
                                    any_changed |= row.update(unit);
                                } else {
                                    ctx.store.remove(i);
                                }
                            }
                        }
                    }

                    if !incoming.is_empty() {
                        let new_rows: Vec<ServiceRowObject> = services
                            .into_iter()
                            .filter(|s| incoming.contains_key(&s.id))
                            .map(ServiceRowObject::new)
                            .collect();
                        ctx.store.splice(ctx.store.n_items(), 0, &new_rows);
                    }

                    if any_changed {
                        ctx.filter.changed(gtk4::FilterChange::Different);
                    }

                    if let Some(id) = selected_id {
                        let cur_id = ctx
                            .selection
                            .selected_item()
                            .and_downcast::<ServiceRowObject>()
                            .map(|r| r.id());
                        if cur_id.as_deref() != Some(&id) {
                            for pos in 0..ctx.selection.n_items() {
                                if let Some(obj) = ctx.selection.item(pos) {
                                    if let Ok(row) = obj.downcast::<ServiceRowObject>() {
                                        if row.id() == id {
                                            ctx.selection.set_selected(pos);
                                            break;
                                        }
                                    }
                                }
                            }
                        }
                    }

                    // Sincronizar estado dos botões com a seleção atualizada
                    if let Some(row) = ctx
                        .selection
                        .selected_item()
                        .and_downcast::<ServiceRowObject>()
                    {
                        let u = row.unit();
                        let state = u.active_state.clone();
                        *ctx.selected_service.borrow_mut() = Some(u);
                        b_restart_handle(&ctx.btn_start, &ctx.btn_stop, &ctx.btn_restart, &state);
                        ctx.btn_details.set_sensitive(true);
                    } else {
                        *ctx.selected_service.borrow_mut() = None;
                        ctx.btn_start.set_sensitive(false);
                        ctx.btn_stop.set_sensitive(false);
                        ctx.btn_restart.set_sensitive(false);
                        ctx.btn_details.set_sensitive(false);
                    }

                    if saved_scroll > 0.0 {
                        let max_scroll = (vadj.upper() - vadj.page_size()).max(0.0);
                        vadj.set_value(saved_scroll.min(max_scroll));
                    }
                }
                Err(_) => {
                    ctx.store.remove_all();
                    set_label_if_changed(
                        &ctx.h1,
                        "Serviços (systemd indisponível neste sistema)",
                    );
                    *ctx.selected_service.borrow_mut() = None;
                    ctx.btn_start.set_sensitive(false);
                    ctx.btn_stop.set_sensitive(false);
                    ctx.btn_restart.set_sensitive(false);
                    ctx.btn_details.set_sensitive(false);
                }
            }
        });
    }
}

fn b_restart_handle(b_start: &Button, b_stop: &Button, b_rest: &Button, active_state: &str) {
    if active_state == "active" {
        b_start.set_sensitive(false);
        b_stop.set_sensitive(true);
        b_rest.set_sensitive(true);
    } else {
        b_start.set_sensitive(true);
        b_stop.set_sensitive(false);
        b_rest.set_sensitive(false);
    }
}
