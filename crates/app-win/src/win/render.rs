//! GDI indicator rendering and layout.

use super::*;
use sysvitals_core::format::{
    column_metrics, join_prefix, metric_prefix, visible_metrics, PERCENT_RESERVE, RATE_RESERVE,
};
use sysvitals_core::Metric;

pub(crate) struct FrameMetrics {
    pub(crate) line_h: i32,
    pub(crate) want_w: i32,
    pub(crate) right_x: Option<i32>,
    pub(crate) multi_line: bool,
    pub(crate) item_slots: Option<Vec<i32>>,
    pub(crate) line_heights: Vec<i32>,
}

// Slot widths come from the widest field, so digit-boundary changes stay inside the slot.
#[derive(Default)]
pub(crate) struct FrameReserves {
    items: Option<Vec<String>>,
    left_col: Vec<String>,
    right_col: Vec<String>,
}

impl FrameReserves {
    fn has_slots(&self) -> bool {
        self.items.is_some() || !self.left_col.is_empty() || !self.right_col.is_empty()
    }
}

// Configured prefixes per cell, used to split every cell back into a
// monospaced prefix run and a system-font value run at measure/draw time.
#[derive(Default)]
pub(crate) struct CellPrefixes {
    items: Vec<String>,
    left_col: Vec<String>,
    right_col: Vec<String>,
    labels: Vec<String>,
}

pub(crate) fn cell_prefixes(row: &FormattedRow, cfg: &Config, vertical: bool) -> CellPrefixes {
    if vertical {
        let labels = visible_metrics(cfg)
            .iter()
            .map(|m| metric_prefix(*m, cfg).to_string())
            .filter(|prefix| !prefix.is_empty())
            .collect();
        return CellPrefixes {
            labels,
            ..Default::default()
        };
    }
    if !row.items.is_empty() {
        let metrics = visible_metrics(cfg);
        if metrics.len() != row.items.len() {
            return CellPrefixes::default();
        }
        return CellPrefixes {
            items: metrics
                .iter()
                .map(|m| metric_prefix(*m, cfg).to_string())
                .collect(),
            ..Default::default()
        };
    }
    if row.lines.len() > 1 {
        let (left_metrics, right_metrics) = column_metrics(cfg);
        let line_prefix = |metrics: &[Metric], index: usize| {
            metrics
                .get(index)
                .map(|m| metric_prefix(*m, cfg).to_string())
                .unwrap_or_default()
        };
        return CellPrefixes {
            left_col: (0..row.lines.len())
                .map(|i| line_prefix(&left_metrics, i))
                .collect(),
            right_col: (0..row.lines.len())
                .map(|i| line_prefix(&right_metrics, i))
                .collect(),
            ..Default::default()
        };
    }
    CellPrefixes::default()
}

// Splits a formatted cell into its configured prefix and value; the empty
// value case covers label-only lines in the vertical layout.
fn split_cell<'a>(text: &'a str, prefix: &'a str) -> Option<(&'a str, &'a str)> {
    if prefix.is_empty() {
        return None;
    }
    let rest = text.strip_prefix(prefix)?;
    if rest.is_empty() {
        return Some((prefix, ""));
    }
    let value = rest.strip_prefix(' ')?.trim_start_matches(' ');
    Some((prefix, value))
}

fn reserve_string(metric: Metric, cfg: &Config) -> String {
    let value = match metric {
        Metric::Cpu | Metric::Mem => PERCENT_RESERVE,
        Metric::Up | Metric::Down => RATE_RESERVE,
    };
    join_prefix(metric_prefix(metric, cfg), value)
}

pub(crate) fn frame_reserves(row: &FormattedRow, cfg: &Config, vertical: bool) -> FrameReserves {
    if vertical {
        return FrameReserves::default();
    }
    if !row.items.is_empty() {
        let metrics = visible_metrics(cfg);
        if metrics.len() == row.items.len() {
            return FrameReserves {
                items: Some(metrics.iter().map(|m| reserve_string(*m, cfg)).collect()),
                ..Default::default()
            };
        }
        return FrameReserves::default();
    }
    if row.lines.len() <= 1 {
        return FrameReserves::default();
    }
    let (left_metrics, right_metrics) = column_metrics(cfg);
    FrameReserves {
        items: None,
        left_col: left_metrics
            .iter()
            .map(|m| reserve_string(*m, cfg))
            .collect(),
        right_col: right_metrics
            .iter()
            .map(|m| reserve_string(*m, cfg))
            .collect(),
    }
}

pub(crate) fn is_vertical_separator(line: &sysvitals_core::Line) -> bool {
    line.left.is_empty() && line.right.is_empty()
}

pub(crate) unsafe fn measure_text(hdc: HDC, font: HFONT, text: &str) -> (i32, i32) {
    let old = SelectObject(hdc, font.into());
    let mut rc = RECT::default();
    let mut buf = utf16(text);
    DrawTextW(
        hdc,
        &mut buf,
        &mut rc,
        DT_CALCRECT | DT_SINGLELINE | DT_NOPREFIX,
    );
    SelectObject(hdc, old);
    (rc.right - rc.left, rc.bottom - rc.top)
}

unsafe fn font_metrics(hdc: HDC, font: HFONT) -> TEXTMETRICW {
    let old = SelectObject(hdc, font.into());
    let mut tm = TEXTMETRICW::default();
    let _ = GetTextMetricsW(hdc, &mut tm);
    SelectObject(hdc, old);
    tm
}

