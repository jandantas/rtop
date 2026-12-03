pub mod details_dialog;

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::OnceLock;
use gtk4::prelude::*;
use gtk4::{
    Box, ColumnView, ColumnViewColumn, CustomFilter, CustomSorter, FilterListModel, Image,
    Label, Orientation, ScrolledWindow, SearchEntry, Separator, SignalListItemFactory,
    SingleSelection, SortListModel,
};
use glib::subclass::prelude::*;
use glib::subclass::Signal;
use glib::Object;

use crate::models::ProcessInfo;
use crate::telemetry::process::ProcessCollector;
use crate::ui::pages::{attach_row_updater, create_icon_button, set_label_if_changed};
use crate::ui::utils::{format_bytes, format_rate_bytes};
use details_dialog::show_process_details;

mod imp {
    use super::*;
    use std::cell::RefCell;

    #[derive(Default)]
    pub struct ProcessRowObject {
        pub info: RefCell<ProcessInfo>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for ProcessRowObject {
        const NAME: &'static str = "RtopProcessRowObject";
        type Type = super::ProcessRowObject;
        type ParentType = glib::Object;
    }

    impl ObjectImpl for ProcessRowObject {
        fn signals() -> &'static [Signal] {
            static SIGNALS: OnceLock<Vec<Signal>> = OnceLock::new();
            SIGNALS.get_or_init(|| vec![Signal::builder("updated").build()])
        }
    }
}

glib::wrapper! {
    pub struct ProcessRowObject(ObjectSubclass<imp::ProcessRowObject>);
}

impl ProcessRowObject {
    pub fn new(info: ProcessInfo) -> Self {
        let obj: Self = Object::builder().build();
        *obj.imp().info.borrow_mut() = info;
        obj
    }

    /// Atualiza o item in-place e retorna `(sort_changed, filter_changed)`.
    pub fn update(&self, info: &ProcessInfo) -> (bool, bool) {
        let (name_changed, app_changed, cpu_changed, mem_changed, any_changed) = {
            let mut cur = self.imp().info.borrow_mut();
            let old_disk = cur.disk_read_bytes_per_sec + cur.disk_write_bytes_per_sec;
            let new_disk = info.disk_read_bytes_per_sec + info.disk_write_bytes_per_sec;

            let name_changed = cur.name != info.name;
            let user_changed = cur.user != info.user;
            let app_changed = cur.is_app != info.is_app;
            let cpu_changed = (cur.cpu_percent - info.cpu_percent).abs() > 0.01;
            let mem_changed = cur.memory_rss_bytes != info.memory_rss_bytes;
            let disk_changed = (old_disk - new_disk).abs() > 1.0;

            if name_changed {
                cur.name.clone_from(&info.name);
            }
            if user_changed {
                cur.user = info.user.clone();
            }
            cur.ppid = info.ppid;
            cur.cmdline = info.cmdline.clone();
            cur.exe_path = info.exe_path.clone();
            cur.status = info.status;
            cur.cpu_percent = info.cpu_percent;
            cur.memory_rss_bytes = info.memory_rss_bytes;
            cur.disk_read_bytes_per_sec = info.disk_read_bytes_per_sec;
            cur.disk_write_bytes_per_sec = info.disk_write_bytes_per_sec;
            cur.threads = info.threads;
            cur.is_app = info.is_app;

            let any = name_changed || user_changed || app_changed || cpu_changed || mem_changed || disk_changed;
            (name_changed, app_changed, cpu_changed, mem_changed, any)
        };

        if any_changed {
            self.emit_by_name::<()>("updated", &[]);
        }

        (app_changed || cpu_changed || mem_changed, name_changed)
    }

    pub fn with_info<R>(&self, f: impl FnOnce(&ProcessInfo) -> R) -> R {
        f(&self.imp().info.borrow())
    }

    pub fn pid(&self) -> u32 {
        self.imp().info.borrow().pid
    }

    pub fn cpu_percent(&self) -> f64 {
        self.imp().info.borrow().cpu_percent
    }

    pub fn memory_rss(&self) -> u64 {
        self.imp().info.borrow().memory_rss_bytes
    }

    pub fn disk_rate(&self) -> f64 {
        let info = self.imp().info.borrow();
        info.disk_read_bytes_per_sec + info.disk_write_bytes_per_sec
    }

