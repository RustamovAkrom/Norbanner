//! Where she is on the screen and where she goes: gravity, the windows she
//! stands on, what she takes it into her head to do. No Windows here: it is
//! told where the ground is, and says where her feet are.
//!
//! Everything is in pixels of the whole desktop, down is more; `unit` is how
//! many of them one of her own units takes.

use crate::{
    life::{Gait, Mascot},
    poses::{Pose, stride_length},
};

/// How much she gets up to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mood {
    /// Mostly sits and naps.
    Calm,
    /// Walks, climbs on windows, comes to the pointer.
    #[default]
    Playful,
    /// And now and then runs off with the pointer.
    Naughty,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Area {
    pub left: f64,
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
}

impl Area {
    fn holds(&self, [x, y]: [f64; 2]) -> bool {
        x >= self.left && x < self.right && y > self.top && y <= self.bottom
    }
}

/// A window's upper edge, the part of it that shows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ledge {
    pub id: isize,
    pub left: f64,
    pub right: f64,
    pub y: f64,
}

/// What is around her.
#[derive(Clone, Debug, Default)]
pub struct Place {
    /// Each screen without its bars: its lower edge is the floor.
    pub areas: Vec<Area>,
    pub ledges: Vec<Ledge>,
    pub pointer: Option<[f64; 2]>,
    /// Nobody uses the computer.
    pub away: bool,
    /// The pointer may be taken: nobody types, plays or holds a button.
    pub may_take: bool,
    pub mood: Mood,
    pub unit: f64,
}

/// Worth a word from her.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Happening {
    /// Up on a window.
    Climbed,
    /// What she stood on went away.
    LostGround,
    /// Fell from high.
    Thud,
    Bumped,
    CameToPointer,
    TookPointer,
    LetPointerGo,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum On {
    Air,
    Floor,
    Ledge(isize),
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Doing {
    Standing {
        until: f64,
    },
    Going {
        x: f64,
        pose: Pose,
        then: Then,
    },
    /// Gathers herself, then leaves the ground at this speed.
    Crouching {
        until: f64,
        speed: [f64; 2],
    },
    Flying,
    Following {
        until: f64,
    },
    /// After the pointer, to take it.
    Hunting {
        until: f64,
    },
    /// With the pointer in her hand.
    Taking {
        until: f64,
        dir: f64,
    },
    Napping {
        until: f64,
    },
}

/// What she does where she was going.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Then {
    Nothing,
    Sit,
    Jump { to: [f64; 2] },
}

/// Her speeds, in her own units a second.
const WALKS: f64 = 135.0;
const RUNS: f64 = 340.0;
const CARRIES: f64 = 260.0;
const GRAVITY: f64 = 2500.0;
/// Faster than this she would go through windows.
const FASTEST: f64 = 4200.0;
/// Half of what she takes on the ground.
const HALF: f64 = 95.0;
/// From her feet to the top of her head.
pub const TALL: f64 = 640.0;
/// How high she jumps.
const JUMPS: f64 = 1900.0;
/// Where her raised hand is, from her feet.
const HAND: [f64; 2] = [168.0, -352.0];
/// The longest she keeps the pointer, in seconds.
pub const KEEPS: f64 = 1.7;
/// How hard the pointer is pulled, in pixels, until she lets go.
const PULLED: f64 = 70.0;

pub struct Roamer {
    /// Where her feet are.
    pub at: [f64; 2],
    speed: [f64; 2],
    on: On,
    /// Where the ledge she stands on was.
    ledge: Option<Ledge>,
    doing: Doing,
    dir: f64,
    phase: f64,
    clock: f64,
    seed: u64,
    held: bool,
    /// When she may take the pointer again.
    takes_at: f64,
    /// How much the pointer has been pulled from her.
    pulled: f64,
    /// Where she put the pointer.
    put: Option<[f64; 2]>,
    pub happened: Vec<Happening>,
}

impl Roamer {
    /// She starts in the air, at `at`.
    #[must_use]
    pub fn new(at: [f64; 2], seed: u64) -> Self {
        Self {
            at,
            speed: [0.0; 2],
            on: On::Air,
            ledge: None,
            doing: Doing::Flying,
            dir: 1.0,
            phase: 0.0,
            clock: 0.0,
            seed: seed | 1,
            held: false,
            takes_at: 90.0,
            pulled: 0.0,
            put: None,
            happened: Vec::new(),
        }
    }

