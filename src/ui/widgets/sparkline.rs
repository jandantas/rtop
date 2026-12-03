use std::cell::{Cell, RefCell};
use std::rc::Rc;
use gtk4::cairo::{Context, LineCap, LineJoin, LinearGradient};
use gtk4::prelude::*;
use gtk4::DrawingArea;
use libadwaita as adw;
use super::graph::ColorRgb;

#[allow(dead_code)]
pub struct Sparkline {
    area: DrawingArea,
    data: Rc<RefCell<Vec<f64>>>,
    color: ColorRgb,
    max_value: Option<f64>,
    min_floor: Rc<Cell<f64>>,
}

impl Sparkline {
    pub fn new(color: ColorRgb, max_value: Option<f64>, width: i32, height: i32) -> Self {
        let area = DrawingArea::new();
        area.set_content_width(width);
        area.set_content_height(height);
        area.set_size_request(width, height);
        area.set_hexpand(false);
        area.set_vexpand(false);

        let data = Rc::new(RefCell::new(vec![0.0; 60]));
        let data_clone = data.clone();
        let min_floor = Rc::new(Cell::new(1.0));
        let floor_clone = min_floor.clone();

        area.set_draw_func(move |_, cr, w, h| {
            let is_dark = adw::StyleManager::default().is_dark();
            Self::draw_sparkline(
                cr,
                w as f64,
                h as f64,
                &data_clone.borrow(),
                color,
                max_value,
                floor_clone.get(),
                is_dark,
            );
        });

        Self {
            area,
            data,
            color,
            max_value,
            min_floor,
        }
    }

    pub fn with_min_floor(self, floor: f64) -> Self {
        if floor.is_finite() && floor > 0.0 {
            self.min_floor.set(floor);
        }
        self
    }

    pub fn widget(&self) -> &DrawingArea {
        &self.area
    }

    pub fn update(&self, new_data: &[f64]) {
        if !new_data.is_empty() {
            let mut buf = self.data.borrow_mut();
            buf.clear();
            buf.extend(
                new_data
                    .iter()
                    .map(|&v| if v.is_finite() { v.max(0.0) } else { 0.0 }),
            );
            self.area.queue_draw();
        }
    }

