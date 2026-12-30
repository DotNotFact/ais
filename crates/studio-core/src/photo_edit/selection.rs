use super::{EditError, Mask, Photo};

type Point = (usize, usize);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Add,
    Subtract,
}

pub struct Selection {
    width: usize,
    height: usize,
    cells: Vec<bool>,
}

impl Photo {
    /// Пустое выделение размера исходника.
    #[must_use]
    pub fn selection(&self) -> Selection {
        Selection {
            width: self.width,
            height: self.pixels.len() / self.width,
            cells: vec![false; self.pixels.len()],
        }
    }
}

impl Selection {
    #[must_use]
    pub fn cells(&self) -> &[bool] {
        &self.cells
    }

    /// Применяет растушёвку один раз после редактирования выделения.
    ///
    /// # Errors
    /// Передаёт ошибку размера маски.
    pub fn mask(&self, radius: u8) -> Result<Mask, EditError> {
        Mask::new(self.width, self.height, &self.cells, radius)
    }

    /// Объединение или разность двух выделений.
    ///
    /// # Errors
    /// Несовместимые размеры.
    pub fn combine(&mut self, other: &Self, mode: Mode) -> Result<(), EditError> {
        if self.width != other.width || self.height != other.height {
            return Err(EditError::Dimensions);
        }
        for (cell, &hit) in self.cells.iter_mut().zip(&other.cells) {
            if hit {
                *cell = mode == Mode::Add;
            }
        }
        Ok(())
    }

    fn span(&mut self, y: usize, left: usize, right: usize, mode: Mode) {
        let start = y * self.width;
        self.cells[start + left..start + right].fill(mode == Mode::Add);
    }

    /// Прямоугольник между двумя углами. Правый и нижний края исключены.
    ///
    /// # Errors
    /// Угол вне границ холста.
    pub fn rectangle(&mut self, (x, y): Point, (u, v): Point, mode: Mode) -> Result<(), EditError> {
        if x.max(u) > self.width || y.max(v) > self.height {
            return Err(EditError::Dimensions);
        }
        for row in y.min(v)..y.max(v) {
            self.span(row, x.min(u), x.max(u), mode);
        }
        Ok(())
    }

    /// Замкнутое лассо по углам пикселей. Центр пикселя проверяется по правилу чётности.
    ///
    /// # Errors
    /// Меньше трёх вершин или вершина за границей холста.
    pub fn lasso(&mut self, points: &[Point], mode: Mode) -> Result<(), EditError> {
        if points.len() < 3
            || points
                .iter()
                .any(|&(x, y)| x > self.width || y > self.height)
        {
            return Err(EditError::Dimensions);
        }
        let mut cuts = Vec::new();
        let top = points.iter().map(|p| p.1).min().unwrap_or(0);
        let bottom = points.iter().map(|p| p.1).max().unwrap_or(0);
        for row in top..bottom {
            cuts.clear();
            for (&p, &q) in points.iter().zip(points.iter().cycle().skip(1)) {
                let ((x, y), (u, v)) = if p.1 < q.1 { (p, q) } else { (q, p) };
                if row < y || row >= v {
                    continue;
                }
                // ceil(x пересечения – 1/2), целая арифметика без дрожания границы.
                let dy = (v - y) as i128;
                let dx = u as i128 - x as i128;
                let numerator = (2 * x as i128 - 1) * dy + (2 * (row - y) as i128 + 1) * dx;
                let cut = -(-numerator).div_euclid(2 * dy);
                cuts.push(usize::try_from(cut).map_err(|_| EditError::Dimensions)?);
            }
            cuts.sort_unstable();
            for pair in cuts.chunks_exact(2) {
                self.span(row, pair[0], pair[1], mode);
            }
        }
        Ok(())
    }

    fn dab(&mut self, x: usize, y: usize, r: usize, mode: Mode) {
        for row in y.saturating_sub(r)..=y.saturating_add(r).min(self.height - 1) {
            let d = row.abs_diff(y);
            let half = (r * r - d * d).isqrt();
            self.span(
                row,
                x.saturating_sub(half),
                (x + half + 1).min(self.width),
                mode,
            );
        }
    }

    /// Круглая кисть. Центры следуют по линии Брезенхэма, круг обрезается по холсту.
    ///
    /// # Errors
    /// Пустой штрих или центр кисти вне холста. Отклоняется весь штрих.
    pub fn brush(&mut self, points: &[Point], radius: u16, mode: Mode) -> Result<(), EditError> {
        if points.is_empty()
            || points
                .iter()
                .any(|&(x, y)| x >= self.width || y >= self.height)
        {
            return Err(EditError::Dimensions);
        }
        let (mut x, mut y) = points[0];
        self.dab(x, y, usize::from(radius), mode);
        for &(u, v) in &points[1..] {
            let dx = x.abs_diff(u) as i128;
            let dy = y.abs_diff(v) as i128;
            let mut err = dx - dy;
            while (x, y) != (u, v) {
                let twice = 2 * err;
                if twice > -dy {
                    err -= dy;
                    x = if x < u { x + 1 } else { x - 1 };
                }
                if twice < dx {
                    err += dx;
                    y = if y < v { y + 1 } else { y - 1 };
                }
                self.dab(x, y, usize::from(radius), mode);
            }
        }
        Ok(())
    }
}