    fn chance(&mut self) -> f64 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 7;
        self.seed ^= self.seed << 17;
        (self.seed >> 11) as f64 / (1u64 << 53) as f64
    }

    fn between(&mut self, a: f64, b: f64) -> f64 {
        a + (b - a) * self.chance()
    }

    #[must_use]
    pub fn on_ground(&self) -> bool {
        self.on != On::Air && !self.held
    }

    /// The window she stands on.
    #[must_use]
    pub fn window(&self) -> Option<isize> {
        match self.on {
            On::Ledge(id) => Some(id),
            _ => None,
        }
    }

    /// Whether she is on her way somewhere, or in the air.
    #[must_use]
    pub fn moving(&self) -> bool {
        self.held || !matches!(self.doing, Doing::Standing { .. } | Doing::Napping { .. })
    }

    /// Whether where the pointer is matters to what she does.
    #[must_use]
    pub fn after_pointer(&self) -> bool {
        matches!(
            self.doing,
            Doing::Following { .. } | Doing::Hunting { .. } | Doing::Taking { .. }
        )
    }

    /// Where the pointer goes while she has it.
    #[must_use]
    pub fn takes(&self) -> Option<[f64; 2]> {
        self.put
    }

    /// Taken by the pointer.
    pub fn hold(&mut self) {
        self.held = true;
        self.on = On::Air;
        self.ledge = None;
        self.speed = [0.0; 2];
        self.put = None;
        self.doing = Doing::Flying;
    }

    /// Let go of, at `speed` pixels a second.
    pub fn let_go(&mut self, speed: [f64; 2], unit: f64) {
        self.held = false;
        let most = FASTEST * unit;
        self.speed = speed.map(|v| v.clamp(-most, most));
        self.doing = Doing::Flying;
    }

    /// Asked to come where the pointer is.
    pub fn come(&mut self) {
        if self.on_ground() {
            self.doing = Doing::Following {
                until: self.clock + 9.0,
            };
        }
    }

    /// Asked to go for a walk.
    pub fn stroll(&mut self, place: &Place) {
        if self.on_ground() {
            self.wander(place, Pose::Strolling);
        }
    }

    /// She stays where she is for a while: she is busy.
    pub fn stay(&mut self, seconds: f64) {
        if self.on_ground() {
            self.put = None;
            self.doing = Doing::Standing {
                until: self.clock + seconds,
            };
        }
    }

    /// Her screen: the one her feet are on, or the nearest.
    #[must_use]
    pub fn area(&self, place: &Place) -> Option<Area> {
        area_at(&place.areas, self.at)
    }

    /// `dt` seconds go by.
    pub fn pass(&mut self, dt: f64, place: &Place, her: &mut Mascot) {
        let dt = dt.clamp(0.0, 0.1);
        self.clock += dt;
        if self.held {
            her.go(None);
            her.fly(None);
            return;
        }
        let Some(area) = self.area(place) else { return };
        if self.on != On::Air && !self.keep_ground(place, area) {
            self.happened.push(Happening::LostGround);
            self.fall(her);
        }
        if self.on == On::Air {
            self.fly(dt, place, her);
            return;
        }
        if place.away && self.moving() && !matches!(self.doing, Doing::Crouching { .. }) {
            self.stand(her, 1.0);
        }
        self.act(dt, place, area, her);
    }

    /// Whether what she stands on is still under her; she goes along with it.
    fn keep_ground(&mut self, place: &Place, area: Area) -> bool {
        match self.on {
            On::Air => false,
            On::Floor => {
                // The bar came or went, or the screen changed.
                let gap = area.bottom - self.at[1];
                if gap > 60.0 {
                    return false;
                }
                self.at[1] = area.bottom;
                true
            }
            On::Ledge(id) => {
                let Some(before) = self.ledge else {
                    return false;
                };
                let same = place.ledges.iter().filter(|l| l.id == id);
                // The window may show in parts: the one under her now.
                let next = same
                    .map(|l| {
                        let from = if (l.left - before.left).abs() <= (l.right - before.right).abs()
                        {
                            l.left - before.left
                        } else {
                            l.right - before.right
                        };
                        (l, from)
                    })
                    .filter(|(l, from)| {
                        let x = self.at[0] + from;
                        x >= l.left - 1.0 && x <= l.right + 1.0
                    })
                    .min_by(|a, b| a.1.abs().total_cmp(&b.1.abs()));
                let Some((ledge, moved)) = next else {
                    return false;
                };
                let ledge = *ledge;
                if !stands(ledge, area, place.unit) {
                    return false;
                }
                self.at = [self.at[0] + moved, ledge.y];
                if let Doing::Going { x, .. } = &mut self.doing {
                    *x += moved;
                }
                self.ledge = Some(ledge);
                true
            }
        }
    }

    fn fall(&mut self, her: &mut Mascot) {
        self.on = On::Air;
        self.ledge = None;
        self.put = None;
        self.doing = Doing::Flying;
        her.go(None);
    }

    fn stand(&mut self, her: &mut Mascot, seconds: f64) {
        her.go(None);
        self.put = None;
        self.doing = Doing::Standing {
            until: self.clock + seconds,
        };
    }

    fn fly(&mut self, dt: f64, place: &Place, her: &mut Mascot) {
        let unit = place.unit;
        let from = self.at;
        self.speed[1] = (self.speed[1] + GRAVITY * unit * dt).min(FASTEST * unit);
        self.at[0] += self.speed[0] * dt;
        self.at[1] += self.speed[1] * dt;
        let Some(area) = area_at(&place.areas, from) else {
            return;
        };
        self.walls(place, area, HALF * unit * 0.6);
        // A throw may not take her out of sight for long.
        let above = area.top - TALL * unit * 1.5;
        if self.at[1] < above {
            self.at[1] = above;
            self.speed[1] = self.speed[1].max(0.0);
        }
        if self.speed[1] >= 0.0 {
            let under = |y: f64| from[1] <= y + 0.5 && self.at[1] >= y;
            let ledge = place
                .ledges
                .iter()
                .filter(|l| under(l.y) && self.at[0] >= l.left && self.at[0] <= l.right)
                .filter(|l| stands(**l, area, unit))
                .min_by(|a, b| a.y.total_cmp(&b.y))
                .copied();
            let floor = area_at(&place.areas, self.at).map_or(area.bottom, |a| a.bottom);
            let ground = match ledge {
                Some(l) if l.y <= floor => Some((On::Ledge(l.id), l.y)),
                _ if self.at[1] >= floor => Some((On::Floor, floor)),
                _ => None,
            };
            if let Some((on, y)) = ground {
                let hard = (self.speed[1] / (FASTEST * unit)).clamp(0.0, 1.0);
                self.at[1] = y;
                self.on = on;
                self.ledge = ledge.filter(|_| on != On::Floor);
                self.speed = [0.0; 2];
                her.fly(None);
                her.land(hard);
                if hard > 0.75 {
                    self.happened.push(Happening::Thud);
                } else if self.window().is_some() {
                    self.happened.push(Happening::Climbed);
                }
                let rest = self.between(1.2, 3.5);
                self.stand(her, rest);
                return;
            }
        }
        her.go(None);
        her.fly(Some(self.speed[1] < 0.0));
    }

    /// Keeps her in the screens, bouncing off where they end.
    fn walls(&mut self, place: &Place, area: Area, half: f64) {
        let beyond = |x: f64| {
            let at = [x, self.at[1].min(area.bottom) - 1.0];
            let inside = at[1].max(area.top + 1.0);
            place.areas.iter().any(|a| a.holds([x, inside]))
        };
        let [x, _] = self.at;
        if x - half < area.left && !beyond(x - half) {
            self.at[0] = area.left + half;
            self.bounce(1.0);
        } else if x + half > area.right && !beyond(x + half) {
            self.at[0] = area.right - half;
            self.bounce(-1.0);
        }
    }

    fn bounce(&mut self, way: f64) {
        if self.speed[0] * way < 0.0 {
            if self.speed[0].abs() > 900.0 {
                self.happened.push(Happening::Bumped);
            }
            self.speed[0] *= -0.45;
        }
    }

    /// What she does with her feet on the ground.
    fn act(&mut self, dt: f64, place: &Place, area: Area, her: &mut Mascot) {
        let unit = place.unit;
        match self.doing {
            Doing::Standing { until } => {
                her.go(None);
                if !her.free() {
                    // A moment to herself once she is done.
                    self.doing = Doing::Standing {
                        until: until.max(self.clock + 1.5),
                    };
                } else if self.clock >= until && !place.away && !her.still {
                    self.decide(place, area, her);
                }
            }
            Doing::Napping { until } => {
                her.go(None);
                if !her.free() && her.pose() != Pose::Sleeping && her.pose() != Pose::Lying {
                    self.stand(her, 4.0);
                } else if self.clock >= until {
                    her.play(Pose::Stretching, 4.0);
                    self.stand(her, 5.0);
                }
            }
            Doing::Crouching { until, speed } => {
                her.go(None);
                if self.clock >= until {
                    self.speed = speed;
                    self.on = On::Air;
                    self.ledge = None;
                    self.doing = Doing::Flying;
                    her.fly(Some(true));
                }
            }
            Doing::Going { x, pose, then } => {
                if !her.free() {
                    self.stand(her, 2.0);
                } else if self.walk(x, pose, dt, place, area, her) {
                    self.arrive(then, place, her);
                }
            }
            Doing::Following { until } => {
                let Some(pointer) = place.pointer else {
                    self.stand(her, 2.0);
                    return;
                };
                let near = 150.0 * unit;
                if (pointer[0] - self.at[0]).abs() < near {
                    her.play(Pose::LookingUp, 3.0);
                    self.happened.push(Happening::CameToPointer);
                    self.stand(her, 3.5);
                } else if self.clock > until || !her.free() {
                    self.stand(her, 2.0);
                } else {
                    let far = (pointer[0] - self.at[0]).abs() > 900.0 * unit;
                    let pose = if far { Pose::Running } else { Pose::Strolling };
                    if self.walk(pointer[0], pose, dt, place, area, her) {
                        self.stand(her, 2.0);
                    }
                }
            }
            Doing::Hunting { until } => self.hunt(until, dt, place, area, her),
            Doing::Taking { until, dir } => self.take(until, dir, dt, place, area, her),
            Doing::Flying => self.stand(her, 1.0),
        }
    }

    /// Goes towards `x`; `true` once there, or when there is no more way.
    fn walk(
        &mut self,
        x: f64,
        pose: Pose,
        dt: f64,
        place: &Place,
        area: Area,
        her: &mut Mascot,
    ) -> bool {
        let unit = place.unit;
        let speed = match pose {
            Pose::Running => RUNS,
            Pose::Carrying => CARRIES,
            _ => WALKS,
        };
        let left = x - self.at[0];
        let go = (speed * unit * dt).min(left.abs());
        if left.abs() < 1.0 {
            return true;
        }
        self.dir = left.signum();
        let to = self.at[0] + go * self.dir;
        let edge = to + self.dir * HALF * unit * 0.5;
        let ends = match self.ledge {
            Some(ledge) => edge < ledge.left || edge > ledge.right,
            None => {
                let beyond = place
                    .areas
                    .iter()
                    .find(|a| a.holds([edge, area.bottom - 1.0]) && **a != area);
                // The next screen, when its floor is about as high.
                (edge < area.left || edge > area.right)
                    && !beyond.is_some_and(|a| (a.bottom - area.bottom).abs() < 60.0)
            }
        };
        if ends {
            return true;
        }
        self.at[0] = to;
        self.phase += go / unit / stride_length(pose) * std::f64::consts::TAU;
        her.go(Some(Gait {
            pose,
            dir: self.dir,
            phase: self.phase,
        }));
        false
    }

    fn arrive(&mut self, then: Then, place: &Place, her: &mut Mascot) {
        match then {
            Then::Nothing => {
                let rest = self.rest(place.mood);
                self.stand(her, rest);
            }
            Then::Sit => {
                let long = self.between(15.0, 45.0);
                her.play(Pose::Sitting, long);
                self.stand(her, long);
            }
            Then::Jump { to } => match leap(self.at, to, place.unit) {
                Some(speed) => {
                    her.go(None);
                    her.crouch();
                    self.doing = Doing::Crouching {
                        until: self.clock + 0.22,
                        speed,
                    };
                }
                None => self.stand(her, 1.0),
            },
        }
    }

    /// How long until she thinks of something else.
    fn rest(&mut self, mood: Mood) -> f64 {
        let (a, b) = match mood {
            Mood::Calm => (25.0, 70.0),
            Mood::Playful => (5.0, 18.0),
            Mood::Naughty => (3.0, 11.0),
        };
        self.between(a, b)
    }

    fn wander(&mut self, place: &Place, pose: Pose) {
        let far = self.between(500.0, 2600.0) * place.unit;
        let way = if self.chance() < 0.7 {
            self.dir
        } else {
            -self.dir
        };
        let mut x = self.at[0] + far * way;
        let (left, right) = match (self.ledge, self.area(place)) {
            (Some(l), _) => (l.left, l.right),
            (None, Some(a)) => (a.left, a.right),
            _ => return,
        };
        // From the wall, the other way.
        let room = HALF * place.unit;
        let near = |edge: f64| (self.at[0] - edge).abs() < 3.0 * room;
        if (way < 0.0 && near(left)) || (way > 0.0 && near(right)) {
            x = self.at[0] - far * way;
        }
        if self.ledge.is_some() {
            x = x.clamp(left + room, (right - room).max(left + room));
        }
        let then = if self.chance() < 0.3 {
            Then::Sit
        } else {
            Then::Nothing
        };
        self.doing = Doing::Going { x, pose, then };
    }

    fn decide(&mut self, place: &Place, area: Area, her: &mut Mascot) {
        let naughty = place.mood == Mood::Naughty;
        if naughty && place.may_take && self.clock > self.takes_at && place.pointer.is_some() {
            self.takes_at = self.clock + self.between(150.0, 420.0);
            self.doing = Doing::Hunting {
                until: self.clock + 7.0,
            };
            return;
        }
        // Out of ten, by her mood: naps, sits, walks, runs, jumps up, and
        // comes to the pointer.
        let odds: [f64; 6] = match place.mood {
            Mood::Calm => [2.0, 5.0, 2.5, 0.0, 0.3, 0.2],
            Mood::Playful => [0.4, 1.8, 3.6, 0.9, 2.2, 1.1],
            Mood::Naughty => [0.2, 1.0, 3.0, 1.8, 2.6, 1.4],
        };
        let mut at = self.chance() * odds.iter().sum::<f64>();
        let mut pick = odds.len() - 1;
        for (i, odd) in odds.iter().enumerate() {
            if at < *odd {
                pick = i;
                break;
            }
            at -= odd;
        }
        match pick {
            0 => {
                let long = self.between(60.0, 180.0);
                her.play(Pose::Sleeping, long);
                self.doing = Doing::Napping {
                    until: self.clock + long,
                };
            }
            1 => self.arrive(Then::Sit, place, her),
            3 => self.wander(place, Pose::Running),
            4 => self.climb(place, area),
            5 if place.pointer.is_some_and(|p| area.holds(p)) => {
                self.doing = Doing::Following {
                    until: self.clock + 8.0,
                };
            }
            _ => self.wander(place, Pose::Strolling),
        }
    }

    /// Picks a window within reach and goes where she can jump to it from;
    /// from one, she may also jump down.
    fn climb(&mut self, place: &Place, area: Area) {
        let unit = place.unit;
        let room = HALF * unit;
        let mut all: Vec<[f64; 2]> = Vec::new();
        for ledge in &place.ledges {
            if self.window() == Some(ledge.id)
                || ledge.right - ledge.left < 3.0 * room
                || !stands(*ledge, area, unit)
                || !area.holds([(ledge.left + ledge.right) / 2.0, ledge.y])
            {
                continue;
            }
            let up = self.at[1] - ledge.y;
            if up > JUMPS * unit {
                continue;
            }
            let x = self.between(ledge.left + room, ledge.right - room);
            all.push([x, ledge.y]);
        }
        if self.window().is_some() {
            // Down to the floor, past the window's nearest side.
            let side = self.ledge.map_or(self.at[0], |l| {
                if self.at[0] - l.left < l.right - self.at[0] {
                    l.left - 2.0 * room
                } else {
                    l.right + 2.0 * room
                }
            });
            if side > area.left + room && side < area.right - room {
                all.push([side, area.bottom]);
            }
        }
        if all.is_empty() {
            self.wander(place, Pose::Strolling);
            return;
        }
        let i = (self.chance() * all.len() as f64) as usize;
        let to = all[i.min(all.len() - 1)];
        // Not from right below: a jump goes somewhere.
        let from =
            to[0] + self.between(250.0, 700.0) * unit * if self.at[0] < to[0] { -1.0 } else { 1.0 };
        let (left, right) = self
            .ledge
            .map_or((area.left, area.right), |l| (l.left, l.right));
        let x = from.clamp(left + room, (right - room).max(left + room));
        let far = (x - self.at[0]).abs() > 1100.0 * unit;
        let pose = if far { Pose::Running } else { Pose::Strolling };
        self.doing = Doing::Going {
            x,
            pose,
            then: Then::Jump { to },
        };
    }

    fn hand(&self, unit: f64) -> [f64; 2] {
        [self.at[0] + HAND[0] * unit, self.at[1] + HAND[1] * unit]
    }

    fn hunt(&mut self, until: f64, dt: f64, place: &Place, area: Area, her: &mut Mascot) {
        let unit = place.unit;
        let Some(pointer) = place.pointer.filter(|p| area.holds(*p)) else {
            self.stand(her, 2.0);
            return;
        };
        if self.clock > until || !place.may_take || !her.free() {
            self.stand(her, 2.0);
            return;
        }
        let hand = self.hand(unit);
        let (dx, dy) = (pointer[0] - hand[0], pointer[1] - hand[1]);
        if dx.abs() < 90.0 * unit && dy.abs() < 330.0 * unit {
            // Away from the nearest wall.
            let dir = if self.at[0] - area.left < area.right - self.at[0] {
                1.0
            } else {
                -1.0
            };
            self.pulled = 0.0;
            self.put = Some(pointer);
            self.happened.push(Happening::TookPointer);
            self.doing = Doing::Taking {
                until: self.clock + KEEPS,
                dir,
            };
            return;
        }
        // Out of reach above: she only looks at it.
        if dx.abs() < 90.0 * unit {
            her.play(Pose::LookingUp, 2.5);
            self.stand(her, 3.0);
            return;
        }
        let x = pointer[0] - HAND[0] * unit;
        if self.walk(x, Pose::Running, dt, place, area, her) {
            her.play(Pose::LookingUp, 2.5);
            self.stand(her, 3.0);
        }
    }

    fn take(&mut self, until: f64, dir: f64, dt: f64, place: &Place, area: Area, her: &mut Mascot) {
        // What the pointer moved since she put it there is a pull.
        if let (Some(put), Some(pointer)) = (self.put, place.pointer) {
            self.pulled += (pointer[0] - put[0]).hypot(pointer[1] - put[1]);
        }
        self.pulled *= (-dt * 2.0).exp();
        let over = self.clock > until
            || self.pulled > PULLED
            || !place.may_take
            || place.pointer.is_none()
            || !her.free();
        if over {
            self.happened.push(Happening::LetPointerGo);
            let pose = if self.pulled > PULLED {
                Pose::Surprised
            } else {
                Pose::Happy
            };
            her.play(pose, 2.5);
            self.stand(her, 3.0);
            return;
        }
        let ends = self.walk(
            self.at[0] + dir * 1000.0,
            Pose::Carrying,
            dt,
            place,
            area,
            her,
        );
        // It goes to her hand quickly, not at once.
        let hand = self.hand(place.unit);
        let put = self.put.unwrap_or(hand);
        let k = 1.0 - (-dt * 14.0).exp();
        self.put = Some([
            put[0] + (hand[0] - put[0]) * k,
            put[1] + (hand[1] - put[1]) * k,
        ]);
        if ends {
            self.doing = Doing::Taking { until, dir: -dir };
        }
    }
}

