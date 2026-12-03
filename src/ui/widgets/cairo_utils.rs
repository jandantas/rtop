use gtk4::cairo::Context;

#[inline]
pub(crate) fn sanitize_value(val: f64) -> f64 {
    if val.is_finite() {
        val.max(0.0)
    } else {
        0.0
    }
}

pub(crate) fn draw_rounded_rect(cr: &Context, x: f64, y: f64, w: f64, h: f64, r: f64) {
    let r = r.min(w / 2.0).min(h / 2.0).max(0.0);
    cr.new_sub_path();
    cr.arc(x + w - r, y + r, r, -std::f64::consts::FRAC_PI_2, 0.0);
    cr.arc(x + w - r, y + h - r, r, 0.0, std::f64::consts::FRAC_PI_2);
    cr.arc(x + r, y + h - r, r, std::f64::consts::FRAC_PI_2, std::f64::consts::PI);
    cr.arc(x + r, y + r, r, std::f64::consts::PI, 3.0 * std::f64::consts::FRAC_PI_2);
    cr.close_path();
}

#[inline]
pub(crate) fn point_coords(
    idx: usize,
    val: f64,
    step: f64,
    x_off: f64,
    y_min: f64,
    y_max: f64,
    max_val: f64,
) -> (f64, f64) {
    let safe_val = sanitize_value(val);
    let safe_max = if max_val.is_finite() && max_val > 0.0 {
        max_val
    } else {
        1.0
    };
    let x = x_off + idx as f64 * step;
    let ratio = (safe_val / safe_max).clamp(0.0, 1.0);
    let span = (y_max - y_min).max(1.0);
    let y = y_max - (ratio * span);
    (x, y)
}

/// Emite segmentos suaves Catmull-Rom convertidos para Bézier cúbica com clamping
/// rigoroso em `[y_min, y_max]` para impedir overshoot negativo ou acima do máximo.
pub(crate) fn trace_smooth_segments(
    cr: &Context,
    data: &[f64],
    step: f64,
    x_off: f64,
    y_min: f64,
    y_max: f64,
    max_val: f64,
) {
    let n = data.len();
    if n <= 1 {
        return;
    }

    if n == 2 {
        let (x1, y1) = point_coords(1, data[1], step, x_off, y_min, y_max, max_val);
        cr.line_to(x1, y1);
        return;
    }

    for i in 0..(n - 1) {
        let idx0 = i.saturating_sub(1);
        let idx1 = i;
        let idx2 = i + 1;
        let idx3 = (i + 2).min(n - 1);

        let (x0, y0) = point_coords(idx0, data[idx0], step, x_off, y_min, y_max, max_val);
        let (x1, y1) = point_coords(idx1, data[idx1], step, x_off, y_min, y_max, max_val);
        let (x2, y2) = point_coords(idx2, data[idx2], step, x_off, y_min, y_max, max_val);
        let (x3, y3) = point_coords(idx3, data[idx3], step, x_off, y_min, y_max, max_val);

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
