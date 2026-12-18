//! damage-diffed frame output

use crate::ansi::{CLEAR, HOME, RESET, push_cell, push_cursor};
use crate::cell::Surface;
use crate::color::ColorDepth;

/// renders the damage between `previous` and `current`.
#[must_use]
pub fn render(previous: &Surface, current: &Surface, depth: ColorDepth) -> String {
    if previous.cols() != current.cols() || previous.rows() != current.rows() {
        return render_full(current, depth);
    }
    let mut out = String::new();
    render_diff(&mut out, Some(previous), current, depth);
    out
}

/// renders every visible cell, preceded by a clear and home.
#[must_use]
pub fn render_full(current: &Surface, depth: ColorDepth) -> String {
    let mut out = String::with_capacity(estimate_size(current));
    out.push_str(RESET);
    out.push_str(CLEAR);
    out.push_str(HOME);
    render_diff(&mut out, None, current, depth);
    out
}

fn render_diff(out: &mut String, previous: Option<&Surface>, current: &Surface, depth: ColorDepth) {
    let mut style = None;
    for y in 0..current.rows() {
        let row = current.row_cells(y);
        let old = previous.map(|frame| frame.row_cells(y));
        let mut contiguous = false;
        for (x, cell) in (0..current.cols()).zip(row) {
            if cell.is_continuation() {
                continue;
            }
            if old.is_some_and(|cells| cells[usize::from(x)] == *cell) {
                contiguous = false;
                continue;
            }
            if !contiguous {
                push_cursor(out, x, y);
            }
            if !style.is_some_and(|last| cell.same_style(last)) {
                push_cell(out, cell, depth);
                style = Some(*cell);
            }
            out.push(cell.ch);
            contiguous = true;
        }
    }
    if style.is_some() {
        out.push_str(RESET);
    }
}

fn estimate_size(surface: &Surface) -> usize {
    usize::from(surface.cols()) * usize::from(surface.rows()) * 2 + 16
}

/// returns `true` when two surfaces contain the same cells.
#[must_use]
pub fn identical(left: &Surface, right: &Surface) -> bool {
    left == right
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use super::{render, render_full};
    use crate::cell::{Cell, Style, Surface};
    use crate::color::{Color, ColorDepth, Rgb};

    fn surface(cols: u16, rows: u16) -> Surface {
        Surface::new(cols, rows).expect("surface")
    }

    #[test]
    fn identical_frames_produce_no_output() {
        let left = surface(4, 2);
        let right = surface(4, 2);
        assert_eq!(render(&left, &right, ColorDepth::Mono), "");
    }

    #[test]
    fn one_changed_cell_emits_one_move_and_one_glyph() {
        let previous = surface(4, 2);
        let mut current = surface(4, 2);
        current.put(2, 0, Cell::new('x'));
        let output = render(&previous, &current, ColorDepth::Mono);
        assert_eq!(output, "\x1b[1;3H\x1b[0mx\x1b[0m");
    }

    #[test]
    fn adjacent_cells_with_the_same_style_share_a_run() {
        let previous = surface(4, 1);
        let mut current = surface(4, 1);
        current.put(0, 0, Cell::new('a'));
        current.put(1, 0, Cell::new('b'));
        let output = render(&previous, &current, ColorDepth::Mono);
        assert_eq!(output.matches("\x1b[1;").count(), 1);
        assert!(output.contains('a') && output.contains('b'));
    }

    #[test]
    fn a_style_change_does_not_reposition_the_cursor() {
        let previous = surface(4, 1);
        let mut current = surface(4, 1);
        current.put(0, 0, Cell::new('a'));
        let red = Style::colours(Color::Ansi16(1), Color::Default);
        current.put(1, 0, Cell::styled('b', red));
        let output = render(&previous, &current, ColorDepth::Ansi16);
        assert_eq!(output.matches("\x1b[1;").count(), 1);
        assert_eq!(output.matches('m').count(), 3);
    }

    #[test]
    fn a_resize_forces_a_full_repaint() {
        let previous = surface(2, 2);
        let current = surface(4, 3);
        let output = render(&previous, &current, ColorDepth::Mono);
        assert!(output.contains("\x1b[2J"));
        assert!(output.contains("\x1b[H"));
    }

    #[test]
    fn full_repaint_draws_non_blank_cells() {
        let mut current = surface(3, 1);
        current.put(1, 0, Cell::new('#'));
        let output = render_full(&current, ColorDepth::Mono);
        assert!(output.contains('#'));
        assert!(output.starts_with("\x1b[0m\x1b[2J\x1b[H"));
    }

    #[test]
    fn truecolor_cells_carry_their_colour() {
        let previous = surface(1, 1);
        let mut current = surface(1, 1);
        let style = Style::colours(Color::Rgb(Rgb::new(0x89, 0xb4, 0xfa)), Color::Default);
        current.put(0, 0, Cell::styled('x', style));
        let output = render(&previous, &current, ColorDepth::Truecolor);
        assert!(output.contains("38;2;137;180;250"));
    }

    #[test]
    fn wide_glyphs_are_emitted_once() {
        let previous = surface(4, 1);
        let mut current = surface(4, 1);
        current.put_str(0, 0, "漢", Style::default(), crate::width::WidthMode::Auto);
        let output = render(&previous, &current, ColorDepth::Mono);
        assert_eq!(output.matches('漢').count(), 1);
    }
}