/// Whether she fits, standing on a window's edge.
fn stands(ledge: Ledge, area: Area, unit: f64) -> bool {
    ledge.y - TALL * unit * 0.8 > area.top && ledge.y < area.bottom - 40.0 * unit
}

/// A window, from the one in front to the one behind.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Window {
    pub id: isize,
    pub left: f64,
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
    /// She may stand on it; any other only hides what is behind.
    pub firm: bool,
}

/// The parts of the windows' upper edges that no other window hides.
#[must_use]
pub fn ledges(windows: &[Window]) -> Vec<Ledge> {
    let mut all = Vec::new();
    for (i, window) in windows.iter().enumerate().filter(|(_, w)| w.firm) {
        let mut parts = vec![(window.left, window.right)];
        for over in &windows[..i] {
            if window.top < over.top || window.top >= over.bottom {
                continue;
            }
            parts = parts
                .into_iter()
                .flat_map(|(l, r)| [(l, r.min(over.left)), (l.max(over.right), r)])
                .filter(|(l, r)| r - l > 1.0)
                .collect();
        }
        all.extend(parts.into_iter().map(|(left, right)| Ledge {
            id: window.id,
            left,
            right,
            y: window.top,
        }));
    }
    all
}

/// The screen of a point, or the nearest to it.
fn area_at(areas: &[Area], at: [f64; 2]) -> Option<Area> {
    let away = |a: &Area| {
        let dx = (a.left - at[0]).max(at[0] - a.right).max(0.0);
        // Above a screen is still that screen's.
        let dy = (a.top - at[1]).max(at[1] - a.bottom).max(0.0);
        dx.hypot(dy)
    };
    areas
        .iter()
        .min_by(|a, b| away(a).total_cmp(&away(b)))
        .copied()
}

