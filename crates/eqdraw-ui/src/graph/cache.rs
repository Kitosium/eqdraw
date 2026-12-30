use std::collections::{BTreeMap, HashMap};

use eqdraw_core::eval::Frame;
use eqdraw_core::model::{
    AngleMode, Coordinates, Document, ExprId, Expression, ExpressionKind, GridMode,
};
use eqdraw_core::plot::raster::{DotBuffer, DotLayer};
use eqdraw_core::plot::scene::{Glyph, Grid, Ink};
use eqdraw_core::plot::{Contours, GridOptions, Scene, sample_explicit};

use super::GraphInfo;
use crate::layout::Rect;

#[derive(Debug, PartialEq)]
pub(super) struct GeometryKey {
    area: Rect,
    cell_aspect: Option<f64>,
    viewport: [u64; 4],
    angle: AngleMode,
    coordinates: Coordinates,
    grid: GridMode,
    axes: bool,
    labels: bool,
}

impl GeometryKey {
    pub(super) fn new(area: Rect, document: &Document, cell_aspect: Option<f64>) -> Self {
        let vp = document.viewport;
        let settings = document.settings;
        Self {
            area,
            cell_aspect,
            viewport: [vp.x_min, vp.x_max, vp.y_min, vp.y_max].map(f64::to_bits),
            angle: settings.angle,
            coordinates: settings.coordinates,
            grid: settings.grid,
            axes: settings.axes,
            labels: settings.labels,
        }
    }
}

#[derive(Debug)]
struct ExpressionKey {
    id: ExprId,
    source: String,
    kind: &'static str,
    visible: bool,
    slider: Option<(String, u64)>,
}

impl ExpressionKey {
    fn new(expression: &Expression) -> Self {
        Self {
            id: expression.id,
            source: expression.source.clone(),
            kind: expression.kind.as_str(),
            visible: expression.visible,
            slider: slider_binding(expression)
                .map(|(name, value)| (name.to_owned(), value.to_bits())),
        }
    }

    fn matches(&self, expression: &Expression) -> bool {
        self.id == expression.id
            && self.source == expression.source
            && self.kind == expression.kind.as_str()
            && self.visible == expression.visible
            && self
                .slider
                .as_ref()
                .map(|(name, bits)| (name.as_str(), *bits))
                == slider_binding(expression).map(|(name, value)| (name, value.to_bits()))
    }
}

fn slider_binding(expression: &Expression) -> Option<(&str, f64)> {
    let ExpressionKind::Slider { name, .. } = &expression.kind else {
        return None;
    };
    Some((name, expression.slider()?.1))
}

#[derive(Debug)]
struct Curve {
    index: usize,
    series: u8,
    frame: Frame,
    bindings: Vec<(u16, ExprId, f64)>,
    dots: DotLayer,
    marker: Option<(i32, i32)>,
    drawn: bool,
}

#[derive(Debug)]
pub(super) struct CachedScene {
    key: GeometryKey,
    expressions: Vec<ExpressionKey>,
    curves: Vec<Curve>,
    base: Grid,
    scratch: Option<DotBuffer>,
    contours: Contours,
    pub(super) scene: Scene,
    pub(super) info: GraphInfo,
    #[cfg(test)]
    pub(super) samples: usize,
}

impl CachedScene {
    pub(super) fn new(key: GeometryKey, document: &Document) -> Option<Self> {
        let Rect { width, height, .. } = key.area;
        let mut scene = if let Some(aspect) = key.cell_aspect {
            Scene::with_cell_aspect(document.viewport, width, height, aspect)?
        } else {
            Scene::new_unfitted(document.viewport, width, height)?
        };
        let grid = scene.draw_base(&GridOptions {
            coordinates: key.coordinates,
            mode: key.grid,
            axes: key.axes,
            labels: key.labels,
            min_gap: if width < 60 { 10.0 } else { 8.0 },
        });
        let mut info = GraphInfo {
            x_step: grid.x_step,
            y_step: grid.y_step,
            ..GraphInfo::default()
        };
        let sliders: HashMap<_, _> = document
            .expressions
            .iter()
            .filter_map(|expression| {
                slider_binding(expression).map(|(name, value)| (name, (expression.id, value)))
            })
            .collect();
        let mut curves = Vec::new();
        for (index, expression) in document.expressions.iter().enumerate() {
            if !expression.visible
                || !expression.kind.is_plottable()
                || expression.coordinate_error(key.coordinates).is_some()
            {
                continue;
            }
            if !matches!(
                expression.kind,
                ExpressionKind::Explicit
                    | ExpressionKind::Polar { .. }
                    | ExpressionKind::Inequality { .. }
                    | ExpressionKind::Definition { .. }
                    | ExpressionKind::Implicit
                    | ExpressionKind::Point
                    | ExpressionKind::Segment
            ) {
                info.unsupported += 1;
                continue;
            }
            let Some(compiled) = &expression.compiled else {
                continue;
            };
            let bindings = compiled
                .variables
                .iter()
                .filter_map(|(name, slot)| {
                    let &(id, initial) = sliders.get(name.as_str())?;
                    Some((*slot, id, initial))
                })
                .collect();
            let mut frame = compiled.frame();
            frame.angle = key.angle;
            curves.push(Curve {
                index,
                series: u8::try_from(index).ok()?,
                frame,
                bindings,
                dots: DotLayer::default(),
                marker: None,
                drawn: false,
            });
        }
        // bound total raster memory even for dense curves
        let dots = usize::from(width) * usize::from(height) * 8;
        let scratch = if curves.iter().any(|curve| !curve.bindings.is_empty())
            && dots.saturating_mul(curves.len() + 1) <= 4 * 1024 * 1024
        {
            Some(DotBuffer::recording(u32::from(width), u32::from(height))?)
        } else {
            None
        };
        Some(Self {
            key,
            expressions: document
                .expressions
                .iter()
                .map(ExpressionKey::new)
                .collect(),
            curves,
            base: scene.grid.clone(),
            scratch,
            contours: Contours::default(),
            scene,
            info,
            #[cfg(test)]
            samples: 0,
        })
    }