// DrawText drops trailing spaces from DT_CALCRECT, so the joining space
// width must come from the unclipped extent instead.
unsafe fn text_advance(hdc: HDC, font: HFONT, text: &str) -> i32 {
    let old = SelectObject(hdc, font.into());
    let buf: Vec<u16> = text.encode_utf16().collect();
    let mut size = SIZE::default();
    let _ = GetTextExtentPoint32W(hdc, &buf, &mut size);
    SelectObject(hdc, old);
    size.cx
}

unsafe fn draw_run(hdc: HDC, font: HFONT, text: &str, left: i32, top: i32) {
    SelectObject(hdc, font.into());
    let mut rc = RECT {
        left,
        top,
        right: left + 8000,
        bottom: top + 800,
    };
    let mut buf = utf16(text);
    DrawTextW(
        hdc,
        &mut buf,
        &mut rc,
        DT_SINGLELINE | DT_LEFT | DT_NOPREFIX,
    );
}

// Draws one cell as a monospaced prefix run plus a system-font value run on
// a shared baseline; returns false when the cell has no matching prefix and
// must be drawn in a single font by the caller.
#[allow(clippy::too_many_arguments)]
unsafe fn draw_cell_runs(
    hdc: HDC,
    ui: HFONT,
    ui_metrics: &TEXTMETRICW,
    mono: HFONT,
    mono_metrics: &TEXTMETRICW,
    max_ascent: i32,
    max_descent: i32,
    text: &str,
    prefix: &str,
    left: i32,
    right: i32,
    top: i32,
    bottom: i32,
    align: DRAW_TEXT_FORMAT,
) -> bool {
    let Some((label, value)) = split_cell(text, prefix) else {
        return false;
    };
    let label_w = measure_text(hdc, mono, label).0;
    let (space_w, value_w) = if value.is_empty() {
        (0, 0)
    } else {
        (text_advance(hdc, mono, " "), measure_text(hdc, ui, value).0)
    };
    let total = label_w + space_w + value_w;
    let x = if align == DT_RIGHT {
        right - total
    } else if align == DT_CENTER {
        left + (right - left - total) / 2
    } else {
        left
    };
    let box_top = top + (bottom - top - (max_ascent + max_descent)) / 2;
    draw_run(
        hdc,
        mono,
        label,
        x,
        box_top + (max_ascent - mono_metrics.tmAscent),
    );
    if !value.is_empty() {
        draw_run(
            hdc,
            ui,
            value,
            x + label_w + space_w,
            box_top + (max_ascent - ui_metrics.tmAscent),
        );
    }
    true
}

#[allow(clippy::too_many_arguments)]
pub(crate) unsafe fn measure_frame(
    hdc: HDC,
    row: &FormattedRow,
    vertical: bool,
    line_pad: i32,
    reserves: Option<&FrameReserves>,
    prefixes: &CellPrefixes,
    ui: HFONT,
    mono: HFONT,
) -> FrameMetrics {
    let multi_line = row.lines.len() > 1;
    let has_right_col = row.lines.iter().any(|l| !l.right.is_empty());
    let mut line_h = 0i32;
    let mut text_w = |text: &str, prefix: &str| -> i32 {
        match split_cell(text, prefix) {
            Some((label, value)) => {
                let (label_w, label_h) = measure_text(hdc, mono, label);
                line_h = line_h.max(label_h);
                if value.is_empty() {
                    return label_w;
                }
                let (value_w, value_h) = measure_text(hdc, ui, value);
                line_h = line_h.max(value_h);
                label_w + text_advance(hdc, mono, " ") + value_w
            }
            None => {
                let (width, height) = measure_text(hdc, ui, text);
                line_h = line_h.max(height);
                width
            }
        }
    };

    if !row.items.is_empty() && !multi_line {
        let mut item_slots = Vec::with_capacity(row.items.len());
        let mut total_w = 0i32;
        for (i, item) in row.items.iter().enumerate() {
            let prefix = prefixes.items.get(i).map(String::as_str).unwrap_or("");
            let slot = match reserves
                .and_then(|r| r.items.as_ref())
                .and_then(|v| v.get(i))
            {
                Some(reserve) => text_w(item, prefix).max(text_w(reserve, prefix)),
                None => text_w(item, prefix),
            };
            item_slots.push(slot);
            total_w += slot;
        }
        return FrameMetrics {
            line_h,
            want_w: total_w,
            right_x: None,
            multi_line: false,
            item_slots: Some(item_slots),
            line_heights: Vec::new(),
        };
    }

    if !multi_line || !has_right_col {
        let mut want_w = 0i32;
        for (i, line) in row.lines.iter().enumerate() {
            let prefix = if vertical {
                if prefixes.labels.iter().any(|label| label == &line.left) {
                    line.left.as_str()
                } else {
                    ""
                }
            } else {
                prefixes.left_col.get(i).map(String::as_str).unwrap_or("")
            };
            want_w = want_w.max(text_w(&line.render(), prefix));
        }
        if multi_line && !vertical {
            let reserved: &[String] = reserves.map(|r| r.left_col.as_slice()).unwrap_or(&[]);
            for (i, reserve) in reserved.iter().enumerate() {
                let prefix = prefixes.left_col.get(i).map(String::as_str).unwrap_or("");
                want_w = want_w.max(text_w(reserve, prefix));
            }
        }
        let line_heights: Vec<i32> = if vertical {
            row.lines
                .iter()
                .map(|l| {
                    if is_vertical_separator(l) {
                        0
                    } else {
                        line_h + line_pad
                    }
                })
                .collect()
        } else {
            Vec::new()
        };
        return FrameMetrics {
            line_h,
            want_w,
            right_x: None,
            multi_line,
            item_slots: None,
            line_heights,
        };
    }
    let mut left_col_w = 0i32;
    let mut right_col_w = 0i32;
    for (i, line) in row.lines.iter().enumerate() {
        let prefix = prefixes.left_col.get(i).map(String::as_str).unwrap_or("");
        left_col_w = left_col_w.max(text_w(&line.left, prefix));
        if !line.right.is_empty() {
            let prefix = prefixes.right_col.get(i).map(String::as_str).unwrap_or("");
            right_col_w = right_col_w.max(text_w(&line.right, prefix));
        }
    }
    let left_reserved: &[String] = reserves.map(|r| r.left_col.as_slice()).unwrap_or(&[]);
    let right_reserved: &[String] = reserves.map(|r| r.right_col.as_slice()).unwrap_or(&[]);
    for (i, reserve) in left_reserved.iter().enumerate() {
        let prefix = prefixes.left_col.get(i).map(String::as_str).unwrap_or("");
        left_col_w = left_col_w.max(text_w(reserve, prefix));
    }
    for (i, reserve) in right_reserved.iter().enumerate() {
        let prefix = prefixes.right_col.get(i).map(String::as_str).unwrap_or("");
        right_col_w = right_col_w.max(text_w(reserve, prefix));
    }
    let right_x = left_col_w;
    FrameMetrics {
        line_h,
        want_w: right_x + right_col_w,
        right_x: Some(right_x),
        multi_line,
        item_slots: None,
        line_heights: Vec::new(),
    }
}