/// How fast she has to leave the ground to land on `to`.
fn leap(from: [f64; 2], to: [f64; 2], unit: f64) -> Option<[f64; 2]> {
    let g = GRAVITY * unit;
    let up = from[1] - to[1];
    // A little over where she lands.
    let top = up.max(0.0) + 170.0 * unit;
    if top > (JUMPS + 200.0) * unit {
        return None;
    }
    let rise = (2.0 * top / g).sqrt();
    let drop = (2.0 * (top - up) / g).sqrt();
    let across = (to[0] - from[0]) / (rise + drop);
    (across.abs() < 2600.0 * unit).then_some([across, -(2.0 * g * top).sqrt()])
}

#[cfg(test)]
mod tests {
    use super::*;

    const UNIT: f64 = 0.35;

    fn screen(left: f64, bottom: f64) -> Area {
        Area {
            left,
            top: 0.0,
            right: left + 1920.0,
            bottom,
        }
    }

    fn place(mood: Mood) -> Place {
        Place {
            areas: vec![screen(0.0, 1040.0)],
            unit: UNIT,
            mood,
            ..Place::default()
        }
    }

    struct Test {
        roamer: Roamer,
        her: Mascot,
        place: Place,
    }

    impl Test {
        fn new(mood: Mood, at: [f64; 2]) -> Self {
            Self {
                roamer: Roamer::new(at, 9),
                her: Mascot::new(9),
                place: place(mood),
            }
        }

