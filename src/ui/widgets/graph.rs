use std::cell::RefCell;
use std::rc::Rc;
use gtk4::cairo::{Context, LineCap, LineJoin, LinearGradient};
use gtk4::prelude::*;
use gtk4::DrawingArea;
use libadwaita as adw;

#[derive(Clone, Copy, Debug)]
pub struct ColorRgb {
    pub r: f64,
    pub g: f64,
    pub b: f64,
}

impl ColorRgb {
    pub const BLUE: Self = Self { r: 0.208, g: 0.518, b: 0.894 };   // #3584e4
    pub const GREEN: Self = Self { r: 0.180, g: 0.761, b: 0.494 };  // #2ec27e
    pub const PURPLE: Self = Self { r: 0.569, g: 0.255, b: 0.675 }; // #9141ac
    pub const ORANGE: Self = Self { r: 0.902, g: 0.490, b: 0.133 }; // #e67e22
    pub const TEAL: Self = Self { r: 0.114, g: 0.631, b: 0.608 };   // #1d999b
}

#[allow(dead_code)]
pub struct RealtimeGraph {
    area: DrawingArea,
    series1: Rc<RefCell<Vec<f64>>>,
    series2: Rc<RefCell<Vec<f64>>>,
    color1: ColorRgb,
    color2: Option<ColorRgb>,
    max_value: Rc<RefCell<Option<f64>>>,
    unit_label: Rc<RefCell<String>>,
}

impl RealtimeGraph {
    pub fn new(color1: ColorRgb, color2: Option<ColorRgb>, fixed_max: Option<f64>, unit: &str) -> Self {
        let area = DrawingArea::new();
        area.set_vexpand(true);
        area.set_hexpand(true);
        area.set_content_height(180);
        area.set_size_request(-1, 130);

        let series1 = Rc::new(RefCell::new(vec![0.0; 60]));
        let series2 = Rc::new(RefCell::new(vec![0.0; 60]));
        let max_value = Rc::new(RefCell::new(fixed_max));
        let unit_label = Rc::new(RefCell::new(unit.to_string()));

        let s1_clone = series1.clone();
        let s2_clone = series2.clone();
        let max_clone = max_value.clone();
        let unit_clone = unit_label.clone();

        area.set_draw_func(move |_, cr, width, height| {
            let is_dark = adw::StyleManager::default().is_dark();
            Self::draw_graph(
                cr,
                width as f64,
                height as f64,
                &s1_clone.borrow(),
                &s2_clone.borrow(),
                color1,
                color2,
                *max_clone.borrow(),
                &unit_clone.borrow(),
                is_dark,
            );
        });

        Self {
            area,
            series1,
            series2,
            color1,
            color2,
            max_value,
            unit_label,
        }
    }

    pub fn widget(&self) -> &DrawingArea {
        &self.area
    }

    pub fn update_series(&self, data1: &[f64], data2: Option<&[f64]>) {
        if !data1.is_empty() {
            let mut s1 = self.series1.borrow_mut();
            s1.clear();
            s1.extend(data1.iter().map(|&v| Self::sanitize_value(v)));
        }
        if let Some(d2) = data2 {
            let mut s2 = self.series2.borrow_mut();
            s2.clear();
            s2.extend(d2.iter().map(|&v| Self::sanitize_value(v)));
        }
        self.area.queue_draw();
    }

    pub fn set_unit_label(&self, unit: &str) {
        let mut lbl = self.unit_label.borrow_mut();
        if lbl.as_str() != unit {
            lbl.clear();
            lbl.push_str(unit);
            self.area.queue_draw();
        }
    }

