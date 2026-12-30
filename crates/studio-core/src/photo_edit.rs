//! E01: локальная правка декодированного RGBA8 в порядке строк.
//! Принимает готовый результат очереди. Никакого ввода-вывода или запуска движков.
use std::{collections::VecDeque, num::NonZeroUsize};

mod detail;
mod selection;
pub use detail::{Comparison, Estimate, Method, Plan, Rates};
pub use selection::{Mode, Selection};

pub type Pixel = [u8; 4];

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum EditError {
    #[error("Размеры не совпадают. Используйте маску и результат в размере исходника.")]
    Dimensions,
    #[error("Выделение пустое. Отметьте область правки.")]
    Empty,
    #[error("Для детализации выберите увеличение от двух раз.")]
    Scale,
    #[error("Превышен лимит расчёта. Уменьшите выделение или масштаб.")]
    Budget,
    #[error("Область уже изменена. Повторите сравнение с новой версией.")]
    Stale,
    #[error("Изменён пиксель ({x}, {y}) вне маски. Отклоните эту версию.")]
    Outside { x: usize, y: usize },
}

fn validate(width: usize, height: usize, len: usize) -> Result<(), EditError> {
    if len == 0 || width.checked_mul(height) != Some(len) {
        return Err(EditError::Dimensions);
    }
    Ok(())
}

/// Бинарное выделение с линейным спадом на внешней границе.
pub struct Mask {
    width: usize,
    coverage: Vec<u8>,
}

impl Mask {
    /// Радиус в пикселях исходника. Соседи по диагонали тоже входят в полосу.
    ///
    /// # Errors
    /// Пустой холст, переполнение площади или неверная длина массива.
    pub fn new(
        width: usize,
        height: usize,
        selected: &[bool],
        radius: u8,
    ) -> Result<Self, EditError> {
        validate(width, height, selected.len())?;
        let limit = u16::from(radius) + 1;
        let mut distances: Vec<_> = selected
            .iter()
            .map(|&s| if s { 0 } else { limit })
            .collect();
        // Два прохода дают минимум расстояний Чебышёва за линейное время.
        for _ in 0..2 {
            for i in 0..distances.len() {
                let x = i % width;
                let mut best = distances[i];
                if x > 0 {
                    best = best.min(distances[i - 1] + 1);
                }
                if i >= width {
                    let above = i - width;
                    let first = above - usize::from(x > 0);
                    let last = above + usize::from(x + 1 < width);
                    for &d in &distances[first..=last] {
                        best = best.min(d + 1);
                    }
                }
                distances[i] = best;
            }
            distances.reverse();
        }
        let coverage = distances
            .into_iter()
            .map(|d| {
                let weight = ((limit - d) * 255 + limit / 2) / limit;
                u8::try_from(weight).unwrap_or(u8::MAX)
            })
            .collect();
        Ok(Self { width, coverage })
    }
}

// Взвешивание с учётом альфа-канала исключает ореол от RGB прозрачного фона.
fn blend(old: Pixel, new: Pixel, amount: u8) -> Pixel {
    if amount == 0 || old == new {
        return old;
    }
    if amount == u8::MAX {
        return new;
    }
    let a = u32::from(old[3]) * (255 - u32::from(amount));
    let b = u32::from(new[3]) * u32::from(amount);
    let alpha = a + b;
    if alpha == 0 {
        return old;
    }
    let mut pixel = [0; 4];
    for i in 0..3 {
        let channel = (u32::from(old[i]) * a + u32::from(new[i]) * b + alpha / 2) / alpha;
        pixel[i] = u8::try_from(channel).unwrap_or(u8::MAX);
    }
    pixel[3] = u8::try_from((alpha + 127) / 255).unwrap_or(u8::MAX);
    pixel
}

pub struct Photo {
    width: usize,
    pixels: Vec<Pixel>,
    history: VecDeque<Vec<(usize, Pixel)>>,
    history_limit: NonZeroUsize,
}

impl Photo {
    /// Открывает декодированный буфер, без изменения исходного файла.
    ///
    /// # Errors
    /// Пустой холст, переполнение площади или неверная длина массива.
    pub fn new(
        width: usize,
        height: usize,
        pixels: Vec<Pixel>,
        history_limit: NonZeroUsize,
    ) -> Result<Self, EditError> {
        validate(width, height, pixels.len())?;
        Ok(Self {
            width,
            pixels,
            history: VecDeque::new(),
            history_limit,
        })
    }

    #[must_use]
    pub fn pixels(&self) -> &[Pixel] {
        &self.pixels
    }

    fn check(&self, mask: &Mask, candidate: &[Pixel]) -> Result<(), EditError> {
        if mask.width != self.width
            || mask.coverage.len() != self.pixels.len()
            || candidate.len() != self.pixels.len()
        {
            return Err(EditError::Dimensions);
        }
        Ok(())
    }

    /// Проверка готовой версии относительно текущей, в том числе после декодирования экспорта.
    ///
    /// # Errors
    /// Несовместимый размер или первый отличающийся пиксель за границей расширения.
    pub fn verify_outside(&self, mask: &Mask, result: &[Pixel]) -> Result<(), EditError> {
        self.check(mask, result)?;
        for (i, &pixel) in result.iter().enumerate() {
            if mask.coverage[i] == 0 && pixel != self.pixels[i] {
                return Err(EditError::Outside {
                    x: i % self.width,
                    y: i / self.width,
                });
            }
        }
        Ok(())
    }

    /// Возвращает число изменённых пикселей. Пустая правка не тратит шаг истории.
    ///
    /// # Errors
    /// Несовместимый размер маски или результата. Правка отклоняется целиком.
    pub fn apply(&mut self, mask: &Mask, candidate: &[Pixel]) -> Result<usize, EditError> {
        self.check(mask, candidate)?;
        let mut delta = Vec::new();
        for (i, pixel) in self.pixels.iter_mut().enumerate() {
            let next = blend(*pixel, candidate[i], mask.coverage[i]);
            if *pixel != next {
                delta.push((i, *pixel));
                *pixel = next;
            }
        }
        Ok(self.remember(delta))
    }

    fn remember(&mut self, delta: Vec<(usize, Pixel)>) -> usize {
        let changed = delta.len();
        if changed != 0 {
            if self.history.len() == self.history_limit.get() {
                self.history.pop_front();
            }
            self.history.push_back(delta);
        }
        changed
    }

    /// Восстанавливает все четыре канала. Возвращает false при пустой истории.
    pub fn undo(&mut self) -> bool {
        let Some(delta) = self.history.pop_back() else {
            return false;
        };
        for (i, old) in delta {
            self.pixels[i] = old;
        }
        true
    }
}
