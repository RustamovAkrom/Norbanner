//! Her life: which pose comes next, the springs that take her there, and
//! what she makes of the pointer, the music, the weather and the hour.

use std::f64::consts::PI;

use crate::{
    mesh::Frame,
    poses::{BEAT, Pose},
    rig::{Elbows, Look, Outfit, character, drop_of, signs},
    values::{ALL, K, SPRINGS, Values},
};

/// What goes on around her.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct World {
    /// Something is playing.
    pub music: bool,
    /// The battery runs out.
    pub weak: bool,
    pub raining: bool,
    pub cold: bool,
    pub night: bool,
}

/// How often she needs drawing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pace {
    /// Asleep: she only breathes.
    Drowsy,
    /// Standing, sitting or lying about.
    Calm,
    /// In the middle of something.
    Lively,
}

/// A part of her that can be touched.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spot {
    Head,
    Tail,
    Body,
}

/// How she goes about the screen: a pose that walks, which way (−1 or 1) and
/// how many radians into its walk.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gait {
    pub pose: Pose,
    pub dir: f64,
    pub phase: f64,
}

struct Grab {
    moved: bool,
    dx: f64,
    dy: f64,
}

struct Meal {
    t: f64,
    folder: bool,
}

/// How long she chews and savours what she is given.
const BITTEN: f64 = 3.45;
const CHEWED: f64 = 5.2;
const EATEN: f64 = 6.8;

/// Seconds without anybody by until she sits, lies down and sleeps.
const SITS: f64 = 90.0;
const LIES: f64 = 180.0;
const SLEEPS: f64 = 240.0;

/// What she does by herself now and then, for how long, and how likely.
const WHIMS: &[(Pose, f64, u32)] = &[
    (Pose::Looking, 6.0, 5),
    (Pose::Stretching, 4.5, 4),
    (Pose::Spinning, 3.2, 3),
    (Pose::Waving, 2.8, 3),
    (Pose::Thinking, 4.5, 3),
    (Pose::LookingUp, 3.0, 2),
    (Pose::Jumping, 2.1, 2),
    (Pose::Love, 3.0, 1),
    (Pose::Happy, 3.5, 2),
    (Pose::Leaving, 3.9, 1),
];

/// The mascot.
pub struct Mascot {
    v: Values,
    speed: Values,
    pose: Pose,
    next: Option<(Pose, f64)>,
    /// Kept in this pose, whatever goes on.
    fixed: Option<Pose>,
    /// For a while: until when.
    whim: Option<(Pose, f64)>,
    clock: f64,
    since: f64,
    wag: f64,
    elbows: Elbows,
    eyes: &'static str,
    mouth: &'static str,
    face_at: Option<f64>,
    blink: f64,
    pointer: Option<[f64; 2]>,
    /// When the pointer last went somewhere else.
    stirred: f64,
    grab: Option<Grab>,
    gait: Option<Gait>,
    /// Off the ground: whether she goes up.
    air: Option<bool>,
    offered: bool,
    meal: Option<Meal>,
    petted: f64,
    petted_for: f64,
    idle: f64,
    dance: usize,
    dance_at: f64,
    whim_at: f64,
    world: World,
    seed: u64,
    /// Without animations: she only changes pose.
    pub still: bool,
}

impl Mascot {
    #[must_use]
    pub fn new(seed: u64) -> Self {
        Self {
            v: Values::default(),
            speed: Values::still(),
            pose: Pose::Normal,
            next: None,
            fixed: None,
            whim: None,
            clock: 0.0,
            since: 0.0,
            wag: 0.0,
            elbows: Elbows::default(),
            eyes: "open",
            mouth: "seria",
            face_at: None,
            blink: 2.0,
            pointer: None,
            stirred: 0.0,
            grab: None,
            gait: None,
            air: None,
            offered: false,
            meal: None,
            petted: 0.0,
            petted_for: 0.0,
            idle: 0.0,
            dance: 0,
            dance_at: 0.0,
            whim_at: 12.0,
            world: World::default(),
            seed: seed | 1,
            still: false,
        }
    }

