use crate::ffi::*;
use serde::{Deserialize, Serialize};
use std::ffi::c_void;

pub(crate) const REFERENCE_WIDTH: f64 = 2560.0;
pub(crate) const REFERENCE_HEIGHT: f64 = 1080.0;

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
pub(crate) struct Point {
    pub(crate) x: f64,
    pub(crate) y: f64,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
pub(crate) struct QuadLayout {
    pub(crate) width: f64,
    pub(crate) height: f64,
    pub(crate) corners: [Point; 4],
}

impl QuadLayout {
    pub(crate) fn validate(self) -> Result<Self, String> {
        if !self.width.is_finite()
            || !self.height.is_finite()
            || self.width <= 0.0
            || self.height <= 0.0
            || self
                .corners
                .iter()
                .any(|point| !point.x.is_finite() || !point.y.is_finite())
        {
            return Err("widget geometry contains a non-finite or non-positive value".to_owned());
        }
        if self.corners.iter().any(|point| {
            !(0.0..=REFERENCE_WIDTH).contains(&point.x)
                || !(0.0..=REFERENCE_HEIGHT).contains(&point.y)
        }) {
            return Err("widget corners are outside the desktop bounds".to_owned());
        }
        let top = vector_between(self.corners[0], self.corners[1]);
        let left = vector_between(self.corners[0], self.corners[3]);
        if (top.x * left.y - top.y * left.x).abs() < 1.0e-4 {
            return Err("widget corners do not define a usable content area".to_owned());
        }
        Ok(self)
    }

    pub(crate) fn input_rectangle(self) -> (i32, i32, i32, i32) {
        let min_x = self
            .corners
            .iter()
            .map(|point| point.x)
            .fold(f64::INFINITY, f64::min);
        let min_y = self
            .corners
            .iter()
            .map(|point| point.y)
            .fold(f64::INFINITY, f64::min);
        let max_x = self
            .corners
            .iter()
            .map(|point| point.x)
            .fold(f64::NEG_INFINITY, f64::max);
        let max_y = self
            .corners
            .iter()
            .map(|point| point.y)
            .fold(f64::NEG_INFINITY, f64::max);
        let left = min_x.floor().max(0.0);
        let top = min_y.floor().max(0.0);
        let right = max_x.ceil().min(REFERENCE_WIDTH);
        let bottom = max_y.ceil().min(REFERENCE_HEIGHT);
        (
            left as i32,
            top as i32,
            (right - left).max(1.0) as i32,
            (bottom - top).max(1.0) as i32,
        )
    }

    pub(crate) fn content_transform(self) -> cairo_matrix_t {
        let horizontal = vector_between(self.corners[0], self.corners[1]);
        let vertical = vector_between(self.corners[0], self.corners[3]);
        cairo_matrix_t {
            xx: horizontal.x / self.width,
            yx: horizontal.y / self.width,
            xy: vertical.x / self.height,
            yy: vertical.y / self.height,
            x0: self.corners[0].x,
            y0: self.corners[0].y,
        }
    }

    pub(crate) fn local_point(self, point: Point) -> Option<(f64, f64)> {
        let transform = self.content_transform();
        let determinant = transform.xx * transform.yy - transform.xy * transform.yx;
        if determinant.abs() < 1.0e-12 {
            return None;
        }
        let x = point.x - transform.x0;
        let y = point.y - transform.y0;
        Some((
            (x * transform.yy - y * transform.xy) / determinant,
            (y * transform.xx - x * transform.yx) / determinant,
        ))
    }

    #[cfg(test)]
    pub(crate) fn point_from_local(self, x: f64, y: f64) -> Point {
        let transform = self.content_transform();
        Point {
            x: transform.xx * x + transform.xy * y + transform.x0,
            y: transform.yx * x + transform.yy * y + transform.y0,
        }
    }
}

pub(crate) fn vector_between(start: Point, end: Point) -> Point {
    Point {
        x: end.x - start.x,
        y: end.y - start.y,
    }
}

pub(crate) fn point_in_polygon(corners: [Point; 4], point: Point) -> bool {
    if !point.x.is_finite() || !point.y.is_finite() {
        return false;
    }
    let mut inside = false;
    for index in 0..corners.len() {
        let a = corners[index];
        let b = corners[(index + 1) % corners.len()];
        let edge = vector_between(a, b);
        let relative = vector_between(a, point);
        let cross = edge.x * relative.y - edge.y * relative.x;
        let dot = edge.x * relative.x + edge.y * relative.y;
        let length_squared = edge.x * edge.x + edge.y * edge.y;
        if cross.abs() <= 1.0e-6 && dot >= 0.0 && dot <= length_squared {
            return true;
        }
        if (a.y > point.y) != (b.y > point.y)
            && point.x < (b.x - a.x) * (point.y - a.y) / (b.y - a.y) + a.x
        {
            inside = !inside;
        }
    }
    inside
}

pub(crate) unsafe fn polygon_path(cr: *mut c_void, corners: [Point; 4]) {
    cairo_new_path(cr);
    cairo_move_to(cr, corners[0].x, corners[0].y);
    for corner in &corners[1..] {
        cairo_line_to(cr, corner.x, corner.y);
    }
    cairo_close_path(cr);
}