pub(crate) unsafe fn resize_overlay(
    hwnd: HWND,
    row: &FormattedRow,
    vertical: bool,
    reserves: &FrameReserves,
    prefixes: &CellPrefixes,
) {
    let dpi = overlay_dpi(hwnd);
    let line_pad = scale_px(FRAME_LINE_PAD_PX, dpi);
    let hdc = GetDC(Some(hwnd));
    if hdc.is_invalid() {
        log_event(
            "WARN",
            "resize_overlay: GetDC returned no DC; overlay will not be sized",
        );
        return;
    }
    let font = make_font_for(dpi, vertical);
    let mono = make_prefix_font_for(dpi, vertical);
    let old = SelectObject(hdc, font.into());
    let m = measure_frame(
        hdc,
        row,
        vertical,
        line_pad,
        Some(reserves),
        prefixes,
        font,
        mono,
    );
    SelectObject(hdc, old);
    let _ = DeleteObject(font.into());
    let _ = DeleteObject(mono.into());
    let _ = ReleaseDC(Some(hwnd), hdc);
    if m.line_h == 0 {
        return;
    }
    let want_w = m.want_w + pad_px(dpi, vertical) * 2 + width_slack_px(dpi, vertical);
    let want_h = if m.line_heights.is_empty() {
        (m.line_h + line_pad) * row.lines.len() as i32 + scale_px(FRAME_EDGE_PAD_PX, dpi)
    } else {
        m.line_heights.iter().sum::<i32>() + scale_px(FRAME_EDGE_PAD_PX, dpi)
    };
    let fixed_width = reserves.has_slots();
    OVERLAYS.with(|slot| {
        if let Some(ov) = slot.borrow_mut().iter_mut().find(|o| o.hwnd == hwnd) {
            ov.win_w = if fixed_width {
                want_w
            } else {
                ov.win_w.max(want_w)
            };
            ov.win_h = want_h;
        }
    });
}

pub(crate) unsafe fn sample_tick() {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let snapshot = SAMPLER.with(|s| {
        let mut guard = s.borrow_mut();
        let sampler = guard.get_or_insert_with(Sampler::new);
        sampler.sample(now)
    });
    LAST_SNAPSHOT.with(|s| *s.borrow_mut() = Some(snapshot));
    let cfg = config_arc();
    let restart = HISTORY_WRITER.with(|slot| {
        let mut slot = slot.borrow_mut();
        sysvitals_support::record_history_sample(&mut slot, &cfg, now, &snapshot);
        slot.take_restart_request()
    });
    if restart {
        restart_self();
    }
    unsafe { relayout_all_with(&cfg) };
}

pub(crate) fn relayout_all() {
    let cfg = config_arc();
    unsafe { relayout_all_with(&cfg) };
}

unsafe fn relayout_all_with(cfg: &Config) {
    let hwnds: Vec<HWND> = OVERLAYS.with(|slot| slot.borrow().iter().map(|o| o.hwnd).collect());
    for hwnd in hwnds {
        relayout_overlay_with(hwnd, cfg);
    }
}

pub(crate) unsafe fn relayout_overlay(hwnd: HWND) {
    if LAST_SNAPSHOT.with(|s| s.borrow().is_none()) {
        sample_tick();
        return;
    }
    let cfg = config_arc();
    relayout_overlay_with(hwnd, &cfg);
}