    /// Leaves nothing to chance, to compare her with the prototype.
    #[doc(hidden)]
    pub fn steady(&mut self) {
        self.seed = 0;
    }

    /// From 0 to 1.
    fn chance(&mut self) -> f64 {
        if self.seed == 0 {
            return 0.5;
        }
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 7;
        self.seed ^= self.seed << 17;
        (self.seed >> 11) as f64 / (1u64 << 53) as f64
    }

    #[must_use]
    pub fn pose(&self) -> Pose {
        self.pose
    }

    #[must_use]
    pub fn values(&self) -> &Values {
        &self.v
    }

    /// Her face now: her eyes and her mouth.
    #[must_use]
    pub fn face(&self) -> (&'static str, &'static str) {
        (self.eyes, self.mouth)
    }

    /// How her hands move, for the wrists to lag.
    #[must_use]
    pub fn hands_speed(&self) -> [[f64; 2]; 2] {
        let s = |k| self.speed[k];
        [[s(K::Lx), s(K::Ly)], [s(K::Rx), s(K::Ry)]]
    }

    /// Keeps her in a pose; `None` lets her go.
    pub fn keep(&mut self, pose: Option<Pose>) {
        self.fixed = pose;
    }

    /// Asks her to do something for a while.
    pub fn play(&mut self, pose: Pose, seconds: f64) {
        self.whim = Some((pose, self.clock + seconds));
        self.idle = 0.0;
    }

    pub fn world(&mut self, world: World) {
        if world.music && !self.world.music {
            self.dance = 0;
            self.dance_at = self.clock + 16.0 * PI / BEAT;
        }
        self.world = world;
    }

    /// Files are held over her.
    pub fn offer(&mut self, offered: bool) {
        if offered {
            self.idle = 0.0;
        }
        self.offered = offered;
    }

    /// She eats what she is given (a drawing of it: the files are the
    /// shell's to keep).
    pub fn eat(&mut self, folder: bool) {
        self.offered = false;
        if self.meal.is_some() {
            return;
        }
        self.meal = Some(Meal { t: 0.0, folder });
        if self.pose == Pose::Eating {
            self.since = self.clock;
        }
        (self.petted, self.petted_for, self.idle) = (0.0, 0.0, 0.0);
        self.whim = None;
    }

    /// Where the pointer is, in her own units, if she can see it: she only
    /// looks.
    pub fn glance(&mut self, at: Option<[f64; 2]>) {
        let before = self.pointer;
        self.pointer = at;
        let moved = match (before, at) {
            (Some(b), Some(p)) => (p[0] - b[0]).hypot(p[1] - b[1]) > 4.0,
            (None, None) => false,
            _ => true,
        };
        if moved {
            self.stirred = self.clock;
        }
    }

    /// The same, with nothing between the pointer and her: it may pet her.
    pub fn look_at(&mut self, at: Option<[f64; 2]>) {
        let before = self.pointer;
        self.glance(at);
        let Some(p) = at else { return };
        if self.grab.is_some() || self.meal.is_some() {
            return;
        }
        let moved = before.map_or(0.0, |b| (p[0] - b[0]).hypot(p[1] - b[1]));
        if moved > 0.5 && self.spot(p).is_some() {
            self.idle = 0.0;
            if self.spot(p) == Some(Spot::Head) {
                let much = moved.min(50.0);
                self.petted = (self.petted + much * 0.006).min(1.0);
                self.petted_for += much * 0.0022;
            }
        }
    }

    /// How far down the middle of her head is.
    #[must_use]
    pub fn head(&self) -> f64 {
        let look = self.pose.look();
        let lying = look.lying != crate::rig::Lying::No;
        let down = match (lying, look.peek != 0.0) {
            (true, _) => 262.0,
            (_, true) => 0.0,
            _ => drop_of(&self.v),
        };
        260.0 + down + look.peek + self.v[K::Hy] - self.v[K::Jump]
    }

    /// The height of her own ground: where her feet are, or the edge she
    /// hides behind.
    #[must_use]
    pub fn ground(&self) -> f64 {
        if self.pose.look().peek == 0.0 {
            690.0
        } else {
            660.0
        }
    }

