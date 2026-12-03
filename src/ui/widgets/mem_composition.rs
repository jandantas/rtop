use std::cell::RefCell;
use std::rc::Rc;
use gtk4::cairo::{Context, LinearGradient};
use gtk4::prelude::*;
use gtk4::DrawingArea;
use libadwaita as adw;
use crate::models::MemoryData;
use crate::ui::utils::format_bytes;

pub struct MemoryCompositionWidget {
    area: DrawingArea,
    data: Rc<RefCell<MemoryData>>,
}

impl MemoryCompositionWidget {
    pub fn new() -> Self {
        let area = DrawingArea::new();
        area.set_vexpand(false);
        area.set_hexpand(true);
        area.set_content_height(28);

        let data = Rc::new(RefCell::new(MemoryData::default()));
        let data_clone = data.clone();

        area.set_draw_func(move |_, cr, w, h| {
            let is_dark = adw::StyleManager::default().is_dark();
            Self::draw_bar(cr, w as f64, h as f64, &data_clone.borrow(), is_dark);
        });

        Self { area, data }
    }

    pub fn widget(&self) -> &DrawingArea {
        &self.area
    }

    pub fn update(&self, mem: &MemoryData) {
        *self.data.borrow_mut() = mem.clone();
        let tooltip = format!(
            "Em uso: {}\nCache/Buffers: {}\nDisponível: {}\nTotal: {}",
            format_bytes(mem.used_bytes),
            format_bytes(mem.cached_bytes.saturating_add(mem.buffers_bytes)),
            format_bytes(mem.available_bytes),
            format_bytes(mem.total_bytes)
        );
        self.area.set_tooltip_text(Some(&tooltip));
        self.area.queue_draw();
    }

    fn draw_bar(cr: &Context, w: f64, h: f64, mem: &MemoryData, is_dark: bool) {
        if !w.is_finite() || !h.is_finite() || w < 6.0 || h < 6.0 || mem.total_bytes == 0 {
            return;
        }

        let radius = 8.0;
        let total = mem.total_bytes as f64;

        let used_ratio = (mem.used_bytes as f64 / total).clamp(0.0, 1.0);
        let cache_ratio =
            (mem.cached_bytes.saturating_add(mem.buffers_bytes) as f64 / total).clamp(0.0, 1.0);

        let used_w = (w * used_ratio).clamp(0.0, w);
        let cache_w = (w * cache_ratio).clamp(0.0, (w - used_w).max(0.0));
        let cache_end = (used_w + cache_w).min(w);

        // Clipar todos os segmentos no retângulo arredondado externo
        let _ = cr.save();
        Self::draw_rounded_rect(cr, 0.0, 0.0, w, h, radius);
        cr.clip();

        // 1. Segmento Disponível (fundo)
        if is_dark {
            cr.set_source_rgba(1.0, 1.0, 1.0, 0.08);
        } else {
            cr.set_source_rgba(0.0, 0.0, 0.0, 0.07);
        }
        cr.rectangle(0.0, 0.0, w, h);
        let _ = cr.fill();

        // 2. Segmento Cache e Buffers
        if cache_w > 0.5 {
            let cache_grad = LinearGradient::new(0.0, 0.0, 0.0, h);
            if is_dark {
                cache_grad.add_color_stop_rgba(0.0, 0.52, 0.74, 0.96, 0.65);
                cache_grad.add_color_stop_rgba(1.0, 0.42, 0.64, 0.88, 0.55);
            } else {
                cache_grad.add_color_stop_rgba(0.0, 0.48, 0.70, 0.94, 0.78);
                cache_grad.add_color_stop_rgba(1.0, 0.38, 0.60, 0.86, 0.68);
            }
            if cr.set_source(&cache_grad).is_ok() {
                cr.rectangle(used_w, 0.0, cache_w, h);
                let _ = cr.fill();
            }
        }

        // 3. Segmento Em uso (azul acentuado Libadwaita com brilho sutil)
        if used_w > 0.5 {
            let used_grad = LinearGradient::new(0.0, 0.0, 0.0, h);
            used_grad.add_color_stop_rgba(0.0, 0.255, 0.565, 0.941, 1.0);
            used_grad.add_color_stop_rgba(1.0, 0.176, 0.471, 0.839, 1.0);
            if cr.set_source(&used_grad).is_ok() {
                cr.rectangle(0.0, 0.0, used_w, h);
                let _ = cr.fill();
            }
        }

        // 4. Separadores sutis entre segmentos
        if is_dark {
            cr.set_source_rgba(0.08, 0.08, 0.09, 0.65);
        } else {
            cr.set_source_rgba(1.0, 1.0, 1.0, 0.80);
        }
        cr.set_line_width(1.5);

        if used_w > 2.0 && used_w < w - 2.0 {
            let sx = used_w.round() + 0.5;
            cr.move_to(sx, 0.0);
            cr.line_to(sx, h);
            let _ = cr.stroke();
        }
        if cache_w > 2.0 && cache_end < w - 2.0 {
            let sx = cache_end.round() + 0.5;
            cr.move_to(sx, 0.0);
            cr.line_to(sx, h);
            let _ = cr.stroke();
        }

        let _ = cr.restore();

        // Borda externa sutil
        if is_dark {
            cr.set_source_rgba(1.0, 1.0, 1.0, 0.14);
        } else {
            cr.set_source_rgba(0.0, 0.0, 0.0, 0.12);
        }
        cr.set_line_width(1.0);
        Self::draw_rounded_rect(cr, 0.5, 0.5, w - 1.0, h - 1.0, radius);
        let _ = cr.stroke();
    }

    fn draw_rounded_rect(cr: &Context, x: f64, y: f64, w: f64, h: f64, r: f64) {
        let r = r.min(w / 2.0).min(h / 2.0);
        cr.new_sub_path();
        cr.arc(x + w - r, y + r, r, -std::f64::consts::FRAC_PI_2, 0.0);
        cr.arc(x + w - r, y + h - r, r, 0.0, std::f64::consts::FRAC_PI_2);
        cr.arc(x + r, y + h - r, r, std::f64::consts::FRAC_PI_2, std::f64::consts::PI);
        cr.arc(x + r, y + r, r, std::f64::consts::PI, 3.0 * std::f64::consts::FRAC_PI_2);
        cr.close_path();
    }
}
