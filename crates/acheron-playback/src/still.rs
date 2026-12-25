//! What is good about a picture, judged on a small copy of it.

use acheron_core::media::Focus;
use acheron_core::playback::Canvas;

use crate::faces::{self, Face, Grey};

/// Darker than this on average, and without a bright spot, is a black bar. Old recordings have
/// noise in it.
const BAR_MEAN: f32 = 20.0;
const BAR_SPOT: u8 = 44;
/// Bars narrower than this share are left.
const MIN_BAR: f64 = 0.012;
/// Cut off besides the bar: its edge lies inside a row of the small copy, and it is soft.
const SOFT_EDGE: f64 = 0.008;
/// A picture that keeps less than this between its bars is just dark.
const MIN_LEFT: f64 = 0.3;

/// RGB, row by row.
#[derive(Debug, Clone, PartialEq)]
pub struct Still {
    pub width: usize,
    pub height: usize,
    pub rgb: Vec<u8>,
}

/// Bars of one picture or of several, as shares.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bars {
    left: f64,
    right: f64,
    top: f64,
    bottom: f64,
}

/// What the picture is worth and where one looks first.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Verdict {
    /// 0 to about 1.4.
    pub score: f32,
    pub focus: Focus,
    /// Height of the largest face as a share of the picture.
    pub face: Option<f32>,
}

impl Still {
    /// Reads a binary PPM as ffmpeg writes it.
    pub fn from_ppm(bytes: &[u8]) -> Option<Self> {
        let mut rest = bytes.strip_prefix(b"P6")?;
        let mut number = || -> Option<usize> {
            let start = rest.iter().position(u8::is_ascii_digit)?;
            let digits = rest[start..].iter().take_while(|b| b.is_ascii_digit());
            let end = start + digits.count();
            let value = std::str::from_utf8(&rest[start..end]).ok()?.parse().ok();
            rest = &rest[end..];
            value
        };
        let (width, height, max) = (number()?, number()?, number()?);
        let rgb = rest.get(1..1 + width.checked_mul(height)?.checked_mul(3)?)?;
        (max == 255 && width >= 16 && height >= 16).then(|| Self {
            width,
            height,
            rgb: rgb.to_vec(),
        })
    }

    fn grey(&self) -> Vec<u8> {
        self.rgb
            .as_chunks::<3>()
            .0
            .iter()
            .map(|p| {
                let sum = u32::from(p[0]) * 77 + u32::from(p[1]) * 151 + u32::from(p[2]) * 28;
                u8::try_from(sum >> 8).unwrap_or(u8::MAX)
            })
            .collect()
    }

    /// Black bars, or `None` for a picture that is dark altogether.
    pub fn bars(&self) -> Option<Bars> {
        let grey = self.grey();
        let is_black = |line: &mut dyn Iterator<Item = u8>| {
            let (mut sum, mut count, mut bright) = (0_u32, 0_u32, 0_u32);
            for value in line {
                sum += u32::from(value);
                count += 1;
                bright += u32::from(value > BAR_SPOT);
            }
            // One pixel in fifty may be noise.
            sum as f32 <= BAR_MEAN * count as f32 && bright * 50 <= count
        };
        let row = |y: usize| is_black(&mut grey[y * self.width..][..self.width].iter().copied());
        let top = (0..self.height).take_while(|y| row(*y)).count();
        if top == self.height {
            return None;
        }
        let bottom = (0..self.height).rev().take_while(|y| row(*y)).count();
        // Only the rows between the bars, otherwise a column inside letterbox bars looks darker.
        let column =
            |x: usize| is_black(&mut (top..self.height - bottom).map(|y| grey[y * self.width + x]));
        let left = (0..self.width).take_while(|x| column(*x)).count();
        let right = (0..self.width).rev().take_while(|x| column(*x)).count();
        let share = |lines: usize, of: usize| lines as f64 / of as f64;
        Some(Bars {
            left: share(left, self.width),
            right: share(right, self.width),
            top: share(top, self.height),
            bottom: share(bottom, self.height),
        })
    }