    pub fn is_app(&self) -> bool {
        self.imp().info.borrow().is_app
    }

    pub fn info(&self) -> ProcessInfo {
        self.imp().info.borrow().clone()
    }
}

pub struct AppsPage {
    container: Box,
    search_entry: SearchEntry,
    h1_label: Label,
    h2_label: Label,
    list_store: gio::ListStore,
    custom_filter: CustomFilter,
    sorter: CustomSorter,
    selection_model: SingleSelection,
    scrolled: ScrolledWindow,
    selected_proc: Rc<RefCell<Option<ProcessInfo>>>,
}

impl AppsPage {
    pub fn new() -> Self {
        let container = Box::new(Orientation::Vertical, 12);
        container.set_vexpand(true);
        container.set_hexpand(true);
        container.set_margin_start(20);
        container.set_margin_end(20);
        container.set_margin_top(16);
        container.set_margin_bottom(16);

        // 1. Cabeçalho com Busca e Contadores
        let top_box = Box::new(Orientation::Horizontal, 16);

        let count_box = Box::new(Orientation::Vertical, 2);
        count_box.set_hexpand(true);

        let h1_label = Label::new(Some("0 Aplicativos"));
        h1_label.add_css_class("title-3");
        h1_label.set_halign(gtk4::Align::Start);

        let h2_label = Label::new(Some("0 Processos em segundo plano"));
        h2_label.add_css_class("caption");
        h2_label.add_css_class("dim-label");
        h2_label.set_halign(gtk4::Align::Start);

        count_box.append(&h1_label);
        count_box.append(&h2_label);

        let search_entry = SearchEntry::new();
        search_entry.set_placeholder_text(Some("Buscar por nome ou PID..."));
        search_entry.set_width_request(280);
        search_entry.set_valign(gtk4::Align::Center);

        top_box.append(&count_box);
        top_box.append(&search_entry);
        container.append(&top_box);

        // 2. Modelo de Dados para Tabela
        let list_store = gio::ListStore::new::<ProcessRowObject>();

        // Filtro de Busca (pré-computa query em minúsculas uma vez por alteração)
        let query_lower = Rc::new(RefCell::new(String::new()));
        let query_filter = query_lower.clone();
        let custom_filter = CustomFilter::new(move |obj| {
            let Some(row) = obj.downcast_ref::<ProcessRowObject>() else {
                return false;
            };
            let q = query_filter.borrow();
            if q.is_empty() {
                return true;
            }
            row.with_info(|info| {
                let matches_name = info.name.to_lowercase().contains(q.as_str());
                if matches_name {
                    return true;
                }
                let pid = info.pid.to_string();
                pid.contains(q.as_str())
            })
        });

        let filter_clone = custom_filter.clone();
        let query_cb = query_lower;
        search_entry.connect_search_changed(move |entry| {
            *query_cb.borrow_mut() = entry.text().to_lowercase();
            filter_clone.changed(gtk4::FilterChange::Different);
        });

        let filter_model = FilterListModel::new(Some(list_store.clone()), Some(custom_filter.clone()));

        // Sorter por Apps primeiro, depois CPU decrescente, desempate por RAM decrescente e PID crescente
        let sorter = CustomSorter::new(|a, b| {
            let (Some(ra), Some(rb)) = (
                a.downcast_ref::<ProcessRowObject>(),
                b.downcast_ref::<ProcessRowObject>(),
            ) else {
                return gtk4::Ordering::Equal;
            };

            let app_cmp = rb.is_app().cmp(&ra.is_app());
            if app_cmp != std::cmp::Ordering::Equal {
                return app_cmp.into();
            }

            let norm_cpu = |c: f64| -> f64 {
                if c.is_finite() && c > 0.05 {
                    c
                } else {
                    0.0
                }
            };
            let ca = norm_cpu(ra.cpu_percent());
            let cb = norm_cpu(rb.cpu_percent());
            let cpu_cmp = cb.total_cmp(&ca);
            if cpu_cmp != std::cmp::Ordering::Equal {
                return cpu_cmp.into();
            }

            let mem_cmp = rb.memory_rss().cmp(&ra.memory_rss());
            if mem_cmp != std::cmp::Ordering::Equal {
                return mem_cmp.into();
            }

            ra.pid().cmp(&rb.pid()).into()
        });

        let sort_model = SortListModel::new(Some(filter_model), Some(sorter.clone()));
        let selection_model = SingleSelection::new(Some(sort_model));
        selection_model.set_autoselect(false);
        selection_model.set_can_unselect(true);

        // 3. Tabela de Processos (ColumnView)
        let column_view = ColumnView::new(Some(selection_model.clone()));
        column_view.add_css_class("data-table");
        column_view.set_vexpand(true);
        column_view.set_hexpand(true);

        // Coluna 1: Nome
        let col_name_factory = SignalListItemFactory::new();
        col_name_factory.connect_setup(|_, list_item| {
            let Some(item) = list_item.downcast_ref::<gtk4::ListItem>() else {
                return;
            };
            let hbox = Box::new(Orientation::Horizontal, 8);
            let img = Image::from_icon_name("application-x-executable");
            img.set_pixel_size(18);
            let lbl = Label::new(None);
            lbl.set_halign(gtk4::Align::Start);
            lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
            hbox.append(&img);
            hbox.append(&lbl);
            item.set_child(Some(&hbox));
        });
        attach_row_updater(&col_name_factory, |item, row: &ProcessRowObject| {
            let Some(hbox) = item.child().and_downcast::<Box>() else {
                return;
            };
            let Some(lbl) = hbox.last_child().and_downcast::<Label>() else {
                return;
            };
            let Some(img) = hbox.first_child().and_downcast::<Image>() else {
                return;
            };

            row.with_info(|info| {
                let icon = if info.is_app {
                    "application-x-executable"
                } else {
                    "system-run-symbolic"
                };
                if img.icon_name().as_deref() != Some(icon) {
                    img.set_icon_name(Some(icon));
                }
                set_label_if_changed(&lbl, &info.name);
            });
        });
        let col_name = ColumnViewColumn::new(Some("Nome"), Some(col_name_factory));
        col_name.set_expand(true);
        col_name.set_resizable(true);
        column_view.append_column(&col_name);

        // Coluna 2: PID
        let col_pid_factory = SignalListItemFactory::new();
        col_pid_factory.connect_setup(|_, list_item| {
            let Some(item) = list_item.downcast_ref::<gtk4::ListItem>() else {
                return;
            };
            let lbl = Label::new(None);
            lbl.set_halign(gtk4::Align::End);
            lbl.add_css_class("numeric");
            item.set_child(Some(&lbl));
        });
        attach_row_updater(&col_pid_factory, |item, row: &ProcessRowObject| {
            let Some(lbl) = item.child().and_downcast::<Label>() else {
                return;
            };
            set_label_if_changed(&lbl, &row.pid().to_string());
        });
        let col_pid = ColumnViewColumn::new(Some("PID"), Some(col_pid_factory));
        col_pid.set_fixed_width(75);
        column_view.append_column(&col_pid);

        // Coluna 3: CPU (%)
        let col_cpu_factory = SignalListItemFactory::new();
        col_cpu_factory.connect_setup(|_, list_item| {
            let Some(item) = list_item.downcast_ref::<gtk4::ListItem>() else {
                return;
            };
            let lbl = Label::new(None);
            lbl.set_halign(gtk4::Align::End);
            lbl.add_css_class("numeric");
            item.set_child(Some(&lbl));
        });
        attach_row_updater(&col_cpu_factory, |item, row: &ProcessRowObject| {
            let Some(lbl) = item.child().and_downcast::<Label>() else {
                return;
            };
            let cpu = row.cpu_percent();
            if cpu.is_finite() && cpu > 0.05 {
                set_label_if_changed(&lbl, &format!("{:.1}%", cpu));
            } else {
                set_label_if_changed(&lbl, "0%");
            }
        });
        let col_cpu = ColumnViewColumn::new(Some("CPU"), Some(col_cpu_factory));
        col_cpu.set_fixed_width(85);
        column_view.append_column(&col_cpu);

        // Coluna 4: Memória
        let col_mem_factory = SignalListItemFactory::new();
        col_mem_factory.connect_setup(|_, list_item| {
            let Some(item) = list_item.downcast_ref::<gtk4::ListItem>() else {
                return;
            };
            let lbl = Label::new(None);
            lbl.set_halign(gtk4::Align::End);
            lbl.add_css_class("numeric");
            item.set_child(Some(&lbl));
        });
        attach_row_updater(&col_mem_factory, |item, row: &ProcessRowObject| {
            let Some(lbl) = item.child().and_downcast::<Label>() else {
                return;
            };
            set_label_if_changed(&lbl, &format_bytes(row.memory_rss()));
        });
        let col_mem = ColumnViewColumn::new(Some("Memória"), Some(col_mem_factory));
        col_mem.set_fixed_width(100);
        column_view.append_column(&col_mem);

        // Coluna 5: Disco
        let col_disk_factory = SignalListItemFactory::new();
        col_disk_factory.connect_setup(|_, list_item| {
            let Some(item) = list_item.downcast_ref::<gtk4::ListItem>() else {
                return;
            };
            let lbl = Label::new(None);
            lbl.set_halign(gtk4::Align::End);
            lbl.add_css_class("numeric");
            item.set_child(Some(&lbl));
        });
        attach_row_updater(&col_disk_factory, |item, row: &ProcessRowObject| {
            let Some(lbl) = item.child().and_downcast::<Label>() else {
                return;
            };
            set_label_if_changed(&lbl, &format_rate_bytes(row.disk_rate()));
        });
        let col_disk = ColumnViewColumn::new(Some("Disco"), Some(col_disk_factory));
        col_disk.set_fixed_width(95);
        column_view.append_column(&col_disk);

        // Coluna 6: Usuário
        let col_user_factory = SignalListItemFactory::new();
        col_user_factory.connect_setup(|_, list_item| {
            let Some(item) = list_item.downcast_ref::<gtk4::ListItem>() else {
                return;
            };
            let lbl = Label::new(None);
            lbl.set_halign(gtk4::Align::Start);
            lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
            item.set_child(Some(&lbl));
        });
        attach_row_updater(&col_user_factory, |item, row: &ProcessRowObject| {
            let Some(lbl) = item.child().and_downcast::<Label>() else {
                return;
            };
            row.with_info(|info| {
                set_label_if_changed(&lbl, &info.user);
            });
        });
        let col_user = ColumnViewColumn::new(Some("Usuário"), Some(col_user_factory));
        col_user.set_fixed_width(100);
        column_view.append_column(&col_user);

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

        // 4. Barra Inferior de Ações
        let action_bar = Box::new(Orientation::Horizontal, 8);

        let btn_terminate = create_icon_button("process-stop-symbolic", "Finalizar Tarefa");
        btn_terminate.add_css_class("suggested-action");
        btn_terminate.set_sensitive(false);

        let btn_kill = create_icon_button("edit-delete-symbolic", "Forçar Encerramento");
        btn_kill.add_css_class("destructive-action");
        btn_kill.set_sensitive(false);

        let btn_details = create_icon_button("dialog-information-symbolic", "Detalhes do Processo");
        btn_details.add_css_class("flat");
        btn_details.set_sensitive(false);

        action_bar.append(&btn_terminate);
        action_bar.append(&btn_kill);
        action_bar.append(&btn_details);
        container.append(&action_bar);

        let selected_proc = Rc::new(RefCell::new(None));

        // Sincronizar seleção
        let sel_proc_clone = selected_proc.clone();
        let b_term = btn_terminate.clone();
        let b_kill = btn_kill.clone();
        let b_det = btn_details.clone();

        selection_model.connect_selected_item_notify(move |sel| {
            if let Some(obj) = sel.selected_item() {
                if let Ok(row) = obj.downcast::<ProcessRowObject>() {
                    let info = row.info();
                    *sel_proc_clone.borrow_mut() = Some(info);
                    b_term.set_sensitive(true);
                    b_kill.set_sensitive(true);
                    b_det.set_sensitive(true);
                    return;
                }
            }
            *sel_proc_clone.borrow_mut() = None;
            b_term.set_sensitive(false);
            b_kill.set_sensitive(false);
            b_det.set_sensitive(false);
        });

        // Ação Finalizar Tarefa (SIGTERM)
        let sel_proc_term = selected_proc.clone();
        btn_terminate.connect_clicked(move |_| {
            if let Some(ref p) = *sel_proc_term.borrow() {
                let _ = ProcessCollector::terminate(p.pid);
            }
        });

        // Ação Forçar Encerramento (SIGKILL)
        let sel_proc_kill = selected_proc.clone();
        btn_kill.connect_clicked(move |_| {
            if let Some(ref p) = *sel_proc_kill.borrow() {
                let _ = ProcessCollector::kill(p.pid);
            }
        });

        // Ação Detalhes
        let sel_proc_det = selected_proc.clone();
        let root_box = container.clone();
        btn_details.connect_clicked(move |_| {
            if let Some(ref p) = *sel_proc_det.borrow() {
                if let Some(root) = root_box.root() {
                    if let Ok(win) = root.downcast::<gtk4::Window>() {
                        show_process_details(&win, p);
                    }
                }
            }
        });

        Self {
            container,
            search_entry,
            h1_label,
            h2_label,
            list_store,
            custom_filter,
            sorter,
            selection_model,
            scrolled,
            selected_proc,
        }
    }

