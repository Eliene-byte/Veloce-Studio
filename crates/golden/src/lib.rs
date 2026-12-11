//! Golden-image tests for Veloce Studio's renderer (test-only crate; the library is empty).
//!
//! `tests/golden.rs` builds small procedural projects (no media files), renders one frame of each
//! through the CPU reference compositor (`veloce-render`) and compares it with a committed PNG
//! in `goldens/` using `veloce_testkit::golden`. The same scenes are composited on the GPU
//! (`veloce-gpu`) when an adapter is available and compared with the CPU result.
//!
//! Regenerate references with `VELOCE_BLESS=1 cargo test -p veloce-golden`.
