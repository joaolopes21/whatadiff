//! The commit Graph, drawn the way VS Code draws it: lanes 11px apart, rows
//! 22px high, one small drawing per row.

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::{
    App, BorderStyle, Bounds, Hsla, IntoElement, PathBuilder, Pixels, Styled as _, Window, canvas, point, px, quad,
};
use whatadiff_protocol::Commit;

const W: f32 = 11.;
pub const H: f32 = 22.;
const PALETTE: usize = 5;

/// The color of a lane: the one of the current branch, or one of the palette.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LaneColor {
    Ref,
    Palette(usize),
}

#[derive(Clone, PartialEq, Debug)]
pub struct Lane {
    /// The commit the lane leads to.
    pub id: String,
    pub color: LaneColor,
}

/// The lanes that enter a commit's row and the lanes that leave it.
#[derive(Clone, PartialEq, Debug)]
pub struct RowLanes {
    pub commit_id: String,
    pub parents: Vec<String>,
    pub input: Vec<Lane>,
    pub output: Vec<Lane>,
}

pub fn lanes(commits: &[Commit]) -> Vec<RowLanes> {
    let mut next = 0;
    let mut previous: Vec<Lane> = Vec::new();
    commits
        .iter()
        .enumerate()
        .map(|(row, commit)| {
            let input = std::mem::take(&mut previous);
            let mut output = Vec::new();
            let mut first_parent_placed = false;
            for lane in &input {
                if lane.id != commit.id {
                    output.push(lane.clone());
                    continue;
                }
                if !first_parent_placed && !commit.parents.is_empty() {
                    output.push(Lane { id: commit.parents[0].clone(), color: lane.color });
                    first_parent_placed = true;
                }
            }
            for (i, parent) in commit.parents.iter().enumerate().skip(usize::from(first_parent_placed)) {
                let color = if row == 0 && i == 0 {
                    LaneColor::Ref
                } else {
                    next += 1;
                    LaneColor::Palette((next - 1) % PALETTE)
                };
                output.push(Lane { id: parent.clone(), color });
            }
            previous = output.clone();
            RowLanes { commit_id: commit.id.clone(), parents: commit.parents.clone(), input, output }
        })
        .collect()
}

pub fn width(row: &RowLanes) -> Pixels {
    px(W * (row.input.len().max(row.output.len()).max(1) + 1) as f32)
}

fn color(lane: LaneColor, cx: &App) -> Hsla {
    let theme = cx.theme();
    match lane {
        LaneColor::Ref => theme.blue,
        LaneColor::Palette(i) => [theme.chart_1, theme.chart_2, theme.chart_3, theme.chart_4, theme.chart_5][i % PALETTE],
    }
}

enum Stroke {
    Line(Vec<Segment>, Hsla),
}

enum Segment {
    Move(f32, f32),
    Line(f32, f32),
    /// An arc of `radius` to the point, drawn clockwise when `sweep`.
    Arc(f32, bool, f32, f32),
}

fn x(lane: usize) -> f32 {
    W * (lane + 1) as f32
}

