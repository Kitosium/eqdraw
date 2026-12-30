use crate::layout::Rect;
use crate::theme::Token;
use crate::widgets::Painter;
use std::collections::BTreeMap;

use eqdraw_core::model::{Document, ExprId, MAX_EXPRESSIONS};
use eqdraw_core::plot::Scene;
use eqdraw_core::plot::scene::Ink;

mod cache;
use cache::{CachedScene, GeometryKey};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GraphInfo {
    pub x_step: Option<f64>,
    pub y_step: Option<f64>,
    pub curves: usize,
    pub unsupported: usize,
}

#[derive(Debug, Default)]
pub struct GraphCache {
    cached: Option<CachedScene>,
    builds: usize,
}

impl GraphCache {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            cached: None,
            builds: 0,
        }
    }

    pub fn draw(
        &mut self,
        painter: &mut Painter<'_>,
        area: Rect,
        document: &Document,
    ) -> GraphInfo {
        self.draw_with(painter, area, document, true)
    }

    pub fn draw_with(
        &mut self,
        painter: &mut Painter<'_>,
        area: Rect,
        document: &Document,
        fit_aspect: bool,
    ) -> GraphInfo {
        self.paint(painter, area, document, fit_aspect, &BTreeMap::new())
    }

    pub(crate) fn draw_preview(
        &mut self,
        painter: &mut Painter<'_>,
        area: Rect,
        document: &Document,
        preview: &BTreeMap<ExprId, f64>,
    ) -> GraphInfo {
        self.paint(painter, area, document, true, preview)
    }

    fn paint(
        &mut self,
        painter: &mut Painter<'_>,
        area: Rect,
        document: &Document,
        fit_aspect: bool,
        preview: &BTreeMap<ExprId, f64>,
    ) -> GraphInfo {
        if area.width < 2 || area.height < 2 {
            return GraphInfo::default();
        }
        let key = GeometryKey::new(area, document, fit_aspect.then_some(painter.cell_aspect));
        let fresh = self
            .cached
            .as_ref()
            .is_none_or(|cached| !cached.matches(&key, document));
        if fresh {
            self.cached = CachedScene::new(key, document);
        }
        let Some(cached) = &mut self.cached else {
            return GraphInfo::default();
        };
        if cached.update(document, preview, fresh) {
            self.builds = self.builds.saturating_add(1);
        }
        blit(painter, area, &cached.scene, document);
        cached.info
    }

    #[must_use]
    pub const fn builds(&self) -> usize {
        self.builds
    }
}

pub fn draw(painter: &mut Painter<'_>, area: Rect, document: &Document) -> GraphInfo {
    draw_with(painter, area, document, true)
}

pub fn draw_with(
    painter: &mut Painter<'_>,
    area: Rect,
    document: &Document,
    fit_aspect: bool,
) -> GraphInfo {
    GraphCache::new().draw_with(painter, area, document, fit_aspect)
}