        fn wait(&mut self, seconds: f64) {
            for _ in 0..(seconds * 60.0) as u32 {
                self.tick();
            }
        }

        fn tick(&mut self) {
            self.roamer.pass(1.0 / 60.0, &self.place, &mut self.her);
            self.her.pass(1.0 / 60.0);
        }
    }

    #[test]
    fn she_falls_to_the_floor_and_stands() {
        let mut t = Test::new(Mood::Calm, [900.0, 100.0]);
        assert!(!t.roamer.on_ground());
        t.wait(2.0);
        assert!(t.roamer.on_ground());
        assert_eq!(t.roamer.at, [900.0, 1040.0]);
    }

    #[test]
    fn she_lands_on_a_window_goes_with_it_and_falls_when_it_closes() {
        let mut t = Test::new(Mood::Calm, [900.0, 100.0]);
        let ledge = Ledge {
            id: 7,
            left: 700.0,
            right: 1300.0,
            y: 600.0,
        };
        t.place.ledges = vec![ledge];
        t.wait(1.5);
        assert_eq!(t.roamer.window(), Some(7));
        let x = t.roamer.at[0];
        // Dragged aside and down.
        t.place.ledges = vec![Ledge {
            left: 760.0,
            right: 1360.0,
            y: 640.0,
            ..ledge
        }];
        t.tick();
        assert_eq!(t.roamer.at, [x + 60.0, 640.0]);
        // Something covers its left half: she is on the other.
        t.place.ledges = vec![Ledge {
            left: 900.0,
            right: 1360.0,
            y: 640.0,
            ..ledge
        }];
        t.tick();
        assert_eq!(t.roamer.at, [x + 60.0, 640.0]);
        t.place.ledges.clear();
        t.wait(2.0);
        assert!(t.roamer.happened.contains(&Happening::LostGround));
        assert_eq!(t.roamer.at[1], 1040.0);
    }

