use crate::model::ProcessRecord;
use serde::Serialize;

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Rect {
    pub const ZERO: Rect = Rect {
        x: 0.0,
        y: 0.0,
        w: 0.0,
        h: 0.0,
    };

    pub fn new(x: f64, y: f64, w: f64, h: f64) -> Rect {
        Rect { x, y, w, h }
    }

    pub fn max_x(&self) -> f64 {
        self.x + self.w
    }

    pub fn max_y(&self) -> f64 {
        self.y + self.h
    }

    pub fn inset(&self, dx: f64, dy: f64) -> Rect {
        Rect::new(
            self.x + dx,
            self.y + dy,
            self.w - 2.0 * dx,
            self.h - 2.0 * dy,
        )
    }

    /// Half-open, like CGRect: the right and bottom edges belong to the next box.
    pub fn contains(&self, px: f64, py: f64) -> bool {
        px >= self.x && px < self.max_x() && py >= self.y && py < self.max_y()
    }

    pub fn contains_rect(&self, other: &Rect) -> bool {
        other.x >= self.x
            && other.y >= self.y
            && other.max_x() <= self.max_x()
            && other.max_y() <= self.max_y()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct TreeNode {
    pub id: String,
    pub name: String,
    pub record: Option<ProcessRecord>,
    pub value: i64,
    pub compressed: i64,
    pub children: Vec<TreeNode>,
    pub total: i64,
}

impl TreeNode {
    pub fn new(
        id: impl Into<String>,
        name: impl Into<String>,
        record: Option<ProcessRecord>,
        value: i64,
        compressed: i64,
        children: Vec<TreeNode>,
    ) -> TreeNode {
        let total = if children.is_empty() {
            value
        } else {
            children.iter().map(|c| c.total).sum()
        };
        TreeNode {
            id: id.into(),
            name: name.into(),
            record,
            value,
            compressed,
            children,
            total,
        }
    }

    pub fn is_group(&self) -> bool {
        !self.children.is_empty()
    }

    pub fn find(&self, key: &str) -> Option<&TreeNode> {
        if self.id == key {
            return Some(self);
        }
        self.children.iter().find_map(|c| c.find(key))
    }

    pub fn leaf_count(&self) -> usize {
        if self.children.is_empty() {
            1
        } else {
            self.children.iter().map(TreeNode::leaf_count).sum()
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct PlacedNode {
    pub key: String,
    pub name: String,
    pub rect: Rect,
    pub depth: usize,
    pub is_group: bool,
    pub total: i64,
    pub compressed: i64,
    /// Some(has split figures) for boxes that stand for one process.
    pub record_has_split: Option<bool>,
    pub ancestor_keys: Vec<String>,
}

/// Squarified treemap (Bruls, Huizing, van Wijk) with D3's ratio weighting.
pub fn squarify(values: &[f64], rect: Rect) -> Vec<Rect> {
    squarify_ratio(values, rect, (1.0 + 5f64.sqrt()) / 2.0)
}

pub fn squarify_ratio(values: &[f64], rect: Rect, ratio: f64) -> Vec<Rect> {
    let mut result = vec![Rect::ZERO; values.len()];
    let positive: Vec<usize> = (0..values.len())
        .filter(|&i| values[i] > 0.0 && values[i].is_finite())
        .collect();
    let sum: f64 = positive.iter().map(|&i| values[i]).sum();
    if positive.is_empty() || sum <= 0.0 || rect.w <= 0.0 || rect.h <= 0.0 {
        return result;
    }

    let (mut x0, mut y0) = (rect.x, rect.y);
    let (x1, y1) = (rect.max_x(), rect.max_y());
    let mut remaining = sum;
    let mut i0 = 0;

    while i0 < positive.len() {
        let (dx, dy) = (x1 - x0, y1 - y0);
        if dx <= 0.0 || dy <= 0.0 {
            break;
        }

        let mut row_sum = values[positive[i0]];
        let (mut min_value, mut max_value) = (row_sum, row_sum);
        let alpha = (dy / dx).max(dx / dy) / (remaining * ratio);
        let mut beta = row_sum * row_sum * alpha;
        let mut min_ratio = (max_value / beta).max(beta / min_value);
        let mut i1 = i0 + 1;
        while i1 < positive.len() {
            let v = values[positive[i1]];
            let next_sum = row_sum + v;
            let (next_min, next_max) = (min_value.min(v), max_value.max(v));
            beta = next_sum * next_sum * alpha;
            let new_ratio = (next_max / beta).max(beta / next_min);
            if new_ratio > min_ratio {
                break;
            }
            row_sum = next_sum;
            min_value = next_min;
            max_value = next_max;
            min_ratio = new_ratio;
            i1 += 1;
        }

        let fraction = row_sum / remaining;
        let is_last = i1 == positive.len();
        if dx < dy {
            let h = if is_last { dy } else { dy * fraction };
            let mut x = x0;
            for k in i0..i1 {
                let w = if k == i1 - 1 {
                    x1 - x
                } else {
                    dx * values[positive[k]] / row_sum
                };
                result[positive[k]] = Rect::new(x, y0, w.max(0.0), h.max(0.0));
                x += w;
            }
            y0 += h;
        } else {
            let w = if is_last { dx } else { dx * fraction };
            let mut y = y0;
            for k in i0..i1 {
                let h = if k == i1 - 1 {
                    y1 - y
                } else {
                    dy * values[positive[k]] / row_sum
                };
                result[positive[k]] = Rect::new(x0, y, w.max(0.0), h.max(0.0));
                y += h;
            }
            x0 += w;
        }
        remaining -= row_sum;
        i0 = i1;
    }
    result
}

pub const HEADER_HEIGHT: f64 = 15.0;
pub const OUTER_PADDING: f64 = 2.0;
pub const INNER_PADDING: f64 = 1.0;

pub fn layout_treemap(root: &TreeNode, rect: Rect) -> Vec<PlacedNode> {
    let mut placed = Vec::new();
    place(root, rect, 0, &[], &mut placed);
    placed
}

fn place(
    node: &TreeNode,
    rect: Rect,
    depth: usize,
    ancestors: &[String],
    out: &mut Vec<PlacedNode>,
) {
    let mut content = rect.inset(OUTER_PADDING, OUTER_PADDING);
    if depth >= 1 {
        content.y += HEADER_HEIGHT;
        content.h -= HEADER_HEIGHT;
    }
    if content.w <= 0.0 || content.h <= 0.0 {
        return;
    }

    let mut kids: Vec<&TreeNode> = node.children.iter().filter(|c| c.total > 0).collect();
    kids.sort_by_key(|k| std::cmp::Reverse(k.total));
    let values: Vec<f64> = kids.iter().map(|k| k.total as f64).collect();
    let slots = squarify(&values, content);
    for (kid, slot) in kids.into_iter().zip(slots) {
        let r = slot.inset(INNER_PADDING / 2.0, INNER_PADDING / 2.0);
        if r.w < 2.0 || r.h < 2.0 {
            continue;
        }
        out.push(PlacedNode {
            key: kid.id.clone(),
            name: kid.name.clone(),
            rect: r,
            depth: depth + 1,
            is_group: kid.is_group(),
            total: kid.total,
            compressed: kid.compressed,
            record_has_split: kid.record.as_ref().map(|p| p.split.is_some()),
            ancestor_keys: ancestors.to_vec(),
        });
        if kid.is_group() {
            let mut next = ancestors.to_vec();
            next.push(kid.id.clone());
            place(kid, r, depth + 1, &next, out);
        }
    }
}
