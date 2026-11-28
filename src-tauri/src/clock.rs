//! A stopwatch for log lines. `std::time::Instant` panics in the browser's wasm build (there is no monotonic
//! clock to read), so there it always reports 0.

#[cfg(not(target_family = "wasm"))]
pub struct Stopwatch(std::time::Instant);

#[cfg(not(target_family = "wasm"))]
impl Stopwatch {
    pub fn start() -> Self {
        Stopwatch(std::time::Instant::now())
    }
    pub fn elapsed_ms(&self) -> u128 {
        self.0.elapsed().as_millis()
    }
}

#[cfg(target_family = "wasm")]
pub struct Stopwatch;

#[cfg(target_family = "wasm")]
impl Stopwatch {
    pub fn start() -> Self {
        Stopwatch
    }
    pub fn elapsed_ms(&self) -> u128 {
        0
    }
}