    /// The canvas with the bars that only this picture has: a video put together from others can
    /// change its frame from scene to scene.
    pub fn own_canvas(&self, canvas: &Canvas) -> Canvas {
        let inner = self.without_bars(canvas);
        let (left, right, top, bottom) = common_bars(inner.bars().into_iter());
        let (width, height) = (
            1.0 - canvas.left - canvas.right,
            1.0 - canvas.top - canvas.bottom,
        );
        Canvas {
            left: canvas.left + left * width,
            right: canvas.right + right * width,
            top: canvas.top + top * height,
            bottom: canvas.bottom + bottom * height,
            ..canvas.clone()
        }
    }

    /// The part between the bars.
    pub fn without_bars(&self, canvas: &Canvas) -> Self {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let lines =
            |share: f64, of: usize| ((share * of as f64).ceil().max(0.0) as usize).min(of / 2);
        let (left, right) = (
            lines(canvas.left, self.width),
            lines(canvas.right, self.width),
        );
        let (top, bottom) = (
            lines(canvas.top, self.height),
            lines(canvas.bottom, self.height),
        );
        let width = self.width - left - right;
        let rgb = (top..self.height - bottom)
            .flat_map(|y| &self.rgb[(y * self.width + left) * 3..][..width * 3])
            .copied()
            .collect();
        Self {
            width,
            height: self.height - top - bottom,
            rgb,
        }
    }

    /// Call it without bars.
    pub fn judge(&self) -> Verdict {
        let (width, height) = (self.width, self.height);
        let grey = self.grey();
        let faces = faces::find(&Grey {
            pixels: &grey,
            width,
            height,
        });

        let count = grey.len().max(1) as f32;
        let mean = grey.iter().map(|v| f32::from(*v)).sum::<f32>() / count;
        let spread = grey
            .iter()
            .map(|v| (f32::from(*v) - mean).powi(2))
            .sum::<f32>()
            / count;
        let colour = self
            .rgb
            .as_chunks::<3>()
            .0
            .iter()
            .map(|p| f32::from(p.iter().max().unwrap_or(&0) - p.iter().min().unwrap_or(&0)))
            .sum::<f32>()
            / count;
        // How much every pixel differs from its neighbours: blur has nearly nothing of it.
        let mut detail = 0.0;
        let mut centre = (0.0, 0.0, 0.0);
        for y in 1..height.saturating_sub(1) {
            for x in 1..width.saturating_sub(1) {
                let at = |x: usize, y: usize| f32::from(grey[y * width + x]);
                let around = at(x - 1, y) + at(x + 1, y) + at(x, y - 1) + at(x, y + 1);
                let edge = (4.0 * at(x, y) - around).abs();
                detail += edge;
                centre.0 += edge * x as f32;
                centre.1 += edge * y as f32;
                centre.2 += edge;
            }
        }
        let sharp = (detail / count / 22.0).min(1.0);
        let light = mean / 255.0;
        // Dark scenes are fine, black and white ones are not.
        let light = if light < 0.45 {
            (light / 0.3).min(1.0)
        } else {
            ((0.95 - light) / 0.35).clamp(0.0, 1.0)
        };
        let contrast = (spread.sqrt() / 58.0).min(1.0);
        let colour = (colour / 60.0).min(1.0);
        let largest = faces
            .iter()
            .max_by(|a, b| (a.size * weight(a)).total_cmp(&(b.size * weight(b))));
        let face = largest.map(|f| f.size / height as f32);
        // Someone to look at, but not a forehead that fills the screen.
        let company = face.map_or(0.0, |share| {
            0.35 * (share / 0.18).min(1.0) * ((1.05 - share) / 0.35).clamp(0.2, 1.0)
        });
        let plain = 0.34 * sharp + 0.3 * light + 0.24 * contrast + 0.12 * colour;
        // Each of them alone can spoil a picture.
        let spoiled = light.min(contrast * 1.4).min(0.3 + sharp * 2.0).min(1.0);

        Verdict {
            score: plain * (0.35 + 0.65 * spoiled) + company,
            focus: focus(&faces, centre, width, height),
            face,
        }
    }