pub(crate) unsafe fn relayout_overlay_with(hwnd: HWND, cfg: &Config) {
    let Some(ov) = overlay_by_hwnd(hwnd) else {
        return;
    };
    if !IsWindowVisible(hwnd).as_bool() {
        set_overlay_needs_render(hwnd, true);
        return;
    }
    let Some(snapshot) = LAST_SNAPSHOT.with(|s| *s.borrow()) else {
        set_overlay_needs_render(hwnd, true);
        return;
    };
    let row = if ov.vertical {
        format_frame_vertical(&snapshot, cfg)
    } else {
        format_frame(&snapshot, cfg)
    };
    let reserves = frame_reserves(&row, cfg, ov.vertical);
    let prefixes = cell_prefixes(&row, cfg, ov.vertical);
    resize_overlay(hwnd, &row, ov.vertical, &reserves, &prefixes);
    apply_position(hwnd, cfg);
    if !IsWindowVisible(hwnd).as_bool() {
        set_overlay_needs_render(hwnd, true);
        return;
    }
    render_layered(hwnd, &row, ov.vertical, cfg, &reserves, &prefixes);
    set_overlay_needs_render(hwnd, false);
}

// Render 2x supersampled glyph coverage, box-filter down to window scale; the pipeline is window-free for tests.
#[allow(clippy::too_many_arguments)]
pub(crate) unsafe fn draw_frame(
    width: i32,
    height: i32,
    row: &FormattedRow,
    vertical: bool,
    pad: i32,
    text_rgb: (u32, u32, u32),
    font_height: i32,
    font_weight: i32,
    face: &[u16],
    line_pad: i32,
    reserves: Option<&FrameReserves>,
    prefixes: &CellPrefixes,
) -> Option<Vec<u32>> {
    if width <= 0 || height <= 0 {
        return None;
    }

    let screen_dc = GetDC(None);
    let mem_dc = CreateCompatibleDC(Some(screen_dc));
    if mem_dc.is_invalid() {
        if !screen_dc.is_invalid() {
            let _ = ReleaseDC(None, screen_dc);
        }
        log_event(
            "WARN",
            "render: no compatible DC for the supersample buffer",
        );
        return None;
    }

    const SS: i32 = 2;
    let sw = width * SS;
    let sh = height * SS;
    let mut ss_bmi = BITMAPINFO::default();
    ss_bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
    ss_bmi.bmiHeader.biWidth = sw;
    ss_bmi.bmiHeader.biHeight = -sh;
    ss_bmi.bmiHeader.biPlanes = 1;
    ss_bmi.bmiHeader.biBitCount = 32;
    ss_bmi.bmiHeader.biCompression = BI_RGB.0;
    let mut ss_bits: *mut std::ffi::c_void = std::ptr::null_mut();
    let Ok(ss_bmp) = CreateDIBSection(Some(mem_dc), &ss_bmi, DIB_RGB_COLORS, &mut ss_bits, None, 0)
    else {
        let _ = DeleteDC(mem_dc);
        let _ = ReleaseDC(None, screen_dc);
        return None;
    };
    if ss_bits.is_null() {
        let _ = DeleteObject(ss_bmp.into());
        let _ = DeleteDC(mem_dc);
        let _ = ReleaseDC(None, screen_dc);
        log_event(
            "WARN",
            "render: CreateDIBSection returned a null pixel buffer",
        );
        return None;
    }
    let old_ss_bmp = SelectObject(mem_dc, ss_bmp.into());
    let ss_font = create_font(font_height * SS, font_weight, face);
    let old_ss_font = SelectObject(mem_dc, ss_font.into());
    let ss_mono = create_font(font_height * SS, PREFIX_WEIGHT, &utf16(PREFIX_FACE));
    let ui_metrics = font_metrics(mem_dc, ss_font);
    let mono_metrics = font_metrics(mem_dc, ss_mono);
    let max_ascent = ui_metrics.tmAscent.max(mono_metrics.tmAscent);
    let max_descent = ui_metrics.tmDescent.max(mono_metrics.tmDescent);
    SetBkMode(mem_dc, TRANSPARENT);
    SetTextColor(mem_dc, COLORREF(0x00FF_FFFF));

    // SAFETY: CreateDIBSection returned a non-null buffer of `sw * sh` 32-bit
    // pixels (checked above), and every index below stays inside that count.
    let ss_px = ss_bits as *mut u32;
    let ss_n = (sw * sh) as usize;
    for i in 0..ss_n {
        *ss_px.add(i) = 0;
    }

    let fm = measure_frame(
        mem_dc,
        row,
        vertical,
        line_pad * SS,
        reserves,
        prefixes,
        ss_font,
        ss_mono,
    );
    let ss_line_h = sh / row.lines.len().max(1) as i32;
    let mut tops: Vec<(i32, i32)> = Vec::with_capacity(row.lines.len());
    if fm.line_heights.is_empty() {
        for i in 0..row.lines.len() {
            tops.push((i as i32 * ss_line_h, (i as i32 + 1) * ss_line_h));
        }
    } else {
        let mut acc = 0i32;
        for h in &fm.line_heights {
            tops.push((acc, acc + h));
            acc += h;
        }
    }
    let pad = pad * SS;
    for (i, line) in row.lines.iter().enumerate() {
        let (top, bottom) = tops.get(i).copied().unwrap_or((0, sh));
        if let Some(ref item_slots) = fm.item_slots {
            let total_w: i32 = item_slots.iter().sum();
            let mut x = (sw - total_w) / 2;
            for (j, item) in row.items.iter().enumerate() {
                let slot_right = x + item_slots[j];
                let align = if j + 1 == row.items.len() {
                    DT_RIGHT
                } else {
                    DT_LEFT
                };
                let prefix = prefixes.items.get(j).map(String::as_str).unwrap_or("");
                let split = draw_cell_runs(
                    mem_dc,
                    ss_font,
                    &ui_metrics,
                    ss_mono,
                    &mono_metrics,
                    max_ascent,
                    max_descent,
                    item,
                    prefix,
                    x,
                    slot_right,
                    top,
                    bottom,
                    align,
                );
                if !split {
                    SelectObject(mem_dc, ss_font.into());
                    let mut rc = RECT {
                        left: x,
                        top,
                        right: slot_right,
                        bottom,
                    };
                    let mut buf = utf16(item);
                    DrawTextW(
                        mem_dc,
                        &mut buf,
                        &mut rc,
                        DT_SINGLELINE | align | DT_VCENTER | DT_NOPREFIX,
                    );
                }
                x = slot_right;
            }
        } else if let Some(right_x) = fm.right_x {
            let prefix = prefixes.left_col.get(i).map(String::as_str).unwrap_or("");
            let split = draw_cell_runs(
                mem_dc,
                ss_font,
                &ui_metrics,
                ss_mono,
                &mono_metrics,
                max_ascent,
                max_descent,
                &line.left,
                prefix,
                pad,
                pad + right_x,
                top,
                bottom,
                DT_LEFT,
            );
            if !split {
                SelectObject(mem_dc, ss_font.into());
                let mut left_rc = RECT {
                    left: pad,
                    top,
                    right: pad + right_x,
                    bottom,
                };
                let mut lbuf = utf16(&line.left);
                DrawTextW(
                    mem_dc,
                    &mut lbuf,
                    &mut left_rc,
                    DT_SINGLELINE | DT_LEFT | DT_VCENTER | DT_NOPREFIX,
                );
            }
            if !line.right.is_empty() {
                let prefix = prefixes.right_col.get(i).map(String::as_str).unwrap_or("");
                let split = draw_cell_runs(
                    mem_dc,
                    ss_font,
                    &ui_metrics,
                    ss_mono,
                    &mono_metrics,
                    max_ascent,
                    max_descent,
                    &line.right,
                    prefix,
                    pad + right_x,
                    sw - pad,
                    top,
                    bottom,
                    DT_LEFT,
                );
                if !split {
                    SelectObject(mem_dc, ss_font.into());
                    let mut right_rc = RECT {
                        left: pad + right_x,
                        top,
                        right: sw - pad,
                        bottom,
                    };
                    let mut rbuf = utf16(&line.right);
                    DrawTextW(
                        mem_dc,
                        &mut rbuf,
                        &mut right_rc,
                        DT_SINGLELINE | DT_LEFT | DT_VCENTER | DT_NOPREFIX,
                    );
                }
            }
        } else if fm.multi_line {
            let text = line.render();
            let is_label = vertical && prefixes.labels.iter().any(|label| label == &line.left);
            if !is_label && !vertical {
                let prefix = prefixes.left_col.get(i).map(String::as_str).unwrap_or("");
                let split = draw_cell_runs(
                    mem_dc,
                    ss_font,
                    &ui_metrics,
                    ss_mono,
                    &mono_metrics,
                    max_ascent,
                    max_descent,
                    &text,
                    prefix,
                    pad,
                    sw - pad,
                    top,
                    bottom,
                    DT_LEFT,
                );
                if split {
                    continue;
                }
            }
            let font = if is_label { ss_mono } else { ss_font };
            SelectObject(mem_dc, font.into());
            let mut line_rc = RECT {
                left: pad,
                top,
                right: sw - pad,
                bottom,
            };
            let mut buf = utf16(&text);
            DrawTextW(
                mem_dc,
                &mut buf,
                &mut line_rc,
                DT_SINGLELINE | DT_LEFT | DT_VCENTER | DT_NOPREFIX,
            );
        } else {
            let text = line.render();
            SelectObject(mem_dc, ss_font.into());
            let mut line_rc = RECT {
                left: 0,
                top,
                right: sw,
                bottom,
            };
            let mut buf = utf16(&text);
            DrawTextW(
                mem_dc,
                &mut buf,
                &mut line_rc,
                DT_SINGLELINE | DT_CENTER | DT_VCENTER | DT_NOPREFIX,
            );
        }
    }

    SelectObject(mem_dc, old_ss_font);
    let _ = DeleteObject(ss_font.into());
    let _ = DeleteObject(ss_mono.into());

    let (tr, tg, tb) = text_rgb;
    let mut pixels = vec![0u32; (width * height) as usize];
    for y in 0..height {
        for x in 0..width {
            let mut acc = 0u32;
            for dy in 0..SS {
                for dx in 0..SS {
                    let sx = x * SS + dx;
                    let sy = y * SS + dy;
                    acc += *ss_px.add((sy * sw + sx) as usize) & 0xFF;
                }
            }
            let cov = acc / (SS * SS) as u32;
            let index = (y * width + x) as usize;
            if cov == 0 {
                pixels[index] = 0x0100_0000;
            } else {
                let mix = |glyph: u32| glyph * cov / 255;
                pixels[index] = (cov << 24) | (mix(tr) << 16) | (mix(tg) << 8) | mix(tb);
            }
        }
    }

    SelectObject(mem_dc, old_ss_bmp);
    let _ = DeleteObject(ss_bmp.into());
    let _ = DeleteDC(mem_dc);
    let _ = ReleaseDC(None, screen_dc);
    Some(pixels)
}