    pub(super) fn matches(&self, key: &GeometryKey, document: &Document) -> bool {
        &self.key == key
            && self.expressions.len() == document.expressions.len()
            && self
                .expressions
                .iter()
                .zip(&document.expressions)
                .all(|(key, expr)| key.matches(expr))
    }

    pub(super) fn update(
        &mut self,
        document: &Document,
        preview: &BTreeMap<ExprId, f64>,
        fresh: bool,
    ) -> bool {
        let direct = self.scratch.is_none();
        let redraw_all = fresh
            || (direct
                && self.curves.iter().any(|curve| {
                    curve.bindings.iter().any(|&(slot, id, initial)| {
                        let value = preview.get(&id).copied().unwrap_or(initial);
                        curve.frame.get(slot).to_bits() != value.to_bits()
                    })
                }));
        if direct && !redraw_all {
            return false;
        }
        if direct {
            self.scene.dots.clear();
        }
        let mut changed = redraw_all;
        for curve in &mut self.curves {
            let mut sample = redraw_all;
            for &(slot, id, initial) in &curve.bindings {
                let value = preview.get(&id).copied().unwrap_or(initial);
                if curve.frame.get(slot).to_bits() != value.to_bits() {
                    curve.frame.set(slot, value);
                    sample = true;
                }
            }
            if !sample {
                continue;
            }
            let Some(compiled) = &document.expressions[curve.index].compiled else {
                continue;
            };
            let projection = &self.scene.projection;
            let dots = self.scratch.as_mut().unwrap_or(&mut self.scene.dots);
            curve.drawn = if document.expressions[curve.index].kind == ExpressionKind::Point {
                curve.marker = compiled
                    .coordinate(&curve.frame, 0)
                    .map(|(x, y)| projection.to_cell(x, y));
                curve.marker.is_some()
            } else if document.expressions[curve.index].kind == ExpressionKind::Segment {
                if let (Some((x0, y0)), Some((x1, y1))) = (
                    compiled.coordinate(&curve.frame, 0),
                    compiled.coordinate(&curve.frame, 1),
                ) {
                    let (u, v) = projection.to_dot_f(x0, y0);
                    let (s, t) = projection.to_dot_f(x1, y1);
                    dots.line(u, v, s, t, curve.series);
                    true
                } else {
                    false
                }
            } else if let ExpressionKind::Polar {
                theta_min,
                theta_max,
            } = document.expressions[curve.index].kind
            {
                eqdraw_core::plot::sample_polar(
                    compiled,
                    &mut curve.frame,
                    theta_min..=theta_max,
                    projection,
                    curve.series,
                    dots,
                )
            } else if compiled.y_slot.is_some() {
                self.contours
                    .sample(compiled, &mut curve.frame, projection, curve.series, dots)
                    .segments
                    > 0
            } else if compiled.constant.is_some() {
                let value = eqdraw_core::eval(&compiled.ast, &curve.frame);
                let (_, y) = projection.to_dot_f(0.0, value);
                dots.line(0.0, y, f64::from(projection.dots_w - 1), y, curve.series);
                value.is_finite()
            } else {
                sample_explicit(
                    &compiled.ast,
                    &mut curve.frame,
                    compiled.x_slot,
                    projection,
                    curve.series,
                    dots,
                )
                .segments
                    > 0
            };
            if let Some(scratch) = &mut self.scratch {
                scratch.take_layer(&mut curve.dots);
            }
            changed = true;
            #[cfg(test)]
            {
                self.samples += 1;
            }
        }
        if changed {
            self.info.curves = self.curves.iter().filter(|curve| curve.drawn).count();
            if !fresh {
                self.scene.grid.clone_from(&self.base);
            }
            if !direct {
                self.scene.dots.clear();
                for curve in &self.curves {
                    self.scene.dots.overlay(&curve.dots, curve.series);
                }
            }
            self.scene.compose_curves();
            for curve in &self.curves {
                let Some((col, row)) = curve.marker else {
                    continue;
                };
                let expr = &document.expressions[curve.index];
                let grid = &mut self.scene.grid;
                if grid.get(col, row).is_none() {
                    continue;
                }
                let ink = Ink::Series(curve.series);
                if self.key.labels
                    && let Some(name) = expr.point_name()
                {
                    let width = i32::try_from(name.chars().count()).unwrap_or(i32::MAX);
                    let start = if col + width < i32::from(grid.cols()) {
                        col + 1
                    } else {
                        col - width
                    };
                    if start >= 0
                        && (start..start + width)
                            .all(|x| grid.get(x, row).is_some_and(|g| g.ch != '•'))
                    {
                        grid.put_text(start, row, name, ink);
                    }
                }
                grid.put(col, row, Glyph::new('•', ink));
            }
        }
        changed
    }
}
