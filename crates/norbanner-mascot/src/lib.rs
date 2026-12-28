//! The desktop's mascot: her drawing, her skeleton and what she does. No
//! Windows here: the shell gives her the time, the pointer and what goes on,
//! and draws the meshes she hands back.
//!
//! She is a puppet: each piece (`art`) is painted once, and every frame only
//! bends it (`rig`), as some forty numbers say (`values`) that springs carry
//! from one pose (`poses`) to the next (`life`).

pub mod art;
pub mod life;
pub mod mesh;
pub mod poses;
pub mod rig;
pub mod values;

pub use life::{Mascot, Pace, Spot, World};
pub use mesh::Frame;
pub use rig::{Look, Outfit};

/// The place she is drawn in, in her own units: left, top, width, height.
pub const STAGE: (f64, f64, f64, f64) = (-44.0, -40.0, 760.0, 752.0);