    pub fn widget(&self) -> &Box {
        &self.container
    }

    pub fn update_processes(&self, procs: &[ProcessInfo]) {
        let mut app_count = 0;
        let mut bg_count = 0;

        for p in procs {
            if p.is_app {
                app_count += 1;
            } else {
                bg_count += 1;
            }
        }

        set_label_if_changed(&self.h1_label, &format!("{} Aplicativos", app_count));
        set_label_if_changed(&self.h2_label, &format!("{} Processos em segundo plano", bg_count));

        // Preservar seleção e posição de rolagem antes da atualização incremental
        let selected_pid = self
            .selection_model
            .selected_item()
            .and_downcast::<ProcessRowObject>()
            .map(|r| r.pid());
        let vadj = self.scrolled.vadjustment();
        let saved_scroll = vadj.value();

        let mut incoming: HashMap<u32, &ProcessInfo> = procs.iter().map(|p| (p.pid, p)).collect();
        let mut any_sort_changed = false;
        let mut any_filter_changed = false;

        // 1. Atualizar existentes in-place e remover processos encerrados (de trás para frente)
        let n_items = self.list_store.n_items();
        for i in (0..n_items).rev() {
            if let Some(obj) = self.list_store.item(i) {
                if let Ok(row) = obj.downcast::<ProcessRowObject>() {
                    if let Some(info) = incoming.remove(&row.pid()) {
                        let (s_chg, f_chg) = row.update(info);
                        any_sort_changed |= s_chg;
                        any_filter_changed |= f_chg;
                    } else {
                        self.list_store.remove(i);
                    }
                }
            }
        }

        // 2. Inserir apenas novos processos
        if !incoming.is_empty() {
            let new_rows: Vec<ProcessRowObject> = procs
                .iter()
                .filter(|p| incoming.contains_key(&p.pid))
                .map(|p| ProcessRowObject::new(p.clone()))
                .collect();
            self.list_store.splice(self.list_store.n_items(), 0, &new_rows);
        }

        // 3. Reaplicar filtro/ordenação apenas quando necessário
        if any_filter_changed && !self.search_entry.text().is_empty() {
            self.custom_filter.changed(gtk4::FilterChange::Different);
        }
        if any_sort_changed {
            self.sorter.changed(gtk4::SorterChange::Different);
        }

        // 4. Restaurar seleção por PID (caso o item tenha mudado de posição)
        if let Some(pid) = selected_pid {
            let current_sel_pid = self
                .selection_model
                .selected_item()
                .and_downcast::<ProcessRowObject>()
                .map(|r| r.pid());

            if current_sel_pid != Some(pid) {
                let total_visible = self.selection_model.n_items();
                for pos in 0..total_visible {
                    if let Some(obj) = self.selection_model.item(pos) {
                        if let Ok(row) = obj.downcast::<ProcessRowObject>() {
                            if row.pid() == pid {
                                self.selection_model.set_selected(pos);
                                break;
                            }
                        }
                    }
                }
            }

            if let Some(obj) = self.selection_model.selected_item() {
                if let Ok(row) = obj.downcast::<ProcessRowObject>() {
                    *self.selected_proc.borrow_mut() = Some(row.info());
                }
            }
        }

        // 5. Restaurar posição de rolagem
        if saved_scroll > 0.0 {
            let max_scroll = (vadj.upper() - vadj.page_size()).max(0.0);
            vadj.set_value(saved_scroll.min(max_scroll));
        }
    }
}
