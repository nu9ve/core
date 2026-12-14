//! CPython semantics for an engine ported from Python whose answers must match it byte for byte.
//!
//! Every helper reproduces CPython exactly for the inputs it accepts and returns `None` for the rest;
//! the engine turns that `None` into `not_ported` (nu9ve-engine-v1 §5), so Python still decides the
//! cases Rust does not reproduce. The reference is CPython 3.14: `data/py-vectors-v1.json` is written
//! by it (`scripts/py-vectors.py`) and `tests/vectors.rs` checks this crate against it.
//!
//! * [`repr`]: `repr(float)`, `format(x, "g")`, `repr(str)`, `round`, `float(text)`, `str(value)`.
//! * [`text`]: `str.isspace`, `strip`, `split`/`join`, `lower`, `casefold`, `title`, `splitlines`.
//! * [`unicode`]: the Unicode 15.0 tables of `isprintable`, `isalnum` and `casefold`.
//! * [`json`]: `json.dumps` with its options, Python truthiness and `==` of loaded values.
//! * [`num`]: `int` and `float` kept apart: arithmetic, `min`, `max`, `sum`, `round`, `int()`.
//! * [`paths`]: `PurePosixPath` and `Path.expanduser`/`resolve`.
//! * [`random`]: `random.Random` (MT19937) with its seeding and draws.
//! * [`math`]: `math.hypot`, `math.dist`, `x ** y`, `sin`/`cos` as CPython calls them, and SHA-1.
//!
//! Python's `datetime` is in `nu9ve-time`.
pub mod json;
pub mod math;
pub mod num;
pub mod paths;
pub mod random;
pub mod repr;
pub mod text;
pub mod unicode;