    /// The part of her at a point.
    #[must_use]
    pub fn spot(&self, [x, y]: [f64; 2]) -> Option<Spot> {
        let x = x - self.v[K::Px];
        let look = self.pose.look();
        let lying = look.lying != crate::rig::Lying::No;
        let down = if lying || look.peek != 0.0 {
            0.0
        } else {
            drop_of(&self.v)
        };
        if ((x - 330.0) / 185.0).hypot((y - self.head()) / 170.0) < 1.0 {
            return Some(Spot::Head);
        }
        if look.peek != 0.0 {
            return None;
        }
        let along = if self.v[K::Tail] < 0.0 { 660.0 - x } else { x };
        if along > 425.0 && along < 630.0 && y > 320.0 + down && y < 560.0 + down {
            return Some(Spot::Tail);
        }
        ((x - 330.0).abs() < 95.0 && y > 400.0 && y < 690.0).then_some(Spot::Body)
    }

    /// Clicked at a point.
    pub fn touch(&mut self, at: [f64; 2]) {
        self.idle = 0.0;
        match self.spot(at) {
            Some(Spot::Head) => self.play(Pose::Curious, 1.8),
            Some(Spot::Tail) => self.play(Pose::Scared, 1.6),
            Some(Spot::Body) => self.play(Pose::Jumping, 1.4),
            None => {}
        }
    }

    /// Taken along: how far she has just been carried.
    pub fn carry(&mut self, dx: f64, dy: f64) {
        let grab = self.grab.get_or_insert(Grab {
            moved: true,
            dx: 0.0,
            dy: 0.0,
        });
        grab.dx += dx;
        grab.dy += dy;
        self.idle = 0.0;
        self.whim = None;
    }

    pub fn put_down(&mut self) {
        if self.grab.take().is_some() {
            self.play(Pose::Surprised, 1.0);
            self.speed[K::Squash] += 1.4;
        }
    }

    /// Going somewhere, or `None`: standing.
    pub fn go(&mut self, gait: Option<Gait>) {
        if gait.is_some() {
            self.idle = 0.0;
            self.whim = None;
        }
        self.gait = gait;
    }

    /// Off the ground (`Some(true)`: going up), or `None`: standing.
    pub fn fly(&mut self, up: Option<bool>) {
        if up.is_some() {
            self.idle = 0.0;
        }
        self.air = up;
    }

    /// Her feet reach the ground, `hard` from 0 to 1.
    pub fn land(&mut self, hard: f64) {
        self.air = None;
        self.speed[K::Squash] += 0.8 + hard * 2.4;
        if hard > 0.75 {
            self.play(Pose::Surprised, 1.1);
        }
    }

    /// Gathers herself before a jump.
    pub fn crouch(&mut self) {
        self.speed[K::Squash] += 2.2;
    }

    /// Whether nothing keeps her from going somewhere: nobody is with her
    /// and she is not in the middle of anything.
    #[must_use]
    pub fn free(&self) -> bool {
        self.meal.is_none()
            && self.grab.is_none()
            && !self.offered
            && self.fixed.is_none()
            && self.petted <= 0.0
            && !self.whim.is_some_and(|(_, until)| self.clock < until)
    }

    fn wanted(&self) -> Pose {
        if let Some(meal) = &self.meal {
            return if meal.t < BITTEN {
                Pose::Eating
            } else if meal.t < CHEWED {
                Pose::Chewing
            } else {
                Pose::Done
            };
        }
        if self.grab.as_ref().is_some_and(|g| g.moved) {
            return Pose::Held;
        }
        if let Some(up) = self.air {
            return if up { Pose::Leaping } else { Pose::Falling };
        }
        if self.offered {
            return Pose::Receiving;
        }
        if let Some(gait) = self.gait {
            return gait.pose;
        }
        if let Some((pose, until)) = self.whim
            && self.clock < until
        {
            return pose;
        }
        if let Some(pose) = self.fixed {
            return pose;
        }
        if self.petted_for > 9.0 {
            return Pose::Annoyed;
        }
        if self.petted > 0.15 {
            return Pose::Petted;
        }
        if self.world.music {
            return [
                Pose::Listening,
                Pose::Dancing,
                Pose::Enjoying,
                Pose::Singing,
            ][self.dance];
        }
        // At night she is sleepier.
        let idle = self.idle * if self.world.night { 2.0 } else { 1.0 };
        if idle > SLEEPS {
            if self.world.night || self.world.cold {
                Pose::AsleepInBlanket
            } else {
                Pose::Sleeping
            }
        } else if idle > LIES {
            Pose::Lying
        } else if idle > SITS {
            Pose::Sitting
        } else {
            Pose::Normal
        }
    }

