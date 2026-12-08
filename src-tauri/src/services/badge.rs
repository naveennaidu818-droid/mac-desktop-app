use std::sync::atomic::{AtomicU32, Ordering};
use tauri::{image::Image, AppHandle, Manager, Runtime};

static LAST_BADGE_COUNT: AtomicU32 = AtomicU32::new(u32::MAX);

/// 5x7 bitmap glyphs for digits 0-9 and '+' so Windows taskbar overlay badges render
/// crisply at 32x32 with zero external font dependencies.
const GLYPHS: &[(char, [u8; 7])] = &[
    ('0', [0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110]),
    ('1', [0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110]),
    ('2', [0b01110, 0b10001, 0b00001, 0b00110, 0b01000, 0b10000, 0b11111]),
    ('3', [0b11110, 0b00001, 0b00001, 0b01110, 0b00001, 0b00001, 0b11110]),
    ('4', [0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010]),
    ('5', [0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110]),
    ('6', [0b01110, 0b10000, 0b11110, 0b10001, 0b10001, 0b10001, 0b01110]),
    ('7', [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000]),
    ('8', [0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110]),
    ('9', [0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00001, 0b01110]),
    ('+', [0b00000, 0b00100, 0b00100, 0b11111, 0b00100, 0b00100, 0b00000]),
];

fn glyph_for(ch: char) -> Option<&'static [u8; 7]> {
    GLYPHS.iter().find(|(c, _)| *c == ch).map(|(_, g)| g)
}

/// Renders a 32x32 RGBA circular badge icon for the Windows taskbar overlay.
pub fn render_badge_rgba(count: u32) -> Vec<u8> {
    const SIZE: usize = 32;
    let mut rgba = vec![0u8; SIZE * SIZE * 4];
    let center = (SIZE as f32 - 1.0) / 2.0;
    let radius = 15.0_f32;

    for y in 0..SIZE {
        for x in 0..SIZE {
            let dx = x as f32 - center;
            let dy = y as f32 - center;
            let dist = (dx * dx + dy * dy).sqrt();
            let idx = (y * SIZE + x) * 4;
            if dist <= radius - 1.5 {
                // Red notification badge (#DC2626)
                rgba[idx] = 220;
                rgba[idx + 1] = 38;
                rgba[idx + 2] = 38;
                rgba[idx + 3] = 255;
            } else if dist <= radius {
                // Crisp white border
                rgba[idx] = 255;
                rgba[idx + 1] = 255;
                rgba[idx + 2] = 255;
                rgba[idx + 3] = 255;
            }
        }
    }

    let label = if count > 99 {
        "99+".to_string()
    } else {
        count.to_string()
    };

    let scale = if label.len() >= 3 { 1 } else { 2 };
    let char_w = 5 * scale;
    let char_h = 7 * scale;
    let gap = if label.len() >= 3 { 1 } else { 2 };
    let total_w = label.len() * char_w + (label.len().saturating_sub(1)) * gap;
    let start_x = (SIZE.saturating_sub(total_w)) / 2;
    let start_y = (SIZE.saturating_sub(char_h)) / 2;

    for (ci, ch) in label.chars().enumerate() {
        let Some(rows) = glyph_for(ch) else {
            continue;
        };
        let ox = start_x + ci * (char_w + gap);
        for (ry, row_bits) in rows.iter().enumerate() {
            for rx in 0..5 {
                if (row_bits >> (4 - rx)) & 1 == 1 {
                    for sy in 0..scale {
                        for sx in 0..scale {
                            let px = ox + rx * scale + sx;
                            let py = start_y + ry * scale + sy;
                            if px < SIZE && py < SIZE {
                                let idx = (py * SIZE + px) * 4;
                                rgba[idx] = 255;
                                rgba[idx + 1] = 255;
                                rgba[idx + 2] = 255;
                                rgba[idx + 3] = 255;
                            }
                        }
                    }
                }
            }
        }
    }

    rgba
}

fn apply_badge_to_window<R: Runtime>(app: &AppHandle<R>, count: u32) -> Result<(), String> {
    if let Some(window) = app.get_webview_window("main") {
        #[cfg(target_os = "windows")]
        {
            if count == 0 {
                window
                    .set_overlay_icon(None)
                    .map_err(|e| format!("Failed to clear overlay icon: {e}"))?;
            } else {
                let rgba = render_badge_rgba(count);
                let img = Image::new_owned(rgba, 32, 32);
                window
                    .set_overlay_icon(Some(img))
                    .map_err(|e| format!("Failed to set overlay icon: {e}"))?;
            }
        }

        #[cfg(not(target_os = "windows"))]
        {
            let badge = if count == 0 { None } else { Some(count as i64) };
            window
                .set_badge_count(badge)
                .map_err(|e| format!("Failed to set badge count: {e}"))?;
        }
    }

    if let Some(tray) = app.tray_by_id("main-tray") {
        let tooltip = if count == 0 {
            "VitelGlobal Desktop".to_string()
        } else {
            format!("VitelGlobal Desktop ({count} unread)")
        };
        let _ = tray.set_tooltip(Some(&tooltip));
    }

    Ok(())
}

/// Updates the native taskbar/dock unread badge and tray tooltip when the count changes.
pub fn update_unread_badge<R: Runtime>(app: &AppHandle<R>, count: u32) -> Result<(), String> {
    let prev = LAST_BADGE_COUNT.swap(count, Ordering::SeqCst);
    if count != 0 && prev == count {
        return Ok(());
    }
    log::info!("Updating unread badge count: {count}");
    apply_badge_to_window(app, count)
}

/// Re-applies the latest unread badge after restoring or showing the main window from tray.
pub fn reapply_unread_badge<R: Runtime>(app: &AppHandle<R>) {
    let count = LAST_BADGE_COUNT.load(Ordering::SeqCst);
    if count != u32::MAX {
        let _ = apply_badge_to_window(app, count);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_32x32_badge_rgba() {
        let single = render_badge_rgba(5);
        assert_eq!(single.len(), 32 * 32 * 4);
        let overflow = render_badge_rgba(120);
        assert_eq!(overflow.len(), 32 * 32 * 4);
    }
}