    pub fn set_content_height(&self, height: i32) {
        self.area.set_content_height(height);
        self.area.set_size_request(-1, (height - 30).max(100));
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
    fn draw_graph(
        cr: &Context,
        w: f64,
        h: f64,
        s1: &[f64],
        s2: &[f64],
        c1: ColorRgb,
        c2: Option<ColorRgb>,
        fixed_max: Option<f64>,
        unit: &str,
        is_dark: bool,
    ) {
        if !w.is_finite() || !h.is_finite() || w < 20.0 || h < 20.0 {
            return;
        }

        let margin_top = 10.0;
        let margin_bottom = 22.0;
        let margin_left = 10.0;
        let margin_right = 68.0;

        let graph_w = (w - margin_left - margin_right).max(10.0);
        let graph_h = (h - margin_top - margin_bottom).max(10.0);
        let radius = 8.0;

        // Fundo do gráfico com cantos arredondados adaptado ao tema
        Self::draw_rounded_rect(cr, margin_left, margin_top, graph_w, graph_h, radius);
        if is_dark {
            cr.set_source_rgba(0.0, 0.0, 0.0, 0.22);
        } else {
            cr.set_source_rgba(1.0, 1.0, 1.0, 0.72);
        }
        let _ = cr.fill();

        // Determinar limite máximo da escala Y (sanitizando NaN / Inf)
        let mut calculated_max = match fixed_max {
            Some(m) if m.is_finite() && m > 0.0 => m,
            _ => {
                let m1 = s1
                    .iter()
                    .copied()
                    .filter(|v| v.is_finite() && *v >= 0.0)
                    .fold(0.0_f64, f64::max);
                let m2 = s2
                    .iter()
                    .copied()
                    .filter(|v| v.is_finite() && *v >= 0.0)
                    .fold(0.0_f64, f64::max);
                let scaled = m1.max(m2) * 1.25;
                if scaled.is_finite() {
                    scaled.max(1.0)
                } else {
                    1.0
                }
            }
        };
        if !calculated_max.is_finite() {
            calculated_max = 1.0;
        }
        let max_val = calculated_max.max(0.001);

        // Limitar curvas e grades ao interior arredondado
        let _ = cr.save();
        Self::draw_rounded_rect(cr, margin_left, margin_top, graph_w, graph_h, radius);
        cr.clip();

        // Grade horizontal e vertical sutis (tracejada)
        if is_dark {
            cr.set_source_rgba(1.0, 1.0, 1.0, 0.08);
        } else {
            cr.set_source_rgba(0.0, 0.0, 0.0, 0.07);
        }
        cr.set_line_width(1.0);
        cr.set_dash(&[3.0, 4.0], 0.0);

        // 4 Linhas horizontais
        for i in 1..4 {
            let y = (margin_top + graph_h * (i as f64 / 4.0)).round() + 0.5;
            cr.move_to(margin_left, y);
            cr.line_to(margin_left + graph_w, y);
            let _ = cr.stroke();
        }

        // 5 Linhas verticais
        for i in 1..5 {
            let x = (margin_left + graph_w * (i as f64 / 5.0)).round() + 0.5;
            cr.move_to(x, margin_top);
            cr.line_to(x, margin_top + graph_h);
            let _ = cr.stroke();
        }

        cr.set_dash(&[], 0.0);

        // Desenhar Série 2 primeiro (se houver)
        if let Some(col2) = c2 {
            Self::draw_curve(cr, s2, margin_left, margin_top, graph_w, graph_h, max_val, col2, true);
        }

        // Desenhar Série 1
        Self::draw_curve(cr, s1, margin_left, margin_top, graph_w, graph_h, max_val, c1, true);

        let _ = cr.restore();

        // Borda suave do gráfico
        cr.set_dash(&[], 0.0);
        if is_dark {
            cr.set_source_rgba(1.0, 1.0, 1.0, 0.10);
        } else {
            cr.set_source_rgba(0.0, 0.0, 0.0, 0.10);
        }
        cr.set_line_width(1.0);
        Self::draw_rounded_rect(
            cr,
            margin_left + 0.5,
            margin_top + 0.5,
            graph_w - 1.0,
            graph_h - 1.0,
            radius,
        );
        let _ = cr.stroke();

        // Rótulos do Eixo Y (Máximo, Meio e 0)
        if is_dark {
            cr.set_source_rgba(1.0, 1.0, 1.0, 0.65);
        } else {
            cr.set_source_rgba(0.0, 0.0, 0.0, 0.65);
        }
        cr.set_font_size(10.5);

        let top_label = Self::format_scale_value(max_val, unit);
        cr.move_to(margin_left + graph_w + 8.0, margin_top + 10.0);
        let _ = cr.show_text(&top_label);

        let mid_label = Self::format_scale_value(max_val * 0.5, unit);
        cr.move_to(margin_left + graph_w + 8.0, margin_top + graph_h * 0.5 + 3.5);
        let _ = cr.show_text(&mid_label);

        let zero_label = Self::format_scale_value(0.0, unit);
        cr.move_to(margin_left + graph_w + 8.0, margin_top + graph_h);
        let _ = cr.show_text(&zero_label);

        // Rótulos de tempo (60 s .. 0 s)
        cr.move_to(margin_left, margin_top + graph_h + 15.0);
        let _ = cr.show_text("60 s");

        let zero_s = "0 s";
        let right_x = if let Ok(ext) = cr.text_extents(zero_s) {
            margin_left + graph_w - ext.width()
        } else {
            margin_left + graph_w - 18.0
        };
        cr.move_to(right_x, margin_top + graph_h + 15.0);
        let _ = cr.show_text(zero_s);
    }

    fn format_scale_value(val: f64, unit: &str) -> String {
        let v = Self::sanitize_value(val);

        match unit {
            "B/s" => {
                if v == 0.0 {
                    "0 B/s".to_string()
                } else if v >= 1024.0 * 1024.0 * 1024.0 {
                    let g = v / (1024.0 * 1024.0 * 1024.0);
                    if g >= 10.0 {
                        format!("{:.1} GB/s", g)
                    } else {
                        format!("{:.2} GB/s", g)
                    }
                } else if v >= 1024.0 * 1024.0 {
                    let m = v / (1024.0 * 1024.0);
                    if m >= 100.0 {
                        format!("{:.0} MB/s", m)
                    } else {
                        format!("{:.1} MB/s", m)
                    }
                } else if v >= 1024.0 {
                    let k = v / 1024.0;
                    if k >= 100.0 {
                        format!("{:.0} KB/s", k)
                    } else {
                        format!("{:.1} KB/s", k)
                    }
                } else {
                    format!("{:.0} B/s", v)
                }
            }
            "bps" => {
                if v == 0.0 {
                    "0 bps".to_string()
                } else if v >= 1_000_000_000.0 {
                    let g = v / 1_000_000_000.0;
                    if g >= 10.0 {
                        format!("{:.1} Gbps", g)
                    } else {
                        format!("{:.2} Gbps", g)
                    }
                } else if v >= 1_000_000.0 {
                    let m = v / 1_000_000.0;
                    if m >= 100.0 {
                        format!("{:.0} Mbps", m)
                    } else {
                        format!("{:.1} Mbps", m)
                    }
                } else if v >= 1_000.0 {
                    let k = v / 1_000.0;
                    if k >= 100.0 {
                        format!("{:.0} Kbps", k)
                    } else {
                        format!("{:.1} Kbps", k)
                    }
                } else {
                    format!("{:.0} bps", v)
                }
            }
            "MB/s" => {
                if v == 0.0 {
                    "0 MB/s".to_string()
                } else if v >= 1024.0 {
                    format!("{:.1} GB/s", v / 1024.0)
                } else if v >= 100.0 {
                    format!("{:.0} MB/s", v)
                } else if v >= 10.0 {
                    format!("{:.1} MB/s", v)
                } else {
                    format!("{:.2} MB/s", v)
                }
            }
            _ => {
                let sep = if unit.is_empty() || unit == "%" { "" } else { " " };
                if v == 0.0 {
                    format!("0{}{}", sep, unit)
                } else if v >= 100.0 {
                    format!("{:.0}{}{}", v, sep, unit)
                } else if v >= 10.0 {
                    format!("{:.1}{}{}", v, sep, unit)
                } else {
                    format!("{:.2}{}{}", v, sep, unit)
                }
            }
        }
    }

    #[inline]
    fn point_coords(
        idx: usize,
        val: f64,
        step: f64,
        x_off: f64,
        y_off: f64,
        h: f64,
        max_val: f64,
    ) -> (f64, f64) {
        let safe_val = Self::sanitize_value(val);
        let safe_max = if max_val.is_finite() && max_val > 0.0 {
            max_val
        } else {
            1.0
        };
        let x = x_off + idx as f64 * step;
        let ratio = (safe_val / safe_max).clamp(0.0, 1.0);
        let y = y_off + h - (ratio * h);
        (x, y)
    }

    /// Emite segmentos suaves Catmull-Rom convertidos para Bézier cúbica com clamping
    /// rigoroso em `[y_off, y_off + h]` para impedir overshoot negativo ou acima do máximo.
    fn trace_smooth_segments(
        cr: &Context,
        data: &[f64],
        x_off: f64,
        y_off: f64,
        w: f64,
        h: f64,
        max_val: f64,
    ) {
        let n = data.len();
        if n <= 1 {
            return;
        }

        let step = w / ((n - 1) as f64);
        let y_min = y_off;
        let y_max = y_off + h;

        if n == 2 {
            let (x1, y1) = Self::point_coords(1, data[1], step, x_off, y_off, h, max_val);
            cr.line_to(x1, y1);
            return;
        }

        for i in 0..(n - 1) {
            let idx0 = i.saturating_sub(1);
            let idx1 = i;
            let idx2 = i + 1;
            let idx3 = (i + 2).min(n - 1);

            let (x0, y0) = Self::point_coords(idx0, data[idx0], step, x_off, y_off, h, max_val);
            let (x1, y1) = Self::point_coords(idx1, data[idx1], step, x_off, y_off, h, max_val);
            let (x2, y2) = Self::point_coords(idx2, data[idx2], step, x_off, y_off, h, max_val);
            let (x3, y3) = Self::point_coords(idx3, data[idx3], step, x_off, y_off, h, max_val);

            let c1_x = (x1 + (x2 - x0) / 6.0).clamp(x1, x2);
            let c2_x = (x2 - (x3 - x1) / 6.0).clamp(x1, x2);

            // Mantém platôs perfeitamente planos e impede overshoot fora de [y_min, y_max]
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

    #[allow(clippy::too_many_arguments)]
    fn draw_curve(
        cr: &Context,
        data: &[f64],
        x_off: f64,
        y_off: f64,
        w: f64,
        h: f64,
        max_val: f64,
        color: ColorRgb,
        fill_gradient: bool,
    ) {
        if data.is_empty() {
            return;
        }

        let n = data.len();
        let step = w / ((n - 1).max(1) as f64);
        let (first_x, first_y) = Self::point_coords(0, data[0], step, x_off, y_off, h, max_val);
        let (last_x, last_y) = if n == 1 {
            (x_off + w, first_y)
        } else {
            Self::point_coords(n - 1, data[n - 1], step, x_off, y_off, h, max_val)
        };

        // Preenchimento translúcido com gradiente vertical rico
        if fill_gradient {
            let grad = LinearGradient::new(0.0, y_off, 0.0, y_off + h);
            grad.add_color_stop_rgba(0.0, color.r, color.g, color.b, 0.40);
            grad.add_color_stop_rgba(0.55, color.r, color.g, color.b, 0.16);
            grad.add_color_stop_rgba(1.0, color.r, color.g, color.b, 0.02);

            cr.move_to(first_x, y_off + h);
            cr.line_to(first_x, first_y);
            if n == 1 {
                cr.line_to(last_x, last_y);
            } else {
                Self::trace_smooth_segments(cr, data, x_off, y_off, w, h, max_val);
            }
            cr.line_to(last_x, y_off + h);
            cr.close_path();

            if cr.set_source(&grad).is_ok() {
                let _ = cr.fill();
            }
        }

        // Glow / halo suave sob a curva principal
        cr.set_source_rgba(color.r, color.g, color.b, 0.16);
        cr.set_line_width(4.5);
        cr.set_line_cap(LineCap::Round);
        cr.set_line_join(LineJoin::Round);

        cr.move_to(first_x, first_y);
        if n == 1 {
            cr.line_to(last_x, last_y);
        } else {
            Self::trace_smooth_segments(cr, data, x_off, y_off, w, h, max_val);
        }
        let _ = cr.stroke();

        // Linha principal nítida da curva
        cr.set_source_rgb(color.r, color.g, color.b);
        cr.set_line_width(2.0);
        cr.set_line_cap(LineCap::Round);
        cr.set_line_join(LineJoin::Round);

        cr.move_to(first_x, first_y);
        if n == 1 {
            cr.line_to(last_x, last_y);
        } else {
            Self::trace_smooth_segments(cr, data, x_off, y_off, w, h, max_val);
        }
        let _ = cr.stroke();

        // Destaque sutil (halo + ponto) no último ponto da curva
        cr.set_source_rgba(color.r, color.g, color.b, 0.28);
        cr.arc(last_x, last_y, 5.0, 0.0, std::f64::consts::TAU);
        let _ = cr.fill();

        cr.set_source_rgb(color.r, color.g, color.b);
        cr.arc(last_x, last_y, 2.5, 0.0, std::f64::consts::TAU);
        let _ = cr.fill();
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
