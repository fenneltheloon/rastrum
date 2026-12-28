//! How the explorer, the code and any number of previews share the window.

use iced::widget::pane_grid::{Axis, Configuration, Node, Split};

use crate::app::Slot;

/// The dividers' shares are kept in this order: the explorer's, the code's,
/// then those between the previews.
const PREVIEWS: usize = 2;

pub struct Shape {
    pub explorer: bool,
    pub code: bool,
    /// Previews one above the other, not side by side.
    pub stacked: bool,
}

/// Up to three previews stand in one line. More make a grid, as square as it
/// can be, so that each keeps a useful width.
fn lines(n: usize) -> Vec<usize> {
    if n <= 3 {
        return vec![n];
    }
    let count = (n as f64).sqrt().round() as usize;
    // The first lines have one more when they don't come out even.
    (0..count).map(|i| n / count + usize::from(i < n % count)).collect()
}

/// Split the space evenly between the panes.
fn even(axis: Axis, panes: Vec<Configuration<Slot>>) -> Option<Configuration<Slot>> {
    let n = panes.len();
    panes.into_iter().enumerate().rev().fold(None, |rest, (i, one)| {
        Some(match rest {
            None => one,
            Some(rest) => Configuration::Split { axis, ratio: 1.0 / (n - i) as f32, a: Box::new(one), b: Box::new(rest) },
        })
    })
}

/// Which share the first divider in the window has, and the ones after it.
fn order(shape: &Shape) -> impl Iterator<Item = usize> {
    shape.explorer.then_some(0).into_iter().chain(shape.code.then_some(1)).chain(PREVIEWS..)
}

pub fn arrange(shape: &Shape, previews: &[Slot], ratios: &[f32]) -> Configuration<Slot> {
    let (along, across) = if shape.stacked { (Axis::Horizontal, Axis::Vertical) } else { (Axis::Vertical, Axis::Horizontal) };
    let mut left = previews;
    let rows = lines(previews.len()).into_iter().filter_map(|n| {
        let (row, rest) = left.split_at(n);
        left = rest;
        even(along, row.iter().map(|s| Configuration::Pane(*s)).collect())
    });
    let grid = even(across, rows.collect());
    let beside = |ratio, a, b| Configuration::Split { axis: Axis::Vertical, ratio, a: Box::new(Configuration::Pane(a)), b: Box::new(b) };
    // The code is there when nothing else would be.
    let main = match grid {
        Some(g) if shape.code => beside(if previews.len() > 1 && !shape.stacked { 0.38 } else { 0.48 }, Slot::Code, g),
        Some(g) => g,
        None => Configuration::Pane(Slot::Code),
    };
    let mut all = if shape.explorer { beside(0.17, Slot::Explorer, main) } else { main };
    let shape = Shape { code: shape.code && !previews.is_empty(), ..*shape };
    set(&mut all, &mut order(&shape), ratios);
    all
}

/// Put the kept shares in, where there are any.
fn set(node: &mut Configuration<Slot>, order: &mut impl Iterator<Item = usize>, ratios: &[f32]) {
    if let Configuration::Split { ratio, a, b, .. } = node {
        if let Some(r) = order.next().and_then(|i| ratios.get(i)).filter(|r| (0.02..0.98).contains(*r)) {
            *ratio = *r;
        }
        set(a, order, ratios);
        set(b, order, ratios);
    }
}

/// Keep the share that a divider was dragged to.
pub fn keep(shape: &Shape, layout: &Node, split: Split, ratio: f32, ratios: &mut Vec<f32>) {
    fn find(node: &Node, split: Split, order: &mut impl Iterator<Item = usize>) -> Option<usize> {
        let Node::Split { id, a, b, .. } = node else { return None };
        let slot = order.next();
        if *id == split {
            return slot;
        }
        find(a, split, order).or_else(|| find(b, split, order))
    }
    if let Some(slot) = find(layout, split, &mut order(shape)) {
        // Zero stands for one that was never dragged.
        ratios.resize(ratios.len().max(slot + 1), 0.0);
        ratios[slot] = ratio;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced::widget::pane_grid::State;

    #[test]
    fn many_previews_make_a_grid() {
        assert_eq!(lines(3), [3]);
        assert_eq!(lines(4), [2, 2]);
        assert_eq!(lines(5), [3, 2]);
        assert_eq!(lines(7), [3, 2, 2]);
        assert_eq!(lines(12), [4, 4, 4]);
        for n in 0..40 {
            assert_eq!(lines(n).iter().sum::<usize>(), n);
        }
    }

    /// The share each divider has, from the first in the window.
    fn shares(node: &Node, out: &mut Vec<(Split, f32)>) {
        if let Node::Split { id, ratio, a, b, .. } = node {
            out.push((*id, *ratio));
            shares(a, out);
            shares(b, out);
        }
    }

    #[test]
    fn dragged_dividers_come_back() {
        let previews: Vec<Slot> = (0..5).map(Slot::Preview).collect();
        for (explorer, code) in [(true, true), (true, false), (false, true), (false, false)] {
            let shape = Shape { explorer, code, stacked: false };
            let count = 4 + usize::from(explorer) + usize::from(code);
            for i in 0..count {
                let grid = State::with_configuration(arrange(&shape, &previews, &[]));
                let mut before = vec![];
                shares(grid.layout(), &mut before);
                assert_eq!(before.len(), count);
                let mut ratios = vec![];
                keep(&shape, grid.layout(), before[i].0, 0.77, &mut ratios);
                let grid = State::with_configuration(arrange(&shape, &previews, &ratios));
                let mut after = vec![];
                shares(grid.layout(), &mut after);
                for j in 0..count {
                    assert_eq!(after[j].1, if i == j { 0.77 } else { before[j].1 });
                }
            }
        }
    }
}