    /// Now and then, with nothing else to do, she thinks of something.
    fn whims(&mut self) {
        if self.fixed.is_some() || self.still || self.clock < self.whim_at {
            return;
        }
        let free = self.pose == Pose::Normal || self.pose == Pose::Sitting;
        if self.next.is_some() || !free || self.whim.is_some_and(|(_, t)| self.clock < t) {
            self.whim_at = self.clock + 3.0;
            return;
        }
        let (pose, seconds) = self.pick_whim();
        self.whim = Some((pose, self.clock + seconds));
        self.whim_at = self.clock + seconds + 14.0 + self.chance() * 22.0;
    }

    fn pick_whim(&mut self) -> (Pose, f64) {
        // What goes on around her comes first, half of the time.
        let about: Vec<(Pose, f64)> = [
            (self.world.weak, Pose::Ill, 6.0),
            (self.world.raining, Pose::InRain, 7.0),
            (self.world.cold, Pose::InBlanket, 7.0),
        ]
        .into_iter()
        .filter(|(so, ..)| *so)
        .map(|(_, pose, seconds)| (pose, seconds))
        .collect();
        if !about.is_empty() && self.chance() < 0.5 {
            let i = (self.chance() * about.len() as f64) as usize;
            return about[i.min(about.len() - 1)];
        }
        let all: u32 = WHIMS.iter().map(|w| w.2).sum();
        let mut at = (self.chance() * f64::from(all)) as u32;
        for &(pose, seconds, weight) in WHIMS {
            if at < weight {
                return (pose, seconds);
            }
            at -= weight;
        }
        (Pose::Looking, 6.0)
    }

    /// `seconds` go by, in steps short enough for the springs.
    pub fn pass(&mut self, seconds: f64) {
        const STEP: f64 = 1.0 / 120.0;
        let mut left = seconds.clamp(0.0, 0.25);
        while left > 0.0 {
            self.step(left.min(STEP));
            left -= STEP;
        }
        self.whims();
    }

    fn change(&mut self, to: Pose) {
        let (now, then) = (self.pose.look(), to.look());
        let far = self.pose.kind() != to.kind();
        let prop = now.prop != then.prop;
        self.pose = to;
        self.next = None;
        self.since = self.clock;
        self.speed[K::Squash] += if far { -1.7 } else { 0.35 };
        if prop {
            self.v[K::Pop] = 0.2;
            self.speed[K::Pop] = 0.0;
        }
        if self.eyes != then.eyes || self.mouth != then.mouth {
            self.face_at = Some(self.clock + 0.075);
        }
    }