fn blit(painter: &mut Painter<'_>, area: Rect, scene: &Scene, document: &Document) {
    let mut styles = [painter.series(1, Token::BgBase); MAX_EXPRESSIONS];
    for (style, expression) in styles.iter_mut().zip(&document.expressions) {
        if expression.visible && expression.compiled.is_some() {
            *style = painter.expression_style(expression, Token::BgBase);
        }
    }
    let major = painter.ink_style(Ink::GridMajor, Token::BgBase);
    let dots = painter.ink_style(Ink::GridDot, Token::BgBase);
    let axis = painter.ink_style(Ink::Axis, Token::BgBase);
    for row in 0..scene.grid.rows() {
        for col in 0..scene.grid.cols() {
            let Some(glyph) = scene.grid.get(i32::from(col), i32::from(row)) else {
                continue;
            };
            if glyph.ch == ' ' || glyph.ch == '\u{2800}' {
                continue;
            }
            let style = match glyph.ink {
                Ink::Series(index) => styles.get(usize::from(index)).copied().unwrap_or(styles[0]),
                Ink::GridMajor => major,
                Ink::GridDot => dots,
                Ink::Axis => axis,
                ink => painter.ink_style(ink, Token::BgBase),
            };
            let ch = if painter.ascii() && matches!(glyph.ink, Ink::GridMajor | Ink::GridDot) {
                '.'
            } else {
                glyph.ch
            };
            painter.put(
                i32::from(area.x) + i32::from(col),
                i32::from(area.y) + i32::from(row),
                ch,
                style,
            );
        }
    }
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use super::{GraphCache, draw};
    use crate::layout::Rect;
    use crate::theme::Theme;
    use crate::widgets::Painter;
    use eqdraw_core::model::Document;
    use eqdraw_core::model::settings::Flavour;
    use eqdraw_term::cell::Surface;
    use eqdraw_term::color::ColorDepth;
    use eqdraw_term::width::WidthMode;
    fn document(expressions: &[&str]) -> Document {
        let mut document = Document::new("test");
        for source in expressions {
            assert!(document.add(*source).is_some());
        }
        document
    }

    fn render(document: &Document, width: u16, height: u16, ascii: bool) -> Surface {
        let mut surface = Surface::new(width, height).expect("surface");
        let theme = Theme::new(Flavour::Mocha, ColorDepth::Truecolor);
        let mut painter = Painter::new(&mut surface, theme, WidthMode::Auto, ascii);
        let info = draw(&mut painter, Rect::new(0, 0, width, height), document);
        assert!(info.x_step.is_some(), "grid should be drawn");
        surface
    }

    fn all_text(surface: &Surface) -> String {
        let mut text = String::new();
        for row in 0..surface.rows() {
            text.push_str(&surface.row_text(row));
            text.push('\n');
        }
        text
    }

    #[test]
    fn a_sine_curve_renders_braille() {
        let document = document(&["y=sin(x)"]);
        let surface = render(&document, 60, 20, false);
        let text = all_text(&surface);
        assert!(
            text.chars()
                .any(|ch| ('\u{2801}'..='\u{28FF}').contains(&ch)),
            "expected braille output:\n{text}"
        );
    }

    #[test]
    fn the_grid_and_labels_appear_on_an_empty_document() {
        let document = document(&[]);
        let surface = render(&document, 60, 20, false);
        let text = all_text(&surface);
        assert!(!text.contains(['─', '│', '┼', '·']));
        assert!(
            text.chars()
                .any(|ch| ('\u{2801}'..='\u{28ff}').contains(&ch))
        );
        assert!(text.contains('0'), "tick labels should be drawn:\n{text}");
        assert!(
            !text
                .chars()
                .any(|ch| matches!(ch, '┌' | '┐' | '└' | '┘' | '╭' | '╮' | '╰' | '╯')),
            "the canvas must not draw boxes:\n{text}"
        );
    }

    #[test]
    fn ascii_grid_uses_only_dots() {
        let mut doc = document(&[]);
        doc.settings.axes = false;
        doc.settings.labels = false;
        let text = all_text(&render(&doc, 60, 20, true));
        assert!(text.contains("..."));
        assert!(text.chars().all(|ch| ch.is_whitespace() || ch == '.'));
    }

    #[test]
    fn ascii_mode_never_emits_non_ascii_cells() {
        let document = document(&["y=sin(x)"]);
        let surface = render(&document, 50, 16, true);
        let text = all_text(&surface);
        assert!(
            text.is_ascii(),
            "non-ASCII glyph leaked into ascii mode:\n{text}"
        );
    }

    #[test]
    fn hidden_expressions_do_not_raise_the_curve_count() {
        let mut document = document(&["y=sin(x)"]);
        document.expressions[0].visible = false;
        let mut surface = Surface::new(40, 12).expect("surface");
        let theme = Theme::new(Flavour::Mocha, ColorDepth::Truecolor);
        let mut painter = Painter::new(&mut surface, theme, WidthMode::Auto, false);
        let info = draw(&mut painter, Rect::new(0, 0, 40, 12), &document);
        assert_eq!(info.curves, 0);
    }

    #[test]
    fn the_graph_is_clipped_to_its_rectangle() {
        let document = document(&["y=sin(x)"]);
        let mut surface = Surface::new(40, 12).expect("surface");
        let theme = Theme::new(Flavour::Mocha, ColorDepth::Truecolor);
        let mut painter = Painter::new(&mut surface, theme, WidthMode::Auto, false);
        draw(&mut painter, Rect::new(5, 2, 20, 6), &document);
        for row in 0..surface.rows() {
            let text = surface.row_text(row);
            if !(2..8).contains(&row) {
                assert!(
                    text.trim().is_empty(),
                    "row {row} outside the graph: {text:?}"
                );
            }
            assert!(text.chars().skip(25).all(char::is_whitespace));
        }
    }

    #[test]
    fn a_degenerate_area_is_ignored() {
        let document = document(&["y=sin(x)"]);
        let mut surface = Surface::new(10, 4).expect("surface");
        let theme = Theme::new(Flavour::Mocha, ColorDepth::Truecolor);
        let mut painter = Painter::new(&mut surface, theme, WidthMode::Auto, false);
        assert_eq!(
            draw(&mut painter, Rect::new(0, 0, 1, 1), &document),
            super::GraphInfo::default()
        );
    }

    #[test]
    fn polar_curves_are_sampled() {
        let mut document = document(&["r=sin(theta)", "r=3*cos(4*θ)", "y=x", "r=x"]);
        document.settings.coordinates = eqdraw_core::model::Coordinates::Polar;
        let mut surface = Surface::new(40, 12).expect("surface");
        let theme = Theme::new(Flavour::Mocha, ColorDepth::Truecolor);
        let mut painter = Painter::new(&mut surface, theme, WidthMode::Auto, false);
        let info = draw(&mut painter, Rect::new(0, 0, 40, 12), &document);
        assert_eq!(info.unsupported, 0);
        assert_eq!(info.curves, 2);
        document.settings.coordinates = eqdraw_core::model::Coordinates::Cartesian;
        assert_eq!(
            draw(&mut painter, Rect::new(0, 0, 40, 12), &document).curves,
            1
        );
    }

    fn render_cached(
        cache: &mut GraphCache,
        document: &Document,
        width: u16,
        height: u16,
    ) -> Surface {
        let mut surface = Surface::new(width, height).expect("surface");
        let theme = Theme::new(Flavour::Mocha, ColorDepth::Truecolor);
        let mut painter = Painter::new(&mut surface, theme, WidthMode::Auto, false);
        cache.draw(&mut painter, Rect::new(0, 0, width, height), document);
        surface
    }

    #[test]
    fn the_cache_reuses_the_scene_until_the_document_changes() {
        let mut document = document(&["y=sin(x)"]);
        let id = document.expressions[0].id;
        let mut cache = GraphCache::new();
        let first = render_cached(&mut cache, &document, 60, 20);
        assert_eq!(cache.builds(), 1);
        let second = render_cached(&mut cache, &document, 60, 20);
        assert_eq!(cache.builds(), 1, "unchanged document rebuilt the scene");
        assert_eq!(all_text(&first), all_text(&second));
        assert!(document.set_source(id, "y=cos(x)"));
        let third = render_cached(&mut cache, &document, 60, 20);
        assert_eq!(cache.builds(), 2, "edited source kept the stale scene");
        assert_ne!(all_text(&first), all_text(&third));
        let fourth = render_cached(&mut cache, &document, 50, 20);
        assert_eq!(cache.builds(), 3, "resized canvas kept the stale scene");
        assert!(fourth.rows() > 0);
    }

    #[test]
    fn circles_keep_equal_pixel_diameters_after_a_font_change() {
        let doc = document(&["x^2+y^2=4"]);
        let mut cache = GraphCache::new();
        let mut surface = Surface::new(80, 36).expect("surface");
        let theme = Theme::new(Flavour::Mocha, ColorDepth::Truecolor);
        for height in [24.0, 27.0] {
            let mut painter = Painter::new(&mut surface, theme, WidthMode::Auto, false)
                .with_cell_aspect(height / 12.0);
            cache.draw(&mut painter, Rect::new(0, 0, 80, 36), &doc);
            let p = cache.cached.as_ref().expect("scene").scene.projection;
            let (left, top) = p.to_dot_f(-2.0, 2.0);
            let (right, bottom) = p.to_dot_f(2.0, -2.0);
            let width_px = (right - left) * 12.0 / 2.0;
            let height_px = (bottom - top) * height / 4.0;
            assert!((width_px - height_px).abs() < 1e-9);
        }
        assert_eq!(cache.builds(), 2);
    }

    #[test]
    fn changing_coordinates_and_angle_rebuilds_the_graph() {
        let mut doc = document(&["y=sin(90)"]);
        let mut cache = GraphCache::new();
        let before = all_text(&render_cached(&mut cache, &doc, 80, 32));
        doc.settings.angle = eqdraw_core::AngleMode::Degrees;
        let degrees = all_text(&render_cached(&mut cache, &doc, 80, 32));
        assert_ne!(before, degrees);
        doc.settings.coordinates = eqdraw_core::model::Coordinates::Polar;
        let polar = all_text(&render_cached(&mut cache, &doc, 80, 32));
        assert_ne!(degrees, polar);
        assert_eq!(cache.builds(), 3);
    }

    #[test]
    fn the_cache_notices_viewport_and_setting_changes() {
        let mut document = document(&["y=sin(x)"]);
        let mut cache = GraphCache::new();
        render_cached(&mut cache, &document, 60, 20);
        assert_eq!(cache.builds(), 1);
        document.viewport =
            eqdraw_core::plot::Viewport::new(-5.0, 5.0, -3.0, 3.0).expect("viewport");
        render_cached(&mut cache, &document, 60, 20);
        assert_eq!(cache.builds(), 2, "viewport change was ignored");
        document.settings.labels = !document.settings.labels;
        render_cached(&mut cache, &document, 60, 20);
        assert_eq!(cache.builds(), 3, "label setting change was ignored");
        document.expressions[0].visible = false;
        render_cached(&mut cache, &document, 60, 20);
        assert_eq!(cache.builds(), 4, "visibility change was ignored");
    }

    #[test]
    fn moving_a_point_updates_its_segment_but_not_the_other_endpoint() {
        let doc = document(&["A(t_1; 2)", "B(4; -2)", "AB=(A, B)", "t_1=1"]);
        let mut cache = GraphCache::new();
        let initial = render_cached(&mut cache, &doc, 60, 20);
        let mut surface = Surface::new(60, 20).expect("surface");
        let theme = Theme::new(Flavour::Mocha, ColorDepth::Truecolor);
        let mut painter = Painter::new(&mut surface, theme, WidthMode::Auto, false);
        let preview = std::collections::BTreeMap::from([(doc.expressions[3].id, -4.0)]);
        let info = cache.draw_preview(&mut painter, Rect::new(0, 0, 60, 20), &doc, &preview);
        assert_eq!(info.curves, 3);
        assert_eq!(cache.cached.as_ref().expect("scene").samples, 5);
        assert_ne!(all_text(&initial), all_text(&surface));
        let expected = document(&["A(-4; 2)", "B(4; -2)", "AB=[(-4;2), (4;-2)]"]);
        assert_eq!(
            all_text(&surface),
            all_text(&render(&expected, 60, 20, false))
        );
    }

    #[test]
    fn only_curves_bound_to_a_changed_slider_are_sampled_again() {
        let doc = document(&["y=ax+2", "y=sin(x)", "a=1", "y=a*cos(x)", "b=3"]);
        let mut cache = GraphCache::new();
        let first = render_cached(&mut cache, &doc, 60, 20);
        let mut surface = Surface::new(60, 20).expect("surface");
        let theme = Theme::new(Flavour::Mocha, ColorDepth::Truecolor);
        let area = Rect::new(0, 0, 60, 20);
        let mut preview = std::collections::BTreeMap::from([(doc.expressions[4].id, -2.0)]);
        let mut painter = Painter::new(&mut surface, theme, WidthMode::Auto, false);
        cache.draw_preview(&mut painter, area, &doc, &preview);
        assert_eq!(cache.builds(), 1);
        assert_eq!(cache.cached.as_ref().expect("scene").samples, 3);
        preview.insert(doc.expressions[2].id, -2.0);
        surface.clear();
        let mut painter = Painter::new(&mut surface, theme, WidthMode::Auto, false);
        let info = cache.draw_preview(&mut painter, area, &doc, &preview);
        assert_eq!(info.curves, 3);
        assert_eq!(cache.cached.as_ref().expect("scene").samples, 5);
        assert_ne!(all_text(&surface), all_text(&first));
        let expected = document(&["y=-2*x+2", "y=sin(x)", "a=-2", "y=-2*cos(x)"]);
        assert_eq!(
            all_text(&surface),
            all_text(&render(&expected, 60, 20, false))
        );
        let restored = render_cached(&mut cache, &doc, 60, 20);
        assert_eq!(all_text(&restored), all_text(&first));
    }

    #[test]
    fn slider_driven_contours_reuse_the_grid_and_preserve_other_curves() {
        let doc = document(&["x^2+y^2=t_1", "t_1=1, [10, 20]", "g(x)=2x*ln(x)", "y=g(2)"]);
        let mut cache = GraphCache::new();
        let before = render_cached(&mut cache, &doc, 80, 24);
        let mut surface = Surface::new(80, 24).expect("surface");
        let theme = Theme::new(Flavour::Mocha, ColorDepth::Truecolor);
        let mut painter = Painter::new(&mut surface, theme, WidthMode::Auto, false);
        let preview = std::collections::BTreeMap::from([(doc.expressions[1].id, 16.0)]);
        let info = cache.draw_preview(&mut painter, Rect::new(0, 0, 80, 24), &doc, &preview);
        assert_eq!(info.curves, 3);
        assert_eq!(cache.cached.as_ref().expect("scene").samples, 4);
        assert_ne!(all_text(&surface), all_text(&before));
        let reference = document(&["x^2+y^2=16", "g(x)=2x*ln(x)", "y=4*ln(2)"]);
        assert_eq!(
            all_text(&surface),
            all_text(&render(&reference, 80, 24, false))
        );
    }

    #[test]
    fn custom_rgb_recolours_only_the_requested_curve_even_when_slots_match() {
        let mut doc = document(&["y=x", "y=-x"]);
        doc.expressions[1].slot = 1;
        let mut cache = GraphCache::new();
        let _ = render_cached(&mut cache, &doc, 50, 20);
        doc.expressions[1].color_override = Some(eqdraw_core::model::Rgb::new(1, 2, 3));
        let frame = render_cached(&mut cache, &doc, 50, 20);
        assert_eq!(cache.builds(), 1);
        let theme = Theme::new(Flavour::Mocha, ColorDepth::Truecolor);
        for colour in [
            theme.series(1),
            eqdraw_term::color::Color::Rgb(eqdraw_term::color::Rgb::new(1, 2, 3)),
        ] {
            assert!((0..20).any(|row| {
                (0..50).any(|col| frame.get(col, row).is_some_and(|cell| cell.fg == colour))
            }));
        }
    }

    #[test]
    fn the_curve_uses_its_series_colour() {
        let document = document(&["y=sin(x)"]);
        let mut surface = Surface::new(60, 20).expect("surface");
        let theme = Theme::new(Flavour::Mocha, ColorDepth::Truecolor);
        let mut painter = Painter::new(&mut surface, theme, WidthMode::Auto, false);
        draw(&mut painter, Rect::new(0, 0, 60, 20), &document);
        let expected = theme.series(1);
        let found = (0..surface.rows()).any(|row| {
            (0..surface.cols()).any(|col| {
                surface
                    .get(i32::from(col), i32::from(row))
                    .is_some_and(|cell| cell.fg == expected)
            })
        });
        assert!(found, "no cell used the first series colour");
    }
}
