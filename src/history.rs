use std::collections::VecDeque;

/// Fixed-capacity ring buffer of samples, oldest first.
#[derive(Debug, Clone)]
pub struct History {
    buf: VecDeque<f32>,
    cap: usize,
}

impl History {
    pub fn new(cap: usize) -> Self {
        Self { buf: VecDeque::with_capacity(cap), cap }
    }

    pub fn push(&mut self, v: f32) {
        if self.buf.len() == self.cap {
            self.buf.pop_front();
        }
        self.buf.push_back(if v.is_finite() { v } else { 0.0 });
    }

    pub fn capacity(&self) -> usize {
        self.cap
    }

    pub fn len(&self) -> usize {
        self.buf.len()
    }

    pub fn get(&self, i: usize) -> f32 {
        self.buf.get(i).copied().unwrap_or(0.0)
    }

    pub fn values(&self) -> Vec<f32> {
        self.buf.iter().copied().collect()
    }

    pub fn last_n(&self, n: usize) -> Vec<f32> {
        let skip = self.buf.len().saturating_sub(n);
        self.buf.iter().skip(skip).copied().collect()
    }

    pub fn max(&self) -> f32 {
        self.buf.iter().copied().fold(0.0, f32::max)
    }

    #[allow(dead_code)]
    pub fn avg(&self) -> f32 {
        if self.buf.is_empty() {
            0.0
        } else {
            self.buf.iter().sum::<f32>() / self.buf.len() as f32
        }
    }
}