    #[inline]
    fn sanitize_value(val: f64) -> f64 {
        if val.is_finite() {
            val.max(0.0)
        } else {
            0.0
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_sparkline(
        cr: &Context,
        w: f64,
        h: f64,
        data: &[f64],
        color: ColorRgb,
        max_val: Option<f64>,
        min_floor: f64,
        is_dark: bool,
    ) {
        if data.is_empty() || !w.is_finite() || !h.is_finite() || w < 4.0 || h < 4.0 {
            return;
        }

        let radius = 6.0;

        // Fundo sutil com cantos arredondados adaptado ao tema
        Self::draw_rounded_rect(cr, 0.0, 0.0, w, h, radius);
        if is_dark {
            cr.set_source_rgba(0.0, 0.0, 0.0, 0.22);
        } else {
            cr.set_source_rgba(1.0, 1.0, 1.0, 0.65);
        }
        let _ = cr.fill();

        // Limitar o desenho da curva e gradiente ao retângulo arredondado
        let _ = cr.save();
        Self::draw_rounded_rect(cr, 0.5, 0.5, w - 1.0, h - 1.0, radius);
        cr.clip();

        let safe_floor = if min_floor.is_finite() && min_floor > 0.0 {
            min_floor
        } else {
            1.0
        };
        let eff_max = match max_val {
            Some(m) if m.is_finite() && m > 0.0 => m,
            _ => {
                let peak = data
                    .iter()
                    .copied()
                    .filter(|v| v.is_finite() && *v > 0.0)
                    .fold(0.0_f64, f64::max);
                let scaled = peak * 1.15;
                if scaled.is_finite() {
                    scaled.max(safe_floor)
                } else {
                    safe_floor
                }
            }
        }
        .max(0.001);

        let n = data.len();
        let step = w / ((n - 1).max(1) as f64);
        let y_min = 2.0;
        let y_max = (h - 2.0).max(y_min + 1.0);

        let (first_x, first_y) = Self::point_coords(0, data[0], step, y_min, y_max, eff_max);
        let (last_x, last_y) = if n == 1 {
            (w, first_y)
        } else {
            Self::point_coords(n - 1, data[n - 1], step, y_min, y_max, eff_max)
        };

        // Gradiente vertical translúcido abaixo da curva
        let grad = LinearGradient::new(0.0, 0.0, 0.0, h);
        grad.add_color_stop_rgba(0.0, color.r, color.g, color.b, 0.42);
        grad.add_color_stop_rgba(0.6, color.r, color.g, color.b, 0.14);
        grad.add_color_stop_rgba(1.0, color.r, color.g, color.b, 0.02);

        cr.move_to(first_x, h);
        cr.line_to(first_x, first_y);
        if n == 1 {
            cr.line_to(last_x, last_y);
        } else {
            Self::trace_smooth_segments(cr, data, step, y_min, y_max, eff_max);
        }
        cr.line_to(last_x, h);
        cr.close_path();

        if cr.set_source(&grad).is_ok() {
            let _ = cr.fill();
        }

        // Glow suave sob a curva
        cr.set_source_rgba(color.r, color.g, color.b, 0.16);
        cr.set_line_width(3.2);
        cr.set_line_cap(LineCap::Round);
        cr.set_line_join(LineJoin::Round);

        cr.move_to(first_x, first_y);
        if n == 1 {
            cr.line_to(last_x, last_y);
        } else {
            Self::trace_smooth_segments(cr, data, step, y_min, y_max, eff_max);
        }
        let _ = cr.stroke();

        // Linha nítida da curva
        cr.set_source_rgb(color.r, color.g, color.b);
        cr.set_line_width(1.6);
        cr.set_line_cap(LineCap::Round);
        cr.set_line_join(LineJoin::Round);

        cr.move_to(first_x, first_y);
        if n == 1 {
            cr.line_to(last_x, last_y);
        } else {
            Self::trace_smooth_segments(cr, data, step, y_min, y_max, eff_max);
        }
        let _ = cr.stroke();

        // Destaque sutil no último ponto
        if w > 24.0 {
            let dot_x = last_x.min(w - 2.5);
            cr.set_source_rgba(color.r, color.g, color.b, 0.28);
            cr.arc(dot_x, last_y, 3.2, 0.0, std::f64::consts::TAU);
            let _ = cr.fill();

            cr.set_source_rgb(color.r, color.g, color.b);
            cr.arc(dot_x, last_y, 1.6, 0.0, std::f64::consts::TAU);
            let _ = cr.fill();
        }

        let _ = cr.restore();

        // Borda sutil externa
        Self::draw_rounded_rect(cr, 0.5, 0.5, w - 1.0, h - 1.0, radius);
        if is_dark {
            cr.set_source_rgba(1.0, 1.0, 1.0, 0.10);
        } else {
            cr.set_source_rgba(0.0, 0.0, 0.0, 0.10);
        }
        cr.set_line_width(1.0);
        let _ = cr.stroke();
    }

    #[inline]
    fn point_coords(
        idx: usize,
        val: f64,
        step: f64,
        y_min: f64,
        y_max: f64,
        max_val: f64,
    ) -> (f64, f64) {
        let safe_val = Self::sanitize_value(val);
        let safe_max = if max_val.is_finite() && max_val > 0.0 {
            max_val
        } else {
            1.0
        };
        let x = idx as f64 * step;
        let ratio = (safe_val / safe_max).clamp(0.0, 1.0);
        let span = (y_max - y_min).max(1.0);
        let y = y_max - (ratio * span);
        (x, y)
    }

    fn trace_smooth_segments(
        cr: &Context,
        data: &[f64],
        step: f64,
        y_min: f64,
        y_max: f64,
        max_val: f64,
    ) {
        let n = data.len();
        if n <= 1 {
            return;
        }

        if n == 2 {
            let (x1, y1) = Self::point_coords(1, data[1], step, y_min, y_max, max_val);
            cr.line_to(x1, y1);
            return;
        }

        for i in 0..(n - 1) {
            let idx0 = i.saturating_sub(1);
            let idx1 = i;
            let idx2 = i + 1;
            let idx3 = (i + 2).min(n - 1);

            let (x0, y0) = Self::point_coords(idx0, data[idx0], step, y_min, y_max, max_val);
            let (x1, y1) = Self::point_coords(idx1, data[idx1], step, y_min, y_max, max_val);
            let (x2, y2) = Self::point_coords(idx2, data[idx2], step, y_min, y_max, max_val);
            let (x3, y3) = Self::point_coords(idx3, data[idx3], step, y_min, y_max, max_val);

            let c1_x = (x1 + (x2 - x0) / 6.0).clamp(x1, x2);
            let c2_x = (x2 - (x3 - x1) / 6.0).clamp(x1, x2);

            let (c1_y, c2_y) = if (y1 - y2).abs() < 1e-6 {
                (y1, y2)
            } else {
                let raw_c1_y = y1 + (y2 - y0) / 6.0;
                let raw_c2_y = y2 - (y3 - y1) / 6.0;
                (raw_c1_y.clamp(y_min, y_max), raw_c2_y.clamp(y_min, y_max))
            };

            if c1_x.is_finite()
                && c1_y.is_finite()
                && c2_x.is_finite()
                && c2_y.is_finite()
                && x2.is_finite()
                && y2.is_finite()
            {
                cr.curve_to(c1_x, c1_y, c2_x, c2_y, x2, y2);
            } else {
                cr.line_to(x2, y2);
            }
        }
    }

    fn draw_rounded_rect(cr: &Context, x: f64, y: f64, w: f64, h: f64, r: f64) {
        let r = r.min(w / 2.0).min(h / 2.0).max(0.0);
        cr.new_sub_path();
        cr.arc(x + w - r, y + r, r, -std::f64::consts::FRAC_PI_2, 0.0);
        cr.arc(x + w - r, y + h - r, r, 0.0, std::f64::consts::FRAC_PI_2);
        cr.arc(x + r, y + h - r, r, std::f64::consts::FRAC_PI_2, std::f64::consts::PI);
        cr.arc(x + r, y + r, r, std::f64::consts::PI, 3.0 * std::f64::consts::FRAC_PI_2);
        cr.close_path();
    }
}