/// The drawing of one commit's row. `head` marks the commit HEAD points at.
pub fn row_element(row: &RowLanes, head: bool, cx: &App) -> impl IntoElement {
    let circle = row.input.iter().position(|lane| lane.id == row.commit_id).unwrap_or(row.input.len());
    let entered = circle < row.input.len();
    let circle_color = row
        .output
        .get(circle)
        .or_else(|| row.input.get(circle))
        .map_or(color(LaneColor::Ref, cx), |lane| color(lane.color, cx));
    let mut strokes = Vec::new();
    let mut out = 0;
    for (index, lane) in row.input.iter().enumerate() {
        if lane.id == row.commit_id {
            if index == circle {
                out += 1;
            } else {
                strokes.push(Stroke::Line(
                    vec![Segment::Move(x(index), 0.), Segment::Arc(W, true, x(index) - W, W), Segment::Line(x(circle), W)],
                    color(lane.color, cx),
                ));
            }
            continue;
        }
        if out < row.output.len() && lane.id == row.output[out].id {
            let segments = if index == out {
                vec![Segment::Move(x(index), 0.), Segment::Line(x(index), H)]
            } else {
                vec![
                    Segment::Move(x(index), 0.),
                    Segment::Line(x(index), 6.),
                    Segment::Arc(5., true, x(index) - 5., H / 2.),
                    Segment::Line(x(out) + 5., H / 2.),
                    Segment::Arc(5., false, x(out), H / 2. + 5.),
                    Segment::Line(x(out), H),
                ]
            };
            strokes.push(Stroke::Line(segments, color(lane.color, cx)));
            out += 1;
        }
    }
    for parent in row.parents.iter().skip(1) {
        let Some(target) = row.output.iter().rposition(|lane| &lane.id == parent) else { continue };
        strokes.push(Stroke::Line(
            vec![
                Segment::Move(W * target as f32, H / 2.),
                Segment::Arc(W, true, x(target), H),
                Segment::Move(W * target as f32, H / 2.),
                Segment::Line(x(circle), H / 2.),
            ],
            color(row.output[target].color, cx),
        ));
    }
    if entered {
        strokes.push(Stroke::Line(vec![Segment::Move(x(circle), 0.), Segment::Line(x(circle), H / 2.)], color(row.input[circle].color, cx)));
    }
    if !row.parents.is_empty() {
        strokes.push(Stroke::Line(vec![Segment::Move(x(circle), H / 2.), Segment::Line(x(circle), H)], circle_color));
    }
    // (radius, ring width, filled) from the outside in.
    let dots: &[(f32, f32, bool)] = if head {
        &[(7., 2., true), (2., 4., false)]
    } else if row.parents.len() > 1 {
        &[(6., 2., true), (3., 2., true)]
    } else {
        &[(5., 2., true)]
    };
    let dots = dots.to_vec();
    let background = cx.theme().sidebar;
    let center = x(circle);
    canvas(
        |_, _, _| {},
        move |bounds: Bounds<Pixels>, (), window: &mut Window, _| {
            let origin = bounds.origin;
            let at = |px_x: f32, px_y: f32| point(origin.x + px(px_x), origin.y + px(px_y));
            for Stroke::Line(segments, color) in strokes {
                let mut path = PathBuilder::stroke(px(1.));
                for segment in segments {
                    match segment {
                        Segment::Move(sx, sy) => path.move_to(at(sx, sy)),
                        Segment::Line(sx, sy) => path.line_to(at(sx, sy)),
                        Segment::Arc(radius, sweep, sx, sy) => {
                            path.arc_to(point(px(radius), px(radius)), px(0.), false, sweep, at(sx, sy))
                        }
                    }
                }
                if let Ok(path) = path.build() {
                    window.paint_path(path, color);
                }
            }
            for (radius, ring, filled) in dots {
                // A ring is drawn as a circle with a border in the sidebar's color.
                let outer = radius + ring / 2.;
                let bounds = Bounds::new(at(center - outer, H / 2. - outer), gpui_kit::size(px(outer * 2.), px(outer * 2.)));
                let fill = if filled { circle_color } else { gpui_kit::transparent_black() };
                window.paint_quad(quad(bounds, px(outer), fill, px(ring), background, BorderStyle::Solid));
            }
        },
    )
    .w(width(row))
    .h(px(H))
    .flex_none()
}

/// The lines that pass beside the rows listed under an expanded commit.
pub fn through_element(row: &RowLanes, cx: &App) -> impl IntoElement {
    let lines: Vec<(f32, Hsla)> = row.output.iter().enumerate().map(|(i, lane)| (x(i), color(lane.color, cx))).collect();
    canvas(
        |_, _, _| {},
        move |bounds: Bounds<Pixels>, (), window: &mut Window, _| {
            for (lane_x, color) in lines {
                let mut path = PathBuilder::stroke(px(1.));
                path.move_to(point(bounds.origin.x + px(lane_x), bounds.origin.y));
                path.line_to(point(bounds.origin.x + px(lane_x), bounds.origin.y + px(H)));
                if let Ok(path) = path.build() {
                    window.paint_path(path, color);
                }
            }
        },
    )
    .w(width(row))
    .h(px(H))
    .flex_none()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn commit(id: &str, parents: &[&str]) -> Commit {
        Commit {
            id: id.into(),
            parents: parents.iter().map(|p| (*p).into()).collect(),
            subject: String::new(),
            author: String::new(),
            time: 0,
            refs: Vec::new(),
        }
    }

    #[test]
    fn a_straight_history_keeps_one_lane() {
        let rows = lanes(&[commit("c", &["b"]), commit("b", &["a"]), commit("a", &[])]);
        assert!(rows.iter().all(|row| row.input.len() <= 1 && row.output.len() <= 1));
        assert_eq!(rows[0].output[0].color, LaneColor::Ref);
        assert_eq!(rows[1].output[0].color, LaneColor::Ref);
        assert!(rows[2].output.is_empty());
    }

    #[test]
    fn a_merge_opens_a_lane_that_its_branch_closes() {
        // m merges b into a's line: m -> a, m -> b, b -> a.
        let rows = lanes(&[commit("m", &["a", "b"]), commit("b", &["a"]), commit("a", &[])]);
        assert_eq!(rows[0].output.iter().map(|l| l.id.as_str()).collect::<Vec<_>>(), ["a", "b"]);
        assert_eq!(rows[0].output[1].color, LaneColor::Palette(0));
        // b continues toward a on its own lane, so two lanes lead to a.
        assert_eq!(rows[1].output.iter().map(|l| l.id.as_str()).collect::<Vec<_>>(), ["a", "a"]);
        assert!(rows[2].output.is_empty());
    }
}