    #[test]
    fn a_window_in_front_hides_the_edge_of_the_one_behind() {
        let window = |id, left, top, right, bottom| Window {
            id,
            left,
            top,
            right,
            bottom,
            firm: true,
        };
        let all = ledges(&[
            window(1, 400.0, 100.0, 600.0, 500.0),
            window(2, 0.0, 300.0, 1000.0, 900.0),
            window(3, 450.0, 200.0, 550.0, 400.0),
        ]);
        let found: Vec<_> = all.iter().map(|l| (l.id, l.left, l.right)).collect();
        assert_eq!(
            found,
            [(1, 400.0, 600.0), (2, 0.0, 400.0), (2, 600.0, 1000.0)]
        );
    }

    #[test]
    fn she_jumps_where_she_means_to() {
        for (from, to) in [
            ([400.0, 1040.0], [800.0, 500.0]),
            ([900.0, 500.0], [400.0, 1040.0]),
            ([900.0, 700.0], [1000.0, 690.0]),
        ] {
            let speed = leap(from, to, UNIT);
            let Some([vx, vy]) = speed else {
                panic!("cannot reach {to:?}");
            };
            let g = GRAVITY * UNIT;
            // When it comes down to that height.
            let t = (-vy + (vy * vy + 2.0 * g * (to[1] - from[1])).sqrt()) / g;
            assert!((from[0] + vx * t - to[0]).abs() < 0.01);
        }
        assert_eq!(leap([0.0, 1040.0], [100.0, 100.0], 0.1), None);
    }