    /// One short step of time.
    pub fn step(&mut self, dt: f64) {
        self.clock += dt;
        self.wag += dt * (1.5 + self.v[K::Wag] * 1.5);
        self.idle += dt;
        self.petted = (self.petted - dt * 0.6).max(0.0);
        if self.petted <= 0.0 {
            self.petted_for = (self.petted_for - dt * 2.0).max(0.0);
        }
        if self.world.music && self.clock > self.dance_at {
            self.dance = (self.dance + 1) % 4;
            self.dance_at = self.clock + 16.0 * PI / BEAT;
        }
        if let Some(meal) = &mut self.meal {
            meal.t += dt;
            if meal.t > EATEN {
                self.meal = None;
            }
        }
        // Having hidden, she comes up again.
        if let Some((Pose::Leaving, until)) = self.whim
            && self.clock >= until
        {
            self.whim = Some((Pose::Appearing, self.clock + 3.5));
        }
        let wanted = self.wanted();
        if wanted != self.next.map_or(self.pose, |(pose, _)| pose) {
            let far = wanted.kind() != self.pose.kind();
            let wait = if far { 0.13 } else { 0.02 };
            self.next = Some((wanted, self.clock + wait));
        }
        if let Some((pose, at)) = self.next
            && self.clock >= at
        {
            self.change(pose);
        }
        if self.face_at.is_some_and(|at| self.clock >= at) {
            let look = self.pose.look();
            (self.eyes, self.mouth) = (look.eyes, look.mouth);
            self.face_at = None;
            if self.eyes == "open" {
                self.v[K::Lid] = 0.95;
            }
            self.v[K::MouthPop] = 0.35;
            self.speed[K::MouthPop] = 0.0;
        }
        let to = self.target(dt);
        for (i, k) in ALL.iter().enumerate() {
            let (stiff, damp) = SPRINGS[i];
            self.speed[*k] += ((to[*k] - self.v[*k]) * stiff - self.speed[*k] * damp) * dt;
            // Numbers too small to matter are slow to work with.
            if self.speed[*k].abs() < 1e-9 {
                self.speed[*k] = 0.0;
            }
            self.v[*k] += self.speed[*k] * dt;
        }
    }

    /// Where every part should be now.
    fn target(&mut self, dt: f64) -> Values {
        let pose = self.pose;
        let look = pose.look();
        let mut to = pose.numbers();
        if !self.still {
            pose.animate(self.clock - self.since, &mut to);
        }
        if let Some(gait) = self.gait.filter(|gait| gait.pose == pose) {
            crate::poses::stride(pose, gait.phase, gait.dir, &mut to);
        }
        let hides = look.peek != 0.0;
        let lies = look.lying != crate::rig::Lying::No;
        if !hides && !self.still {
            to[K::Squash] += (self.clock * 2.3).sin() * 0.008;
        }
        if let Some([x, y]) = self.pointer
            && look.eyes == "open"
            && !pose.moves()
        {
            let x = x - self.v[K::Px];
            to[K::LookX] = ((x - 330.0) / 260.0).clamp(-1.0, 1.0);
            to[K::LookY] = ((y - 330.0) / 260.0).clamp(-1.0, 1.0);
            to[K::Tilt] += to[K::LookX] * 2.5;
        }
        if let Some(grab) = &mut self.grab {
            // She swings as she is carried, and hangs still when it stops.
            to[K::Lean] += (grab.dx / 60.0).clamp(-0.22, 0.22);
            to[K::Jump] = (46.0 - grab.dy * 0.6).clamp(30.0, 70.0);
            let fade = (-dt * 6.0).exp();
            grab.dx *= fade;
            grab.dy *= fade;
        }
        if self.petted_for > 5.0 && pose == Pose::Petted {
            to[K::Blush] = 1.3;
        }
        // The head follows the eyes, and the body the head.
        if to[K::Gx] == 0.0 {
            to[K::Gx] = (to[K::LookX] * 0.9).clamp(-1.0, 1.0);
        }
        if to[K::Gy] == 0.0 {
            to[K::Gy] = (to[K::LookY] * 0.8).clamp(-1.0, 1.0);
        }
        if to[K::Gb] == 0.0 {
            to[K::Gb] = to[K::Gx] * 0.6;
        }
        self.blink -= dt;
        if self.blink < 0.0 {
            self.blink = 1.8 + self.chance() * 3.6;
        }
        if self.blink > 0.0 && self.blink < 0.12 {
            to[K::Lid] = 1.0;
        }
        to[K::Sway] -=
            ((self.speed[K::Hx] + self.speed[K::Lean] * 250.0 + self.speed[K::Tilt] * 3.0) / 420.0)
                .clamp(-1.0, 1.0);
        if !lies && !hides && !self.still {
            // Her weight goes from one foot to the other.
            let e = self.clock * 0.85;
            to[K::HipX] += e.sin() * 3.2;
            to[K::HipR] -= e.sin() * 0.018;
            to[K::ChestX] -= (e - 0.8).sin() * 2.2;
            to[K::ChestR] += (e - 0.8).sin() * 0.014;
        }
        for i in 0..2 {
            self.elbows.since[i] += dt;
            if let (Some(side), Some(wanted)) = (&mut self.elbows.side[i], self.elbows.wanted[i]) {
                *side += (wanted - *side) * (dt * 13.0).min(1.0);
            }
        }
        if self.next.is_some() {
            to[K::Squash] = 0.17;
        }
        if self.face_at.is_some() {
            to[K::Lid] = 1.0;
        }
        to[K::Breath] = if self.still {
            0.0
        } else {
            (self.clock * 2.3).sin()
        };
        to[K::Sway2] = self.v[K::Sway] * 1.15;
        to
    }

