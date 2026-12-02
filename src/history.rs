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





    pub fn last_n(&self, n: usize) -> Vec<f32> {
        let skip = self.buf.len().saturating_sub(n);
        self.buf.iter().skip(skip).copied().collect()
    }


}

impl History {
    /// The most recent `n` samples reduced to at most `points` values.
    /// `peak` keeps bucket maxima (good for bursty rates); otherwise averages.
    pub fn window(&self, n: usize, points: usize, peak: bool) -> Vec<f32> {
        let v = self.last_n(n);
        if v.len() <= points || points == 0 {
            return v;
        }
        let bucket = v.len() as f32 / points as f32;
        (0..points)
            .map(|i| {
                let a = (i as f32 * bucket) as usize;
                let b = (((i + 1) as f32 * bucket) as usize).clamp(a + 1, v.len());
                let s = &v[a..b];
                if peak {
                    s.iter().copied().fold(0.0, f32::max)
                } else {
                    s.iter().sum::<f32>() / s.len() as f32
                }
            })
            .collect()
    }
}
