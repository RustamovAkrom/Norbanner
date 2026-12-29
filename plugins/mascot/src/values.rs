//! The numbers that place every part of her.

use std::ops::{Index, IndexMut};

macro_rules! values {
    ($($key:ident $name:literal $base:literal $stiff:literal $damp:literal,)*) => {
        /// One number of the skeleton.
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum K { $($key,)* }

        /// All of them, in order.
        pub const ALL: &[K] = &[$(K::$key,)*];
        /// At rest.
        const BASE: [f64; ALL.len()] = [$($base,)*];
        /// The spring that carries each: its stiffness and its damping.
        pub const SPRINGS: [(f64, f64); ALL.len()] = [$(($stiff, $damp),)*];

        impl K {
            /// Its name in the prototype.
            #[must_use]
            pub fn name(self) -> &'static str {
                match self { $(K::$key => $name,)* }
            }
        }
    };
}

values! {
    // The eyelids, brows and gaze.
    Lid "lid" 0.0 320.0 32.0,
    BrowA "browA" 0.0 170.0 20.0,
    BrowY "browY" 0.0 170.0 20.0,
    LookX "lookX" 0.0 170.0 20.0,
    LookY "lookY" 0.0 170.0 20.0,
    Iris "iris" 1.0 170.0 20.0,
    Blush "blush" 0.0 40.0 12.0,
    // The head and the whole body.
    Tilt "tilt" -3.5 110.0 12.0,
    Hx "hx" 0.0 260.0 20.0,
    Hy "hy" 0.0 180.0 15.0,
    Squash "squash" 0.0 300.0 16.0,
    Jump "jump" 0.0 260.0 24.0,
    Lean "lean" 0.0 110.0 13.0,
    Sit "sit" 0.0 130.0 18.0,
    Wag "wag" 0.4 9.0 6.5,
    Tear "tear" 0.0 170.0 20.0,
    // The hair, and its tips a moment later.
    Sway "sway" 0.0 60.0 6.0,
    Sway2 "sway2" 0.0 44.0 3.6,
    Breath "breath" 0.0 90.0 18.0,
    // The face's turn and the body's.
    Gx "gx" 0.0 70.0 13.0,
    Gy "gy" 0.0 70.0 13.0,
    Gb "gb" 0.0 42.0 11.0,
    Px "px" 0.0 400.0 40.0,
    // The feet's pitch, and the tail's side.
    Pl "pl" 0.0 300.0 26.0,
    Pr "pr" 0.0 300.0 26.0,
    Tail "cola" 1.0 120.0 20.0,
    // The spine: the hips and the chest, each with its lean.
    HipX "hipx" 0.0 120.0 15.0,
    HipR "hipr" 0.0 120.0 15.0,
    ChestX "chx" 0.0 90.0 13.0,
    ChestR "cht" 0.0 90.0 13.0,
    Dip "dip" 0.0 230.0 22.0,
    Pop "pop" 1.0 260.0 15.0,
    MouthPop "mpop" 1.0 420.0 22.0,
    // Hands and feet.
    Lx "lx" 250.0 190.0 19.0,
    Ly "ly" 506.0 190.0 19.0,
    Rx "rx" 410.0 190.0 19.0,
    Ry "ry" 506.0 190.0 19.0,
    Fl "fl" 296.0 300.0 26.0,
    Fly "fly" 655.0 300.0 26.0,
    Fr "fr" 364.0 300.0 26.0,
    Fry "fry" 655.0 300.0 26.0,
    Open "open" 0.0 520.0 36.0,
    Phones "phones" 0.0 130.0 16.0,
    Cheek "cheek" 0.0 170.0 20.0,
    Gloom "gloom" 0.0 170.0 20.0,
}

/// A place for every part.
#[derive(Clone, Debug, PartialEq)]
pub struct Values([f64; ALL.len()]);

impl Default for Values {
    fn default() -> Self {
        Self(BASE)
    }
}

impl Values {
    #[must_use]
    pub fn still() -> Self {
        Self([0.0; ALL.len()])
    }

    /// Sets several at once.
    pub fn set(&mut self, all: &[(K, f64)]) {
        for (k, v) in all {
            self[*k] = *v;
        }
    }
}

impl Index<K> for Values {
    type Output = f64;
    fn index(&self, k: K) -> &f64 {
        &self.0[k as usize]
    }
}

impl IndexMut<K> for Values {
    fn index_mut(&mut self, k: K) -> &mut f64 {
        &mut self.0[k as usize]
    }
}

#[must_use]
pub fn clamp(v: f64) -> f64 {
    v.clamp(0.0, 1.0)
}

#[must_use]
pub fn mix(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

#[must_use]
pub fn smooth(t: f64) -> f64 {
    let t = clamp(t);
    t * t * (3.0 - 2.0 * t)
}