    /// How often she needs drawing now.
    #[must_use]
    pub fn pace(&self) -> Pace {
        // A pose takes about a second to settle, and so does a look aside.
        let busy = self.next.is_some()
            || self.face_at.is_some()
            || self.grab.is_some()
            || self.gait.is_some()
            || self.air.is_some()
            || self.petted > 0.0
            || self.clock - self.since < 1.2;
        // With her eyes closed, the pointer's moves are nothing to her.
        let watches = self.clock - self.stirred < 0.8 && self.eyes == "open";
        match self.pose {
            _ if busy => Pace::Lively,
            Pose::Sleeping | Pose::AsleepInBlanket if watches => Pace::Calm,
            Pose::Sleeping | Pose::AsleepInBlanket => Pace::Drowsy,
            Pose::Normal | Pose::Sitting | Pose::Lying | Pose::Sad | Pose::Thinking => Pace::Calm,
            _ => Pace::Lively,
        }
    }

    /// How she looks now.
    #[must_use]
    pub fn look(&self, outfit: Outfit, hair: Option<&'static str>) -> Look {
        let mut look = self.pose.look();
        (look.eyes, look.mouth) = (self.eyes, self.mouth);
        if self.face_at.is_none() {
            let t = if self.still {
                0.0
            } else {
                self.clock - self.since
            };
            self.pose.act(t, &mut look);
        }
        if self.pose == Pose::Eating && self.meal.as_ref().is_some_and(|m| m.folder) {
            look.folder = true;
            look.prop = look.prop.map(|_| "carpeta");
        }
        if self.pose == Pose::Receiving && self.offered {
            // The files are the pointer's still.
            look.prop = None;
        }
        (look.outfit, look.hair) = (outfit, hair);
        look.sticker = false;
        look.aloft = self.grab.is_some() || self.air.is_some();
        look
    }

    /// Her triangles now.
    pub fn frame(&mut self, look: &Look) -> Frame {
        let mut frame = Frame::default();
        character(
            &mut frame,
            &self.v,
            look,
            self.hands_speed(),
            Some(&mut self.elbows),
            self.wag,
            self.clock,
        );
        signs(&mut frame, &self.v, look, self.clock);
        frame
    }