    #[test]
    fn thrown_she_stays_on_the_screen() {
        for speed in [[6000.0, -3000.0], [-9000.0, 500.0], [100.0, -9000.0]] {
            let mut t = Test::new(Mood::Calm, [900.0, 1000.0]);
            t.roamer.hold();
            t.roamer.let_go(speed, UNIT);
            for _ in 0..400 {
                t.tick();
                assert!((0.0..=1920.0).contains(&t.roamer.at[0]), "{speed:?}");
            }
            assert!(t.roamer.on_ground());
        }
    }

    #[test]
    fn she_goes_about_and_never_leaves_the_screens() {
        for mood in [Mood::Calm, Mood::Playful, Mood::Naughty] {
            let mut t = Test::new(mood, [900.0, 100.0]);
            // A second screen, lower: a step down she does not take walking.
            t.place.areas.push(screen(1920.0, 1000.0));
            t.place.ledges = vec![
                Ledge {
                    id: 1,
                    left: 200.0,
                    right: 900.0,
                    y: 640.0,
                },
                Ledge {
                    id: 2,
                    left: 1000.0,
                    right: 1700.0,
                    y: 420.0,
                },
            ];
            t.place.pointer = Some([1200.0, 900.0]);
            let (mut went, mut climbed, mut last) = (0.0, 0, t.roamer.at);
            for _ in 0..60 * 60 * 15 {
                t.tick();
                let at = t.roamer.at;
                assert!(at[0] > 0.0 && at[0] < 3840.0 && at[1] <= 1040.0, "{at:?}");
                // Never from one place to another at once.
                let step = (at[0] - last[0]).hypot(at[1] - last[1]);
                assert!(step < 45.0, "{mood:?}: {step} from {last:?} to {at:?}");
                went += step;
                last = at;
                for what in t.roamer.happened.drain(..) {
                    climbed += u32::from(what == Happening::Climbed);
                }
            }
            println!("{mood:?}: {went:.0} px in a quarter of an hour, {climbed} climbs");
            assert!(went > 300.0, "{mood:?}");
            assert!(climbed > 0 || mood == Mood::Calm, "{mood:?}");
        }
    }