    /// Whether two pictures show the same.
    pub fn resembles(&self, other: &Self) -> bool {
        let (a, b) = (self.grey(), other.grey());
        a.len() == b.len() && {
            let sum: u32 = a
                .iter()
                .zip(&b)
                .map(|(a, b)| u32::from(a.abs_diff(*b)))
                .sum();
            (sum as f32) < 7.0 * a.len() as f32
        }
    }
}

fn weight(face: &Face) -> f32 {
    face.score.min(60.0).sqrt()
}

/// The middle of the faces, else of the detail, drawn towards where pictures usually have their
/// subject.
fn focus(faces: &[Face], detail: (f32, f32, f32), width: usize, height: usize) -> Focus {
    let (width, height) = (width as f32, height as f32);
    let best = faces.iter().map(|f| f.size).fold(0.0, f32::max);
    // People in the background do not pull the picture away from the one in front.
    let near: Vec<&Face> = faces.iter().filter(|f| f.size >= best * 0.55).collect();
    let (x, y) = if near.is_empty() {
        let (x, y) = if detail.2 > 0.0 {
            (detail.0 / detail.2 / width, detail.1 / detail.2 / height)
        } else {
            (0.5, 0.5)
        };
        (0.5 + (x - 0.5) * 0.7, 0.42 + (y - 0.42) * 0.5)
    } else {
        let sum: f32 = near.iter().map(|f| f.size * weight(f)).sum();
        let mean = |of: fn(&Face) -> f32| {
            near.iter().map(|f| of(f) * f.size * weight(f)).sum::<f32>() / sum
        };
        // The hair belongs to the head.
        (
            mean(|f| f.x) / width,
            mean(|f| f.y - f.size * 0.12) / height,
        )
    };
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let percent = |v: f32| (v * 100.0).round().clamp(0.0, 100.0) as u8;
    Focus {
        x: percent(x),
        y: percent(y),
    }
}