pub(crate) unsafe fn render_layered(
    hwnd: HWND,
    row: &FormattedRow,
    vertical: bool,
    cfg: &Config,
    reserves: &FrameReserves,
    prefixes: &CellPrefixes,
) {
    let mut win_rc = RECT::default();
    if GetWindowRect(hwnd, &mut win_rc).is_err() {
        return;
    }
    let w = win_rc.right - win_rc.left;
    let h = win_rc.bottom - win_rc.top;
    if w <= 0 || h <= 0 {
        return;
    }

    let (_, face) = ui_font();
    let dpi = overlay_dpi(hwnd);
    let pad = pad_px(dpi, vertical);
    let content_offset = if !vertical && reserves.has_slots() {
        pad + width_slack_px(dpi, vertical) / 2
    } else {
        pad
    };
    let Some(pixels) = draw_frame(
        w,
        h,
        row,
        vertical,
        content_offset,
        indicator_text_rgb(cfg),
        effective_font_height(dpi, vertical),
        TEXT_WEIGHT.load(Ordering::Relaxed),
        &face,
        scale_px(FRAME_LINE_PAD_PX, dpi),
        Some(reserves),
        prefixes,
    ) else {
        return;
    };

    let screen_dc = GetDC(None);
    let mem_dc = CreateCompatibleDC(Some(screen_dc));
    if mem_dc.is_invalid() {
        if !screen_dc.is_invalid() {
            let _ = ReleaseDC(None, screen_dc);
        }
        log_event("WARN", "render_layered: no compatible DC");
        return;
    }

    let mut bmi = BITMAPINFO::default();
    bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
    bmi.bmiHeader.biWidth = w;
    bmi.bmiHeader.biHeight = -h;
    bmi.bmiHeader.biPlanes = 1;
    bmi.bmiHeader.biBitCount = 32;
    bmi.bmiHeader.biCompression = BI_RGB.0;
    let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
    let Ok(bmp) = CreateDIBSection(Some(mem_dc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0) else {
        let _ = DeleteDC(mem_dc);
        let _ = ReleaseDC(None, screen_dc);
        return;
    };
    if bits.is_null() {
        let _ = DeleteObject(bmp.into());
        let _ = DeleteDC(mem_dc);
        let _ = ReleaseDC(None, screen_dc);
        log_event(
            "WARN",
            "render_layered: CreateDIBSection returned a null pixel buffer",
        );
        return;
    }
    // SAFETY: `bits` was checked non-null and sizes `w * h` 32-bit pixels, and
    // `pixels` was allocated for exactly those dimensions by the caller above.
    std::ptr::copy_nonoverlapping(pixels.as_ptr(), bits as *mut u32, pixels.len());

    let old_bmp = SelectObject(mem_dc, bmp.into());
    let src_pt = POINT { x: 0, y: 0 };
    let size = SIZE { cx: w, cy: h };
    let dst_pt = POINT {
        x: win_rc.left,
        y: win_rc.top,
    };
    let blend = BLENDFUNCTION {
        BlendOp: AC_SRC_OVER as u8,
        BlendFlags: 0,
        SourceConstantAlpha: 255,
        AlphaFormat: AC_SRC_ALPHA as u8,
    };
    match UpdateLayeredWindow(
        hwnd,
        None,
        Some(&dst_pt),
        Some(&size),
        Some(mem_dc),
        Some(&src_pt),
        COLORREF(0),
        Some(&blend),
        ULW_ALPHA,
    ) {
        Ok(()) => {
            with_overlay_mut(hwnd, |ov| ov.layered_fail_logged = false);
        }
        Err(e) => {
            if with_overlay_mut(hwnd, |ov| {
                !std::mem::replace(&mut ov.layered_fail_logged, true)
            })
            .unwrap_or(false)
            {
                log_event("WARN", &format!("UpdateLayeredWindow failed: {e}"));
            }
        }
    }

    SelectObject(mem_dc, old_bmp);
    let _ = DeleteObject(bmp.into());
    let _ = DeleteDC(mem_dc);
    let _ = ReleaseDC(None, screen_dc);
}

#[cfg(test)]
mod tests {
    use super::*;
    use sysvitals_core::format::Line;

    fn test_font() -> (i32, i32, Vec<u16>) {
        (-24, 400, utf16("Segoe UI"))
    }

    fn formatted(lines: &[(&str, &str)]) -> FormattedRow {
        FormattedRow {
            lines: lines
                .iter()
                .map(|(left, right)| Line {
                    left: (*left).to_string(),
                    right: (*right).to_string(),
                })
                .collect(),
            items: Vec::new(),
        }
    }

    fn render(row: &FormattedRow, width: i32, height: i32, vertical: bool) -> Vec<u32> {
        render_with(row, width, height, vertical, None, &CellPrefixes::default())
    }

    fn render_with_reserves(
        row: &FormattedRow,
        width: i32,
        height: i32,
        vertical: bool,
        reserves: Option<&FrameReserves>,
    ) -> Vec<u32> {
        render_with(
            row,
            width,
            height,
            vertical,
            reserves,
            &CellPrefixes::default(),
        )
    }

    fn render_with(
        row: &FormattedRow,
        width: i32,
        height: i32,
        vertical: bool,
        reserves: Option<&FrameReserves>,
        prefixes: &CellPrefixes,
    ) -> Vec<u32> {
        let (font_height, font_weight, face) = test_font();
        unsafe {
            draw_frame(
                width,
                height,
                row,
                vertical,
                6,
                (255, 255, 255),
                font_height,
                font_weight,
                &face,
                2,
                reserves,
                prefixes,
            )
            .expect("the offscreen pipeline must produce a frame")
        }
    }

    fn glyph_pixels(pixels: &[u32], width: usize) -> impl Iterator<Item = (usize, u32)> + '_ {
        pixels
            .iter()
            .copied()
            .enumerate()
            .filter(|(_, px)| (px >> 24) > 1)
            .map(move |(index, px)| (index % width, px))
    }

    fn measure(row: &FormattedRow, reserves: Option<&FrameReserves>) -> FrameMetrics {
        measure_with(row, reserves, &CellPrefixes::default())
    }

    fn measure_with(
        row: &FormattedRow,
        reserves: Option<&FrameReserves>,
        prefixes: &CellPrefixes,
    ) -> FrameMetrics {
        let (font_height, font_weight, face) = test_font();
        unsafe {
            let dc = GetDC(None);
            assert!(!dc.is_invalid(), "the test needs a screen DC");
            let font = create_font(font_height, font_weight, &face);
            let mono = create_font(-24, PREFIX_WEIGHT, &utf16(PREFIX_FACE));
            let metrics = measure_frame(dc, row, false, 2, reserves, prefixes, font, mono);
            let _ = DeleteObject(font.into());
            let _ = DeleteObject(mono.into());
            let _ = ReleaseDC(None, dc);
            metrics
        }
    }

    #[test]
    fn a_single_row_is_painted_centered_and_visible() {
        let row = formatted(&[("CPU 12%", "")]);
        let pixels = render(&row, 200, 32, false);
        assert_eq!(pixels.len(), 200 * 32);
        assert!(
            pixels.iter().all(|&px| (px >> 24) >= 1),
            "every pixel keeps the hit-test alpha"
        );
        assert!(
            pixels.iter().all(|&px| {
                let alpha = (px >> 24) & 0xFF;
                ((px >> 16) & 0xFF) <= alpha && ((px >> 8) & 0xFF) <= alpha && (px & 0xFF) <= alpha
            }),
            "premultiplied channels must not exceed alpha"
        );

        let xs: Vec<usize> = glyph_pixels(&pixels, 200).map(|(x, _)| x).collect();
        assert!(!xs.is_empty(), "the text must paint glyph pixels");
        assert!(
            *xs.iter().min().unwrap() > 10 && *xs.iter().max().unwrap() < 190,
            "centered text must keep a margin on both sides"
        );
        assert!(
            *xs.iter().min().unwrap() < 100 && *xs.iter().max().unwrap() > 100,
            "the row must straddle the horizontal center"
        );
    }

    #[test]
    fn a_dual_column_frame_paints_both_columns() {
        let row = formatted(&[("CPU 100%", "12%"), ("MEM 100%", "48%")]);
        let pixels = render(&row, 240, 48, false);
        let columns: Vec<usize> = glyph_pixels(&pixels, 240).map(|(x, _)| x).collect();
        assert!(
            columns.iter().any(|&x| x < 40),
            "the left column must paint near the left padding"
        );
        assert!(
            columns.iter().any(|&x| x > 60),
            "the right column must paint past the left column"
        );
    }

    #[test]
    fn a_frame_with_items_lays_out_the_single_row_gap() {
        let row = FormattedRow {
            lines: vec![Line::single("CPU 12%  MEM 48%")],
            items: vec!["CPU 12%".to_string(), "MEM 48%".to_string()],
        };
        let pixels = render(&row, 240, 32, false);
        assert!(glyph_pixels(&pixels, 240).count() > 0);
    }

    #[test]
    fn reserved_columns_keep_the_right_column_origin_fixed() {
        let reserves = FrameReserves {
            left_col: vec!["CPU 100%".to_string(), "MEM 100%".to_string()],
            right_col: vec!["U 8888 M/s".to_string(), "D 8888 M/s".to_string()],
            ..Default::default()
        };
        let narrow = formatted(&[("CPU 9%", "U 1.20 M/s"), ("MEM 45%", "D 2.30 M/s")]);
        let wide = formatted(&[("CPU 100%", "U 1.20 M/s"), ("MEM 45%", "D 2.30 M/s")]);
        let narrow_metrics = measure(&narrow, Some(&reserves));
        let wide_metrics = measure(&wide, Some(&reserves));
        assert_eq!(narrow_metrics.right_x, wide_metrics.right_x);
        assert_eq!(narrow_metrics.want_w, wide_metrics.want_w);
    }

    #[test]
    fn reserved_item_slots_keep_the_frame_width_fixed() {
        let reserves = FrameReserves {
            items: Some(vec!["CPU 100%".to_string()]),
            ..Default::default()
        };
        let narrow = FormattedRow {
            lines: vec![Line::single("CPU 9%")],
            items: vec!["CPU 9%".to_string()],
        };
        let wide = FormattedRow {
            lines: vec![Line::single("CPU 100%")],
            items: vec!["CPU 100%".to_string()],
        };
        let narrow_metrics = measure(&narrow, Some(&reserves));
        let wide_metrics = measure(&wide, Some(&reserves));
        assert_eq!(narrow_metrics.item_slots, wide_metrics.item_slots);
        assert_eq!(narrow_metrics.want_w, wide_metrics.want_w);

        let edge = |row: &FormattedRow| {
            glyph_pixels(
                &render_with_reserves(row, 200, 32, false, Some(&reserves)),
                200,
            )
            .map(|(x, _)| x)
            .max()
            .expect("the value must paint glyphs")
        };
        assert!(
            edge(&narrow).abs_diff(edge(&wide)) <= 1,
            "the last item must keep its right edge across value widths"
        );
    }

    #[test]
    fn reserves_use_the_widest_format_field_per_metric() {
        let mut cfg = Config::default();
        cfg.display.dual_row = false;
        let row = format_frame(&sample(), &cfg);
        let reserves = frame_reserves(&row, &cfg, false);
        let expected: Vec<String> = ["CPU: 100%", "MEM: 100%", "U: 8888 M/s", "D: 8888 M/s"]
            .into_iter()
            .map(str::to_string)
            .collect();
        assert_eq!(reserves.items.as_ref(), Some(&expected));
    }

    #[test]
    fn reserves_follow_the_dual_row_columns() {
        let cfg = Config::default();
        let row = format_frame(&sample(), &cfg);
        let reserves = frame_reserves(&row, &cfg, false);
        assert_eq!(
            reserves.left_col,
            vec!["CPU: 100%".to_string(), "MEM: 100%".to_string()]
        );
        assert_eq!(
            reserves.right_col,
            vec!["U: 8888 M/s".to_string(), "D: 8888 M/s".to_string()]
        );
    }

    fn sample() -> sysvitals_core::Snapshot {
        sysvitals_core::Snapshot {
            ts: 0,
            cpu_pct: 9.0,
            mem_pct: 45.0,
            up_bps: 1024.0,
            down_bps: 2048.0,
        }
    }

    #[test]
    fn an_empty_canvas_is_rejected_instead_of_panicking() {
        let row = formatted(&[("CPU 12%", "")]);
        let (font_height, font_weight, face) = test_font();
        let rendered = unsafe {
            draw_frame(
                0,
                32,
                &row,
                false,
                6,
                (255, 255, 255),
                font_height,
                font_weight,
                &face,
                2,
                None,
                &CellPrefixes::default(),
            )
        };
        assert!(rendered.is_none());
    }

    #[test]
    fn split_cell_cuts_the_configured_prefix_off_the_value() {
        assert_eq!(split_cell("CPU: 12%", "CPU:"), Some(("CPU:", "12%")));
        assert_eq!(split_cell("CPU: 100%", "CPU:"), Some(("CPU:", "100%")));
        assert_eq!(split_cell("CPU:", "CPU:"), Some(("CPU:", "")));
        assert_eq!(split_cell("CPU: 12%", ""), None);
        assert_eq!(split_cell("NET: 1.20 M/s", "CPU:"), None);
    }

    #[test]
    fn cell_prefixes_follow_the_current_layout() {
        let cfg = Config::default();
        let row = format_frame(&sample(), &cfg);
        let dual = cell_prefixes(&row, &cfg, false);
        assert_eq!(dual.left_col, vec!["CPU:", "MEM:"]);
        assert_eq!(dual.right_col, vec!["U:", "D:"]);

        let mut flat = Config::default();
        flat.display.dual_row = false;
        let flat_row = format_frame(&sample(), &flat);
        let single = cell_prefixes(&flat_row, &flat, false);
        assert_eq!(single.items, vec!["CPU:", "MEM:", "U:", "D:"]);

        let vertical = cell_prefixes(&flat_row, &flat, true);
        assert_eq!(vertical.labels, vec!["CPU:", "MEM:", "U:", "D:"]);
    }

    #[test]
    fn mono_prefixes_keep_the_last_item_edge_stable() {
        let reserves = FrameReserves {
            items: Some(vec!["CPU: 100%".to_string()]),
            ..Default::default()
        };
        let prefixes = CellPrefixes {
            items: vec!["CPU:".to_string()],
            ..Default::default()
        };
        let narrow = FormattedRow {
            lines: vec![Line::single("CPU: 9%")],
            items: vec!["CPU: 9%".to_string()],
        };
        let wide = FormattedRow {
            lines: vec![Line::single("CPU: 100%")],
            items: vec!["CPU: 100%".to_string()],
        };
        let narrow_metrics = measure_with(&narrow, Some(&reserves), &prefixes);
        let wide_metrics = measure_with(&wide, Some(&reserves), &prefixes);
        assert_eq!(narrow_metrics.item_slots, wide_metrics.item_slots);

        let edge = |row: &FormattedRow| {
            glyph_pixels(
                &render_with(row, 220, 32, false, Some(&reserves), &prefixes),
                220,
            )
            .map(|(x, _)| x)
            .max()
            .expect("the value must paint glyphs")
        };
        assert!(
            edge(&narrow).abs_diff(edge(&wide)) <= 1,
            "the last item must keep its right edge across value widths"
        );
    }

    #[test]
    fn mono_prefixes_survive_the_vertical_label_split() {
        let mut cfg = Config::default();
        cfg.display.dual_row = false;
        let row = format_frame_vertical(&sample(), &cfg);
        let prefixes = cell_prefixes(&row, &cfg, true);
        assert!(prefixes.labels.contains(&"CPU:".to_string()));
        let pixels = render_with(&row, 80, 200, true, None, &prefixes);
        assert!(
            glyph_pixels(&pixels, 80).count() > 0,
            "the vertical layout must still paint glyphs with mono labels"
        );
    }
}
