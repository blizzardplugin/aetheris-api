//! Geometria pura, testavel sem UIKit. Todos os valores sao pontos, nao pixels.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Size {
    pub width: f64,
    pub height: f64,
}
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Rect {
    pub origin: Point,
    pub size: Size,
}
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Insets {
    pub top: f64,
    pub left: f64,
    pub bottom: f64,
    pub right: f64,
}

#[derive(Clone, Copy, Debug)]
pub struct Layout {
    pub panel: Rect,
    pub title: Rect,
    pub text: Rect,
    pub close: Rect,
    pub copy: Rect,
    pub share: Rect,
}

fn rect(x: f64, y: f64, width: f64, height: f64) -> Rect {
    Rect {
        origin: Point { x, y },
        size: Size { width, height },
    }
}

pub fn panel_layout(bounds: Rect, safe: Insets) -> Option<Layout> {
    let values = [
        bounds.size.width,
        bounds.size.height,
        safe.top,
        safe.left,
        safe.bottom,
        safe.right,
    ];
    if values.iter().any(|n| !n.is_finite() || *n < 0.0) {
        return None;
    }
    let width = bounds.size.width - safe.left - safe.right - 16.0;
    let height = bounds.size.height - safe.top - safe.bottom - 16.0;
    if width < 260.0 || height < 180.0 {
        return None;
    }
    Some(Layout {
        panel: rect(safe.left + 8.0, safe.top + 8.0, width, height),
        title: rect(12.0, 8.0, width - 100.0, 34.0),
        close: rect(width - 76.0, 8.0, 64.0, 34.0),
        text: rect(12.0, 50.0, width - 24.0, height - 116.0),
        copy: rect(12.0, height - 54.0, 104.0, 40.0),
        share: rect(128.0, height - 54.0, (width - 140.0).min(168.0), 40.0),
    })
}

pub fn collapsed_frame() -> Rect {
    rect(18.0, 100.0, 52.0, 44.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn verify(width: f64, height: f64, safe: Insets) {
        let layout = panel_layout(rect(0.0, 0.0, width, height), safe).unwrap();
        assert!(layout.panel.origin.x >= safe.left);
        assert!(layout.panel.origin.y >= safe.top);
        assert!(layout.panel.origin.x + layout.panel.size.width <= width - safe.right);
        assert!(layout.panel.origin.y + layout.panel.size.height <= height - safe.bottom);
        for child in [
            layout.title,
            layout.text,
            layout.close,
            layout.copy,
            layout.share,
        ] {
            assert!(child.origin.x >= 0.0 && child.origin.y >= 0.0);
            assert!(child.size.width > 0.0 && child.size.height > 0.0);
            assert!(child.origin.x + child.size.width <= layout.panel.size.width);
            assert!(child.origin.y + child.size.height <= layout.panel.size.height);
        }
        assert!(layout.title.origin.x + layout.title.size.width <= layout.close.origin.x);
        assert!(layout.text.origin.y + layout.text.size.height <= layout.copy.origin.y);
        assert!(layout.copy.origin.x + layout.copy.size.width <= layout.share.origin.x);
    }
    #[test]
    fn portrait_keeps_buttons_and_report_inside_safe_area() {
        verify(
            390.0,
            844.0,
            Insets {
                top: 59.0,
                left: 0.0,
                bottom: 34.0,
                right: 0.0,
            },
        );
    }
    #[test]
    fn landscape_keeps_controls_away_from_notch_and_home_indicator() {
        verify(
            844.0,
            390.0,
            Insets {
                top: 0.0,
                left: 59.0,
                bottom: 21.0,
                right: 59.0,
            },
        );
    }
    #[test]
    fn compact_iphone_keeps_report_scrollable_and_buttons_separate() {
        verify(
            320.0,
            568.0,
            Insets {
                top: 20.0,
                left: 0.0,
                bottom: 0.0,
                right: 0.0,
            },
        );
    }
    #[test]
    fn rejects_invalid_or_still_collapsed_window_instead_of_drawing_invisibly() {
        let safe = Insets {
            top: 0.0,
            left: 0.0,
            bottom: 0.0,
            right: 0.0,
        };
        assert!(panel_layout(collapsed_frame(), safe).is_none());
        assert!(panel_layout(rect(0.0, 0.0, f64::NAN, 844.0), safe).is_none());
    }
}
