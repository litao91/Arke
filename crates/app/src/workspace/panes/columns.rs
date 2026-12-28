// Copyright (C) 2026 Koimsurai
// SPDX-License-Identifier: AGPL-3.0-only
// Additional terms under section 7 of the license: see NOTICE.

//! Column edges in the space left for lists. The preview, list layout, hit areas
//! and divider handles all use these same fractions.

#[derive(Clone, Copy)]
pub(super) struct Columns {
    pub(super) count: usize,
    edges: [f32; 5],
    minimum: f32,
}

impl Columns {
    /// Clamp a saved split for the current window without changing the saved values.
    /// A smaller window can therefore give the columns their old widths back.
    pub(super) fn new(count: usize, saved: Option<[f32; 3]>, minimum: f32) -> Self {
        debug_assert!((1..=4).contains(&count));
        let equal = 1. / count as f32;
        let minimum = minimum.clamp(0., equal);
        let mut edges = [1.; 5];
        edges[0] = 0.;
        for i in 1..count {
            let default = i as f32 * equal;
            let wanted = saved.map_or(default, |s| s[i - 1]);
            let right = 1. - minimum * (count - i) as f32;
            edges[i] = if minimum >= equal || !wanted.is_finite() {
                default.max(edges[i - 1] + minimum).min(right)
            } else {
                wanted.max(edges[i - 1] + minimum).min(right)
            };
        }
        Self {
            count,
            edges,
            minimum,
        }
    }

    pub(super) fn divider(self, index: usize) -> f32 {
        self.edges[index + 1]
    }

    /// A three-pane grid's last row spans the full width.
    pub(super) fn cell(self, index: usize, total: usize) -> (f32, bool) {
        let col = index % self.count;
        let last = col + 1 == self.count || index + 1 == total;
        let end = if last { 1. } else { self.edges[col + 1] };
        (end - self.edges[col], last)
    }

    /// Only the two adjacent columns change. Dragging through a neighbor stops
    /// at the minimum width, without pushing any of the other dividers.
    pub(super) fn moved(self, index: usize, to: f32) -> [f32; 3] {
        let [_, a, b, c, _] = self.edges;
        let mut result = [a, b, c];
        if index + 1 < self.count && to.is_finite() {
            result[index] = to
                .max(self.edges[index] + self.minimum)
                .min(self.edges[index + 2] - self.minimum);
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::Columns;

    #[test]
    fn adjacent_columns_resize_independently() {
        let four = Columns::new(4, None, 0.125);
        for i in 0..4 {
            assert_eq!(four.cell(i, 4), (0.25, i == 3));
        }
        assert_eq!(four.moved(0, 0.), [0.125, 0.5, 0.75]);
        assert_eq!(four.moved(1, 0.9), [0.25, 0.625, 0.75]);
        assert_eq!(four.moved(2, 0.5), [0.25, 0.5, 0.625]);
        let three = Columns::new(3, None, 0.15);
        assert!((three.cell(2, 3).0 - 1. / 3.).abs() < 0.0001);
        assert_eq!(Columns::new(2, None, 0.2).cell(2, 3), (1., true));
    }

    #[test]
    fn restored_columns_fit_even_with_invalid_or_cramped_dividers() {
        for n in 2..=4 {
            for cuts in [
                [-5., 1., 8.],
                [0.8, 0.2, 0.1],
                [f32::NAN, 0.9, f32::INFINITY],
            ] {
                for min in [0.12, 0.2, 0.25, 0.4, 1.] {
                    let layout = Columns::new(n, Some(cuts), min);
                    let mut total = 0.;
                    for i in 0..n {
                        let (width, last) = layout.cell(i, n);
                        assert!(width >= min.min(1. / n as f32) - 0.0001);
                        assert_eq!(last, i == n - 1);
                        total += width;
                    }
                    assert!((total - 1.).abs() < 0.0001);
                }
            }
        }
    }
}