/// Bars that all pictures have. They come in pairs; darkness on one side is part of the scene.
pub fn common_bars(found: impl Iterator<Item = Bars>) -> (f64, f64, f64, f64) {
    let Some(bars) = found.reduce(|a, b| Bars {
        left: a.left.min(b.left),
        right: a.right.min(b.right),
        top: a.top.min(b.top),
        bottom: a.bottom.min(b.bottom),
    }) else {
        return (0.0, 0.0, 0.0, 0.0);
    };
    let pair = |a: f64, b: f64| {
        let is_pair = a.min(b) >= MIN_BAR && a.max(b) <= a.min(b) * 1.5 + 0.02;
        if is_pair && 1.0 - a - b >= MIN_LEFT {
            (a + SOFT_EDGE, b + SOFT_EDGE)
        } else {
            (0.0, 0.0)
        }
    };
    let (left, right) = pair(bars.left, bars.right);
    let (top, bottom) = pair(bars.top, bars.bottom);
    (left, right, top, bottom)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Stripes inside bars of a noisy black.
    fn still(left: usize, right: usize, top: usize, bottom: usize) -> Still {
        let (width, height) = (320, 180);
        let rgb = (0..width * height)
            .flat_map(|i| {
                let (x, y) = (i % width, i / width);
                let is_bar = x < left || x >= width - right || y < top || y >= height - bottom;
                let value = if is_bar {
                    if i % 97 == 0 { 60 } else { 12 }
                } else if (x / 9 + y / 7) % 2 == 0 {
                    190
                } else {
                    70
                };
                [value, value, value / 2]
            })
            .collect();
        Still { width, height, rgb }
    }

    #[test]
    fn bars_are_found_despite_noise() {
        let bars = still(40, 42, 0, 0).bars().unwrap();
        let (left, right, top, bottom) = common_bars([bars].into_iter());
        assert!((left - 0.133).abs() < 0.002, "{left}");
        assert!((right - 0.139).abs() < 0.002, "{right}");
        assert_eq!((top, bottom), (0.0, 0.0));
        let window = still(40, 40, 20, 20).bars().unwrap();
        let (left, _, top, _) = common_bars([window].into_iter());
        assert!(left > 0.12 && top > 0.11);
    }

    #[test]
    fn darkness_is_not_a_bar() {
        assert_eq!(still(320, 0, 0, 0).bars(), None);
        let none = (0.0, 0.0, 0.0, 0.0);
        // One side only.
        assert_eq!(common_bars(still(60, 0, 0, 0).bars().into_iter()), none);
        // Not in every picture.
        let some = [still(40, 40, 0, 0), still(0, 0, 0, 0)];
        assert_eq!(common_bars(some.iter().filter_map(Still::bars)), none);
        // Hardly anything left.
        assert_eq!(common_bars(still(130, 130, 0, 0).bars().into_iter()), none);
        assert_eq!(common_bars(std::iter::empty()), none);
    }

    #[test]
    fn the_part_between_the_bars_has_none() {
        let still = still(40, 40, 0, 0);
        let (left, right, ..) = common_bars(still.bars().into_iter());
        let canvas = Canvas {
            left,
            right,
            ..Canvas::default()
        };
        let inner = still.without_bars(&canvas);
        assert_eq!(inner.rgb.len(), inner.width * inner.height * 3);
        assert!(inner.width < 242 && inner.width > 230);
        assert_eq!(inner.bars().map(|b| (b.left, b.right)), Some((0.0, 0.0)));
    }

    #[test]
    fn a_picture_can_have_bars_of_its_own() {
        let none = Canvas::default();
        let framed = still(16, 16, 9, 9).own_canvas(&none);
        assert!((framed.left - 0.05).abs() < 0.02 && (framed.right - 0.05).abs() < 0.02);
        assert!((framed.top - 0.05).abs() < 0.02 && (framed.bottom - 0.05).abs() < 0.02);
        assert_eq!(still(0, 0, 0, 0).own_canvas(&none), none);
        // One dark side is part of the scene.
        assert_eq!(still(60, 0, 0, 0).own_canvas(&none), none);
        // Those of the whole file count once.
        let whole = still(40, 40, 0, 0).own_canvas(&none);
        assert_eq!(still(40, 40, 0, 0).own_canvas(&whole), whole);
    }

    #[test]
    fn a_clear_picture_is_worth_more() {
        let clear = still(0, 0, 0, 0);
        let mut dark = clear.clone();
        dark.rgb.iter_mut().for_each(|v| *v /= 8);
        let grey = Still {
            rgb: vec![128; clear.rgb.len()],
            ..clear.clone()
        };
        let score = |s: &Still| s.judge().score;
        assert!(score(&clear) > 2.0 * score(&dark));
        assert!(score(&clear) > 2.0 * score(&grey));
        assert!(clear.resembles(&clear) && !clear.resembles(&dark));
        let focus = clear.judge().focus;
        assert!((45..=55).contains(&focus.x) && (35..=55).contains(&focus.y));
    }

    #[test]
    fn a_ppm_is_read() {
        let mut ppm = b"P6\n16 16\n255\n".to_vec();
        ppm.extend([7; 16 * 16 * 3]);
        let still = Still::from_ppm(&ppm).unwrap();
        assert_eq!((still.width, still.height, still.rgb[0]), (16, 16, 7));
        assert_eq!(Still::from_ppm(&ppm[..100]), None);
        assert_eq!(Still::from_ppm(b"\x89PNG"), None);
    }
}
