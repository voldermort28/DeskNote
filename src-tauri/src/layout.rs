use crate::config::{atomic_write_string, layout_file_path};
use crate::models::{LayoutState, WindowGeometry};
use std::fs;

pub const DEFAULT_NOTE_WIDTH: f64 = 300.0;
pub const DEFAULT_NOTE_HEIGHT: f64 = 320.0;
pub const MIN_NOTE_WIDTH: f64 = 220.0;
pub const MIN_NOTE_HEIGHT: f64 = 180.0;

pub const DEFAULT_LIST_WIDTH: f64 = 380.0;
pub const DEFAULT_LIST_HEIGHT: f64 = 620.0;
pub const MIN_LIST_WIDTH: f64 = 320.0;
pub const MIN_LIST_HEIGHT: f64 = 420.0;

#[derive(Debug, Clone, Copy)]
pub struct ScreenRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl ScreenRect {
    pub fn contains_header_anchor(&self, geo: &WindowGeometry) -> bool {
        let header_mid_x = geo.x + geo.width * 0.5;
        let header_y = geo.y + 18.0;
        header_mid_x >= self.x + 20.0
            && header_mid_x <= self.x + self.width - 20.0
            && header_y >= self.y + 10.0
            && header_y <= self.y + self.height - 20.0
    }
}

pub fn load_layout() -> LayoutState {
    let path = layout_file_path();
    if let Ok(raw) = fs::read_to_string(&path) {
        if let Ok(layout) = serde_json::from_str::<LayoutState>(&raw) {
            return layout;
        }
    }
    LayoutState::default()
}

pub fn save_layout(layout: &LayoutState) -> Result<(), String> {
    let path = layout_file_path();
    let json = serde_json::to_string_pretty(layout)
        .map_err(|e| format!("Failed to serialize layout: {e}"))?;
    atomic_write_string(&path, &json)
}

pub fn clamp_geometry_to_screens(
    geo: &WindowGeometry,
    screens: &[ScreenRect],
    min_w: f64,
    min_h: f64,
) -> WindowGeometry {
    let mut result = *geo;
    result.width = result.width.max(min_w);
    result.height = result.height.max(min_h);

    let Some(primary) = screens.first() else {
        return result;
    };

    // Keep as-is if header anchor is comfortably visible on any active screen
    if screens.iter().any(|s| s.contains_header_anchor(&result)) {
        return result;
    }

    // Clamp onto primary screen with safe macOS menu bar margin (top 40px)
    let safe_top = primary.y + 40.0;
    let max_x = (primary.x + primary.width - result.width - 20.0).max(primary.x + 20.0);
    let max_y = (primary.y + primary.height - result.height - 20.0).max(safe_top);

    result.x = result.x.clamp(primary.x + 20.0, max_x);
    result.y = result.y.clamp(safe_top, max_y);
    result
}

pub fn next_cascade_geometry(
    layout: &LayoutState,
    screens: &[ScreenRect],
) -> WindowGeometry {
    let primary = screens.first().copied().unwrap_or(ScreenRect {
        x: 0.0,
        y: 0.0,
        width: 1440.0,
        height: 900.0,
    });

    let open_count = layout.windows.values().filter(|w| w.is_open).count() as f64;
    let step = (open_count % 8.0) * 32.0;

    // Position new sticky notes comfortably to the right of the Central Hub
    let base_x = layout
        .notes_list
        .map(|list| list.x + list.width + 24.0)
        .unwrap_or(primary.x + 440.0);
    let base_y = layout
        .notes_list
        .map(|list| list.y)
        .unwrap_or(primary.y + 80.0);

    let raw = WindowGeometry {
        x: base_x + step,
        y: base_y + step,
        width: DEFAULT_NOTE_WIDTH,
        height: DEFAULT_NOTE_HEIGHT,
        is_open: true,
        always_on_top: false,
    };

    clamp_geometry_to_screens(&raw, screens, MIN_NOTE_WIDTH, MIN_NOTE_HEIGHT)
}

pub fn default_list_geometry(screens: &[ScreenRect]) -> WindowGeometry {
    let primary = screens.first().copied().unwrap_or(ScreenRect {
        x: 0.0,
        y: 0.0,
        width: 1440.0,
        height: 900.0,
    });

    let raw = WindowGeometry {
        x: primary.x + 60.0,
        y: primary.y + 80.0,
        width: DEFAULT_LIST_WIDTH,
        height: DEFAULT_LIST_HEIGHT,
        is_open: true,
        always_on_top: false,
    };
    clamp_geometry_to_screens(&raw, screens, MIN_LIST_WIDTH, MIN_LIST_HEIGHT)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clamps_offscreen_window_back_to_primary_monitor() {
        let screens = vec![ScreenRect {
            x: 0.0,
            y: 0.0,
            width: 1440.0,
            height: 900.0,
        }];
        let offscreen = WindowGeometry {
            x: 2800.0,
            y: -200.0,
            width: 180.0,
            height: 120.0,
            is_open: true,
            always_on_top: false,
        };
        let clamped = clamp_geometry_to_screens(
            &offscreen,
            &screens,
            MIN_NOTE_WIDTH,
            MIN_NOTE_HEIGHT,
        );
        assert!(clamped.width >= MIN_NOTE_WIDTH);
        assert!(clamped.height >= MIN_NOTE_HEIGHT);
        assert!(clamped.x >= 20.0 && clamped.x <= 1440.0 - clamped.width);
        assert!(clamped.y >= 40.0 && clamped.y <= 900.0 - clamped.height);
    }

    #[test]
    fn preserves_window_on_secondary_display() {
        let screens = vec![
            ScreenRect {
                x: 0.0,
                y: 0.0,
                width: 1440.0,
                height: 900.0,
            },
            ScreenRect {
                x: 1440.0,
                y: 0.0,
                width: 2560.0,
                height: 1440.0,
            },
        ];
        let on_second = WindowGeometry {
            x: 1800.0,
            y: 200.0,
            width: 320.0,
            height: 360.0,
            is_open: true,
            always_on_top: false,
        };
        let clamped = clamp_geometry_to_screens(
            &on_second,
            &screens,
            MIN_NOTE_WIDTH,
            MIN_NOTE_HEIGHT,
        );
        assert_eq!(clamped.x, 1800.0);
        assert_eq!(clamped.y, 200.0);
    }
}