    /// One picture of a pose, `t` seconds into it, as if she had always been
    /// there.
    #[must_use]
    pub fn portrait(pose: Pose, t: f64, change: impl FnOnce(&mut Look)) -> Frame {
        let mut v = pose.numbers();
        pose.animate(t, &mut v);
        let mut look = pose.look();
        pose.act(t, &mut look);
        change(&mut look);
        let mut frame = Frame::default();
        let wag = t * (1.5 + v[K::Wag] * 1.5);
        character(&mut frame, &v, &look, [[0.0; 2]; 2], None, wag, t);
        signs(&mut frame, &v, &look, t);
        frame
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wait(mascot: &mut Mascot, seconds: f64) {
        for i in 0..(seconds * 30.0).ceil() as u32 {
            mascot.pass(1.0 / 30.0);
            if i % 30 == 0 {
                let look = mascot.look(Outfit::Shirt, None);
                mascot.frame(&look);
            }
        }
    }

    #[test]
    fn every_pose_draws_whole_and_in_place() {
        for &pose in Pose::ALL {
            for i in 0..10 {
                for outfit in [Outfit::Shirt, Outfit::Jacket] {
                    let frame = Mascot::portrait(pose, f64::from(i) * 0.83, |l| l.outfit = outfit);
                    assert!(frame.calls.len() > 5, "{pose:?}");
                    let fine = |v: &crate::mesh::Vertex| {
                        v.at.iter()
                            .chain(&v.uv)
                            .chain(&v.mask)
                            .all(|n| n.is_finite())
                            && v.at[1].abs() < 2000.0
                    };
                    assert!(frame.vertices.iter().all(fine), "{pose:?}");
                }
            }
        }
    }

    #[test]
    fn she_eats_and_goes_back_to_what_she_did() {
        let mut m = Mascot::new(7);
        wait(&mut m, 1.0);
        m.eat(true);
        wait(&mut m, 1.0);
        assert_eq!(m.pose(), Pose::Eating);
        assert_eq!(m.look(Outfit::Shirt, None).prop, Some("carpeta"));
        wait(&mut m, 3.0);
        assert_eq!(m.pose(), Pose::Chewing);
        wait(&mut m, 4.0);
        assert_eq!(m.pose(), Pose::Normal);
    }

    #[test]
    fn left_alone_she_falls_asleep_and_wakes_when_touched() {
        let mut m = Mascot::new(3);
        wait(&mut m, 270.0);
        assert_eq!(m.pose(), Pose::Sleeping);
        assert_eq!(m.pace(), Pace::Drowsy);
        m.touch([330.0, 560.0]);
        wait(&mut m, 0.5);
        assert_eq!(m.pose(), Pose::Curious);
        wait(&mut m, 3.0);
        // Up again, and maybe with an idea of her own.
        assert_ne!(m.pose(), Pose::Curious);
        assert_ne!(m.pose().kind(), Pose::Sleeping.kind());
    }

    #[test]
    fn a_pointer_that_only_passes_by_does_not_pet_her() {
        let mut m = Mascot::new(5);
        // Without ideas of her own.
        m.keep(Some(Pose::Normal));
        for i in 0..200 {
            m.glance(Some([270.0 + f64::from(i % 20) * 6.0, 230.0]));
            wait(&mut m, 0.04);
            assert_ne!(m.pose(), Pose::Petted);
        }
        // She only looks.
        m.glance(Some([520.0, 230.0]));
        wait(&mut m, 1.0);
        assert!(m.values()[K::LookX] > 0.3);
        // Gone, she looks ahead again and calms down.
        m.glance(None);
        wait(&mut m, 1.0);
        assert!(m.values()[K::LookX].abs() < 0.2);
    }

    #[test]
    fn petting_pleases_her_until_it_is_too_much() {
        let mut m = Mascot::new(5);
        let mut seen = Vec::new();
        for i in 0..900 {
            let x = 330.0 + f64::from(i % 20) * 6.0 - 60.0;
            m.look_at(Some([x, 230.0]));
            wait(&mut m, 0.04);
            seen.push(m.pose());
        }
        let at = |pose| seen.iter().position(|p| *p == pose);
        assert!(at(Pose::Petted).is_some());
        assert!(at(Pose::Annoyed) > at(Pose::Petted));
    }

    #[test]
    fn music_makes_her_dance_and_nothing_flies_off() {
        let mut m = Mascot::new(11);
        m.world(World {
            music: true,
            ..World::default()
        });
        let mut poses = Vec::new();
        for _ in 0..45 {
            wait(&mut m, 1.0);
            if poses.last() != Some(&m.pose()) {
                poses.push(m.pose());
            }
            assert!(ALL.iter().all(|k| m.values()[*k].abs() < 1500.0));
        }
        for pose in [
            Pose::Listening,
            Pose::Dancing,
            Pose::Enjoying,
            Pose::Singing,
        ] {
            assert!(poses.contains(&pose), "{pose:?} in {poses:?}");
        }
    }
}