    #[test]
    fn nobody_there_she_stays_and_falls_asleep() {
        let mut t = Test::new(Mood::Playful, [900.0, 1000.0]);
        t.place.away = true;
        t.wait(3.0);
        let at = t.roamer.at;
        t.wait(300.0);
        assert_eq!(t.roamer.at, at);
        assert_eq!(t.her.pose(), Pose::Sleeping);
    }

    /// Waits until she takes the pointer; the longest she then keeps it.
    fn taken(pull: f64) -> Option<f64> {
        let mut t = Test::new(Mood::Naughty, [900.0, 1000.0]);
        t.place.pointer = Some([700.0, 930.0]);
        t.place.may_take = true;
        t.roamer.takes_at = 0.0;
        let mut kept = 0.0;
        for _ in 0..60 * 120 {
            t.tick();
            if let Some(at) = t.roamer.takes() {
                kept += 1.0 / 60.0;
                t.place.pointer = Some([at[0] + pull, at[1]]);
            } else if kept > 0.0 {
                return Some(kept);
            }
        }
        None
    }

    #[test]
    fn she_takes_the_pointer_for_a_moment_and_gives_it_back() {
        let kept = taken(0.0);
        assert!(
            kept.is_some_and(|k| k > 0.5 && k <= KEEPS + 0.05),
            "{kept:?}"
        );
        // Pulled, she lets go at once.
        let kept = taken(25.0);
        assert!(kept.is_some_and(|k| k < 0.2), "{kept:?}");
    }

    #[test]
    fn only_a_naughty_one_takes_it_and_never_while_it_is_needed() {
        for (mood, may) in [(Mood::Playful, true), (Mood::Naughty, false)] {
            let mut t = Test::new(mood, [900.0, 1000.0]);
            t.place.pointer = Some([700.0, 930.0]);
            t.place.may_take = may;
            t.roamer.takes_at = 0.0;
            for _ in 0..60 * 300 {
                t.tick();
                assert_eq!(t.roamer.takes(), None, "{mood:?}");
            }
        }
    }
}
