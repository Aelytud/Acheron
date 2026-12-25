//! Finds faces, so that a picture is not cut through one.
//!
//! The method is that of pico (Markuš et al., "Object Detection with Pixel Intensity Comparisons
//! Organized in Decision Trees"): decision trees that compare two pixels at a time. The trees come
//! with the program, `assets/facefinder` (MIT, see `facefinder.LICENSE`).

use std::sync::LazyLock;

/// Smallest face as a share of the shorter side; smaller ones do not matter for the cut.
const SMALLEST: f32 = 0.11;
const GROWTH: f32 = 1.1;
/// Step between two places as a share of the size looked for.
const STEP: f32 = 0.1;
/// Below this the trees see faces in curtains.
const MIN_SCORE: f32 = 9.0;
const SAME_FACE: f32 = 0.3;

/// Centre, diameter in pixels, and how sure the trees are.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Face {
    pub x: f32,
    pub y: f32,
    pub size: f32,
    pub score: f32,
}

struct Tree {
    /// Pairs of places relative to the centre, in 1/256 of the size, from node 1.
    nodes: Vec<[i8; 4]>,
    leaves: Vec<f32>,
    threshold: f32,
}

static TREES: LazyLock<Vec<Tree>> =
    LazyLock::new(|| parse(include_bytes!("../assets/facefinder")).unwrap_or_default());

fn parse(bytes: &[u8]) -> Option<Vec<Tree>> {
    let mut rest = bytes.get(8..)?;
    let mut word = || -> Option<[u8; 4]> {
        let (word, tail) = rest.split_first_chunk::<4>()?;
        rest = tail;
        Some(*word)
    };
    let depth = u32::from_le_bytes(word()?);
    let count = u32::from_le_bytes(word()?);
    if !(1..=12).contains(&depth) {
        return None;
    }
    let leaves = 1_usize << depth;
    (0..count)
        .map(|_| {
            Some(Tree {
                nodes: (1..leaves)
                    .map(|_| Some(word()?.map(|b| i8::from_le_bytes([b]))))
                    .collect::<Option<_>>()?,
                leaves: (0..leaves)
                    .map(|_| Some(f32::from_le_bytes(word()?)))
                    .collect::<Option<_>>()?,
                threshold: f32::from_le_bytes(word()?),
            })
        })
        .collect()
}

/// Brightness of a picture, row by row.
pub struct Grey<'a> {
    pub pixels: &'a [u8],
    pub width: usize,
    pub height: usize,
}

impl Grey<'_> {
    /// The place must be so far from the edges that half of `size` fits.
    fn score(&self, trees: &[Tree], x: usize, y: usize, size: usize) -> Option<f32> {
        let place = |across: i8, down: i8| {
            // Arithmetic shift like in the original, on which the trees were trained.
            let at = |centre: usize, offset: i8| {
                let size = i64::try_from(size).unwrap_or(0);
                let centre = i64::try_from(centre).unwrap_or(0);
                usize::try_from((centre * 256 + i64::from(offset) * size) >> 8).unwrap_or(0)
            };
            let index =
                at(y, down).min(self.height - 1) * self.width + at(x, across).min(self.width - 1);
            self.pixels.get(index).copied().unwrap_or(0)
        };
        let mut sum = 0.0;
        for tree in trees {
            let mut node = 1;
            while node <= tree.nodes.len() {
                let [down, across, other_down, other_across] = tree.nodes[node - 1];
                let is_darker = place(across, down) <= place(other_across, other_down);
                node = 2 * node + usize::from(is_darker);
            }
            sum += tree.leaves[node - tree.leaves.len()];
            if sum <= tree.threshold {
                return None;
            }
        }
        trees.last().map(|last| sum - last.threshold)
    }
}

/// Faces from the front, the surest first.
pub fn find(picture: &Grey<'_>) -> Vec<Face> {
    let (width, height) = (picture.width, picture.height);
    if TREES.is_empty() || picture.pixels.len() < width * height {
        return Vec::new();
    }
    let shorter = width.min(height) as f32;
    let mut size = (shorter * SMALLEST).max(20.0);
    let mut found: Vec<Face> = Vec::new();
    while size <= shorter {
        let step = whole(size * STEP).max(1);
        let edge = whole(size / 2.0) + 1;
        for y in (edge..height.saturating_sub(edge)).step_by(step) {
            for x in (edge..width.saturating_sub(edge)).step_by(step) {
                if let Some(score) = picture.score(&TREES, x, y, whole(size)) {
                    found.push(Face {
                        x: x as f32,
                        y: y as f32,
                        size,
                        score,
                    });
                }
            }
        }
        size *= GROWTH;
    }
    group(found)
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn whole(value: f32) -> usize {
    value.max(0.0) as usize
}

fn overlap(a: &Face, b: &Face) -> f32 {
    let shared = |p: f32, q: f32| {
        let end = (p + a.size / 2.0).min(q + b.size / 2.0);
        (end - (p - a.size / 2.0).max(q - b.size / 2.0)).max(0.0)
    };
    let both = shared(a.x, b.x) * shared(a.y, b.y);
    both / (a.size * a.size + b.size * b.size - both)
}

/// A real face is found many times close together; the scores add up.
fn group(mut found: Vec<Face>) -> Vec<Face> {
    found.sort_by(|a, b| b.score.total_cmp(&a.score));
    let mut faces: Vec<Face> = Vec::new();
    while let Some(first) = found.first().copied() {
        let (same, others): (Vec<Face>, Vec<Face>) =
            found.iter().partition(|f| overlap(&first, f) > SAME_FACE);
        found = others;
        let count = same.len().max(1) as f32;
        let mean = |of: fn(&Face) -> f32| same.iter().map(of).sum::<f32>() / count;
        faces.push(Face {
            x: mean(|f| f.x),
            y: mean(|f| f.y),
            size: mean(|f| f.size),
            score: same.iter().map(|f| f.score).sum(),
        });
        if same.is_empty() {
            break;
        }
    }
    faces.retain(|f| f.score >= MIN_SCORE);
    faces.sort_by(|a, b| b.score.total_cmp(&a.score));
    faces
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_trees_are_complete() {
        assert_eq!(TREES.len(), 468);
        assert!(TREES.iter().all(|t| t.leaves.len() == 64));
        assert!(parse(&include_bytes!("../assets/facefinder")[..5000]).is_none());
    }

    #[test]
    fn nothing_is_not_a_face() {
        let pixels: Vec<u8> = (0..90).flat_map(|_| 0..160).collect();
        let picture = Grey {
            pixels: &pixels,
            width: 160,
            height: 90,
        };
        assert_eq!(find(&picture), []);
        let empty = Grey {
            pixels: &[],
            width: 0,
            height: 0,
        };
        assert_eq!(find(&empty), []);
    }

    #[test]
    fn neighbours_are_one_face() {
        let face = |x: f32, score| Face {
            x,
            y: 50.0,
            size: 40.0,
            score,
        };
        let faces = group(vec![face(50.0, 6.0), face(54.0, 5.0), face(150.0, 3.0)]);
        assert_eq!(faces.len(), 1);
        assert_eq!((faces[0].x, faces[0].score), (52.0, 11.0));
    }
}
