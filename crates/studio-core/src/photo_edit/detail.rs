//! E02: смета и сравнение локального результата до его принятия.
use super::{EditError, Mask, Photo, Pixel, blend};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Method {
    Exact,
    Detail(u8),
}

#[derive(Default, Debug, Clone, Copy)]
pub struct Rates {
    pub micro_rub_per_mp: Option<u64>,
    pub ms_per_mp: Option<u64>,
}

#[derive(Debug, Clone, Copy)]
pub struct Estimate {
    pub method: Method,
    pub origin: (usize, usize),
    pub region: (usize, usize),
    pub output: (usize, usize),
    pub rgba_bytes: usize,
    pub cost_micro_rub: Option<u64>,
    pub expected_ms: Option<u64>,
}

pub struct Plan {
    canvas: (usize, usize),
    estimate: Estimate,
    before: Vec<Pixel>,
    coverage: Vec<u8>,
}

pub struct Comparison<'a> {
    plan: &'a Plan,
    after: Vec<Pixel>,
}

fn quote(rate: Option<u64>, pixels: usize) -> Result<Option<u64>, EditError> {
    rate.map(|value| {
        let total = (u128::from(value) * pixels as u128).div_ceil(1_000_000);
        u64::try_from(total).map_err(|_| EditError::Budget)
    })
    .transpose()
}

impl Photo {
    /// Ограничивает заявку прямоугольником охвата и вычисляет оценку до запуска.
    ///
    /// # Errors
    /// Неверная маска или масштаб, пустое выделение, превышение лимита либо переполнение.
    pub fn plan(
        &self,
        mask: &Mask,
        method: Method,
        max_pixels: usize,
        rates: Rates,
    ) -> Result<Plan, EditError> {
        self.check(mask, &self.pixels)?;
        let scale = match method {
            Method::Exact => 1,
            Method::Detail(0 | 1) => return Err(EditError::Scale),
            Method::Detail(n) => usize::from(n),
        };
        let canvas = (self.width, self.pixels.len() / self.width);
        let (mut left, mut top) = canvas;
        let (mut right, mut bottom) = (0, 0);
        for (row, values) in mask.coverage.chunks_exact(self.width).enumerate() {
            if let Some(first) = values.iter().position(|&a| a > 0) {
                left = left.min(first);
                top = top.min(row);
                right = right.max(values.iter().rposition(|&a| a > 0).unwrap_or(first) + 1);
                bottom = row + 1;
            }
        }
        if right == 0 {
            return Err(EditError::Empty);
        }
        let region = (right - left, bottom - top);
        let output = (
            region.0.checked_mul(scale).ok_or(EditError::Budget)?,
            region.1.checked_mul(scale).ok_or(EditError::Budget)?,
        );
        let pixels = output
            .0
            .checked_mul(output.1)
            .filter(|&n| n <= max_pixels)
            .ok_or(EditError::Budget)?;
        let estimate = Estimate {
            method,
            origin: (left, top),
            region,
            output,
            rgba_bytes: pixels
                .checked_mul(size_of::<Pixel>())
                .ok_or(EditError::Budget)?,
            cost_micro_rub: quote(rates.micro_rub_per_mp, pixels)?,
            expected_ms: quote(rates.ms_per_mp, pixels)?,
        };
        let mut before = Vec::with_capacity(region.0 * region.1);
        let mut coverage = Vec::with_capacity(before.capacity());
        for y in top..bottom {
            let start = y * self.width + left;
            before.extend_from_slice(&self.pixels[start..start + region.0]);
            coverage.extend_from_slice(&mask.coverage[start..start + region.0]);
        }
        Ok(Plan {
            canvas,
            estimate,
            before,
            coverage,
        })
    }
}

impl Plan {
    #[must_use]
    pub const fn estimate(&self) -> Estimate {
        self.estimate
    }

    #[must_use]
    pub fn before(&self) -> &[Pixel] {
        &self.before
    }

    #[must_use]
    pub fn coverage(&self) -> &[u8] {
        &self.coverage
    }

    /// Показывает вариант в координатах исходника. Полноразмерный результат остаётся у вызывающего.
    ///
    /// # Errors
    /// Неверные размеры или длина буфера результата.
    pub fn compare(
        &self,
        size: (usize, usize),
        output: &[Pixel],
    ) -> Result<Comparison<'_>, EditError> {
        if size != self.estimate.output || output.len() != size.0 * size.1 {
            return Err(EditError::Dimensions);
        }
        let width = self.estimate.region.0;
        let scale = size.0 / width;
        let mut after = self.before.clone();
        for (i, pixel) in after.iter_mut().enumerate() {
            let amount = self.coverage[i];
            if amount == 0 {
                continue;
            }
            let candidate = if scale == 1 {
                output[i]
            } else {
                let start = ((i / width) * size.0 + i % width) * scale;
                reduce(&output[start..], size.0, scale)
            };
            *pixel = blend(*pixel, candidate, amount);
        }
        Ok(Comparison { plan: self, after })
    }
}

// Усредняем блок в масштабе исходника с весами по альфе. Максимальный блок 255×255.
fn reduce(pixels: &[Pixel], stride: usize, scale: usize) -> Pixel {
    let mut alpha = 0_u64;
    let mut color = [0_u64; 3];
    for row in pixels.chunks(stride).take(scale) {
        for p in &row[..scale] {
            let weight = u64::from(p[3]);
            alpha += weight;
            for (dest, &channel) in color.iter_mut().zip(p) {
                *dest += weight * u64::from(channel);
            }
        }
    }
    let mut result = [0; 4];
    for (channel, sum) in result.iter_mut().zip(color) {
        *channel = u8::try_from((sum + alpha / 2).checked_div(alpha).unwrap_or_default())
            .unwrap_or(u8::MAX);
    }
    let count = (scale * scale) as u64;
    result[3] = u8::try_from((alpha + count / 2) / count).unwrap_or(u8::MAX);
    result
}

impl Comparison<'_> {
    #[must_use]
    pub fn after(&self) -> &[Pixel] {
        &self.after
    }

    /// Принимает сравнение как одну отменяемую правку. Проверяет область до записи.
    ///
    /// # Errors
    /// Холст изменил размер либо область редактировалась после составления плана.
    pub fn accept(&self, photo: &mut Photo) -> Result<usize, EditError> {
        if self.plan.canvas != (photo.width, photo.pixels.len() / photo.width) {
            return Err(EditError::Dimensions);
        }
        let (left, top) = self.plan.estimate.origin;
        let width = self.plan.estimate.region.0;
        let mut delta = Vec::new();
        for (i, &before) in self.plan.before.iter().enumerate() {
            let pos = (top + i / width) * photo.width + left + i % width;
            if photo.pixels[pos] != before {
                return Err(EditError::Stale);
            }
            if self.after[i] != before {
                delta.push((pos, before));
            }
        }
        for (row, values) in self.after.chunks_exact(width).enumerate() {
            let start = (top + row) * photo.width + left;
            photo.pixels[start..start + width].copy_from_slice(values);
        }
        Ok(photo.remember(delta))
    }
}
