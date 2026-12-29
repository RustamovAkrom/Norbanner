//! Her colours, as the user wants them: each zone of her (her hair, her
//! skirt…) may be dyed, and its lights and shades follow.

use crate::{
    Outfit,
    art::{Glow, Item, Paint, Piece, Shade, Shape},
};

type Rgb = [u8; 3];

macro_rules! zones {
    ($($zone:ident $name:literal,)*) => {
        /// A part of her with a colour of its own.
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum Zone { $($zone,)* }

        impl Zone {
            pub const ALL: &[Zone] = &[$(Zone::$zone,)*];

            /// Its name in the settings.
            #[must_use]
            pub fn name(self) -> &'static str {
                match self { $(Zone::$zone => $name,)* }
            }
        }
    };
}

zones! {
    Hair "hairColor",
    Tips "tips",
    Eyes "eyes",
    Lace "lace",
    Bows "bows",
    Shirt "shirtColor",
    Jacket "jacketColor",
    Skirt "skirt",
    Belt "belt",
    Stockings "stockings",
    Shoes "shoes",
    Tail "tail",
}

impl Zone {
    #[must_use]
    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|z| z.name() == name)
    }

    /// Whether it shows with these clothes and this in her hair.
    #[must_use]
    pub fn worn(self, outfit: Outfit, hair: Option<&str>) -> bool {
        match self {
            Zone::Lace => hair == Some("diadema"),
            Zone::Stockings | Zone::Belt => outfit == Outfit::Shirt,
            Zone::Jacket => outfit == Outfit::Jacket,
            _ => true,
        }
    }

    /// The colour it has when it is not dyed.
    #[must_use]
    pub fn own(self, outfit: Outfit) -> Rgb {
        rgb(match self {
            Zone::Hair => 0x42_3f4b,
            Zone::Tips => 0xcf_3f55,
            Zone::Eyes => 0xe8_354a,
            Zone::Lace => 0xfd_fbff,
            Zone::Bows => 0xd6_3440,
            Zone::Shirt => 0xfb_fbff,
            Zone::Jacket => 0x40_3e49,
            Zone::Skirt if outfit == Outfit::Jacket => 0x3b_477f,
            Zone::Skirt => 0x2f_4272,
            Zone::Belt => 0x24_262f,
            Zone::Stockings => 0x5b_494c,
            Zone::Shoes if outfit == Outfit::Jacket => 0x43_303d,
            Zone::Shoes => 0x28_304a,
            Zone::Tail => 0x41_3f4a,
        })
    }
}

/// Colours of the drawing that belong to a zone: in which pieces, the one
/// the others are lights and shades of, and all of them.
struct Cloth {
    zone: Zone,
    pieces: &'static [&'static str],
    base: u32,
    colors: &'static [u32],
}

const HAIR: &[&str] = &["pelo_frente", "pelo_atras", "nuca"];
const REDS: &[&str] = &["diadema", "mono_acc", "broche", "cola"];
const SHIRTS: &[&str] = &[
    "camisa2",
    "manga2",
    "dorso2",
    "brazo_piso2",
    "lomo2",
    "sisa2",
];
const JACKETS: &[&str] = &["chaqueta", "manga", "dorso", "brazo_piso", "lomo"];

const CLOTHS: &[Cloth] = &[
    Cloth {
        zone: Zone::Hair,
        pieces: HAIR,
        base: 0x42_3f4b,
        colors: &[
            0x2f_2b3a, 0x35_323f, 0x4c_4957, 0x2b_2735, 0x32_2e3d, 0x20_1c28, 0x30_2c40, 0xa9_a3bd,
            0xe8_e4f2, 0x56_5262, 0x85_828f, 0xa8_a0c4, 0x96_8cb4, 0xb0_a8cc,
        ],
    },
    Cloth {
        zone: Zone::Tips,
        pieces: HAIR,
        base: 0xcf_3f55,
        colors: &[
            0x7b_3145, 0x4a_2333, 0xff_8b98, 0x5e_1c30, 0x7d_2239, 0x8d_3a50, 0xc9_707c, 0x8f_2c43,
            0xc4_2e4e,
        ],
    },
    Cloth {
        zone: Zone::Eyes,
        pieces: &["iris0", "iris1"],
        base: 0xe8_354a,
        colors: &[
            0x2c_0713, 0x23_050f, 0x5b_0c20, 0xff_c09a, 0x7a_1a30, 0xff_d9d4, 0xff_c4a0, 0x24_0412,
        ],
    },
    Cloth {
        zone: Zone::Lace,
        pieces: &["diadema"],
        base: 0xfd_fbff,
        colors: &[0xfd_fbff, 0xcd_c7dc, 0x7d_7290],
    },
    Cloth {
        zone: Zone::Bows,
        pieces: REDS,
        base: 0xd6_3440,
        colors: &[
            0xd6_3440, 0xa3_243a, 0xe8_505a, 0xdd_3a46, 0xb2_2739, 0xa9_2538,
        ],
    },
    Cloth {
        zone: Zone::Shirt,
        pieces: SHIRTS,
        base: 0xfb_fbff,
        colors: &[
            0xfb_fbff, 0xcc_d6ec, 0xbc_cae6, 0x93_a5cf, 0x84_94bf, 0xcd_d8ee, 0xb7_c6e4, 0x9f_b0d6,
            0x8d_9fcb, 0xc3_cfe8, 0x5c_6893, 0x6f_7ca6, 0xd5_d7e2,
        ],
    },
    // The one under the jacket.
    Cloth {
        zone: Zone::Shirt,
        pieces: &["camisa"],
        base: 0xfb_fbff,
        colors: &[0xfb_fbff, 0xc3_c9e2, 0xd5_d9ec, 0xa9_b0d6, 0x8a_90b4],
    },
    Cloth {
        zone: Zone::Jacket,
        pieces: JACKETS,
        base: 0x40_3e49,
        colors: &[
            0x40_3e49, 0x2f_2d38, 0x30_2e39, 0x1d_1a26, 0x1b_1923, 0x7c_7792, 0x57_536a, 0x6f_6b7e,
            0x77_728c, 0x6d_6884,
        ],
    },
    Cloth {
        zone: Zone::Skirt,
        pieces: &["falda2", "lomo2"],
        base: 0x2f_4272,
        colors: &[0x2f_4272, 0x1f_2c54, 0x19_2447, 0x13_1b38, 0x6b_82bd],
    },
    Cloth {
        zone: Zone::Skirt,
        pieces: &["falda", "lomo"],
        base: 0x3b_477f,
        colors: &[0x3b_477f, 0x2b_3363, 0x22_2a58, 0x20_244a, 0x66_75b6],
    },
    Cloth {
        zone: Zone::Belt,
        pieces: &["falda2", "cinto", "lomo2"],
        base: 0x24_262f,
        colors: &[0x24_262f, 0x72_7788, 0x0f_1015],
    },
    Cloth {
        zone: Zone::Stockings,
        pieces: &["pierna2", "lomo2"],
        base: 0x5b_494c,
        colors: &[0x5b_494c, 0x40_333a, 0x3a_2e34, 0xd6_b0a4, 0xec_beb0],
    },
    Cloth {
        zone: Zone::Shoes,
        pieces: &["zapato2", "lomo2"],
        base: 0x28_304a,
        colors: &[0x28_304a, 0x12_1625, 0x5c_6b98, 0x46_527a],
    },
    Cloth {
        zone: Zone::Shoes,
        pieces: &["zapato"],
        base: 0x43_303d,
        colors: &[0x43_303d, 0x2a_1c26, 0x7d_6474, 0x1c_1119],
    },
    Cloth {
        zone: Zone::Tail,
        pieces: &["cola"],
        base: 0x41_3f4a,
        colors: &[
            0x30_2e39, 0x41_3f4a, 0x1f_1c27, 0x24_212c, 0x91_869a, 0xac_a1b0, 0xa9_a3b2, 0x8d_889e,
            0x6f_6b7e,
        ],
    },
    // The fin she may wear is of the same skin.
    Cloth {
        zone: Zone::Tail,
        pieces: &["aleta_acc"],
        base: 0x41_3f4a,
        colors: &[0x5c_586b, 0x3f_3b50],
    },
];

/// The cloth a colour of a piece belongs to.
fn cloth(piece: &str, [r, g, b]: Rgb) -> Option<&'static Cloth> {
    let color = u32::from_be_bytes([0, r, g, b]);
    CLOTHS
        .iter()
        .find(|c| c.pieces.contains(&piece) && c.colors.contains(&color))
}

fn shade_zone(shade: Shade) -> (Zone, u32) {
    match shade {
        Shade::Hair => (Zone::Hair, 0x42_3f4b),
        Shade::Tips => (Zone::Tips, 0xcf_3f55),
        Shade::Iris => (Zone::Eyes, 0xe8_354a),
        Shade::Tail => (Zone::Tail, 0x41_3f4a),
    }
}

fn zone_of(piece: &Piece, item: &Item) -> Option<Zone> {
    let color = match &item.shape {
        Shape::Fill {
            paint: Paint::Shade(shade),
            ..
        } => return Some(shade_zone(*shade).0),
        Shape::Fill {
            paint: Paint::Rgb(c),
            ..
        } => c,
        Shape::Stroke { color, .. } => color,
        Shape::Glow {
            glow: Glow::Rgb(c), ..
        } => c,
        Shape::Glow { .. } => return None,
    };
    cloth(&piece.name, *color).map(|c| c.zone)
}

/// The colours chosen for her zones; the rest keep their own.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Dyes([Option<Rgb>; Zone::ALL.len()]);

impl Dyes {
    #[must_use]
    pub fn get(&self, zone: Zone) -> Option<Rgb> {
        self.0[zone as usize]
    }

    pub fn set(&mut self, zone: Zone, color: Option<Rgb>) {
        self.0[zone as usize] = color;
    }

    /// The colour to paint `color` with in the piece called `piece`.
    #[must_use]
    pub fn color(&self, piece: &str, color: Rgb) -> Rgb {
        cloth(piece, color)
            .and_then(|c| Some(dyed(color, rgb(c.base), self.get(c.zone)?)))
            .unwrap_or(color)
    }

    /// A gradient's colours, dyed.
    #[must_use]
    pub fn shade(&self, shade: Shade) -> Vec<(f32, Rgb)> {
        let (zone, base) = shade_zone(shade);
        let (_, _, stops) = shade.stops();
        stops
            .iter()
            .map(|&(at, color)| {
                let color = rgb(color);
                // The hair ends towards its tips' colour.
                let (zone, base) = match (shade, at >= 1.0) {
                    (Shade::Hair, true) if self.get(Zone::Tips).is_some() => {
                        let from = self.get(Zone::Hair).unwrap_or(rgb(base));
                        let tips = self.get(Zone::Tips).unwrap_or_default();
                        return (at, darker(mixed(from, tips, 0.25)));
                    }
                    // Tips begin where the hair ends.
                    (Shade::Tips, _) if at <= 0.0 && self.get(Zone::Hair).is_some() => {
                        let from = self.get(Zone::Hair).unwrap_or_default();
                        let tips = self.get(Zone::Tips).unwrap_or(rgb(base));
                        return (at, darker(mixed(from, tips, 0.25)));
                    }
                    _ => (zone, base),
                };
                let color = match self.get(zone) {
                    Some(to) => dyed(color, rgb(base), to),
                    None => color,
                };
                (at, color)
            })
            .collect()
    }

    /// Whether `piece` looks other with `next` than with these.
    #[must_use]
    pub fn changes(&self, next: &Self, piece: &Piece) -> bool {
        self != next
            && piece.items.iter().any(|item| {
                zone_of(piece, item).is_some_and(|zone| {
                    self.get(zone) != next.get(zone)
                        // Their gradients run into each other.
                        || (matches!(zone, Zone::Hair | Zone::Tips)
                            && (self.get(Zone::Hair) != next.get(Zone::Hair)
                                || self.get(Zone::Tips) != next.get(Zone::Tips)))
                })
            })
    }
}

const fn rgb(c: u32) -> Rgb {
    let [_, r, g, b] = c.to_be_bytes();
    [r, g, b]
}

/// Lightness and its two ways of being coloured, as the eye sees them
/// (Oklab).
fn seen([r, g, b]: Rgb) -> [f32; 3] {
    let linear = |v: u8| {
        let v = f32::from(v) / 255.0;
        if v <= 0.040_45 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    let (r, g, b) = (linear(r), linear(g), linear(b));
    let l = (0.412_221_46 * r + 0.536_332_55 * g + 0.051_445_995 * b).cbrt();
    let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
    let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
    [
        0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s,
        1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s,
        0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s,
    ]
}

fn shown([l, a, b]: [f32; 3]) -> Rgb {
    let cube = |v: f32| v * v * v;
    let x = cube(l + 0.396_337_78 * a + 0.215_803_76 * b);
    let y = cube(l - 0.105_561_346 * a - 0.063_854_17 * b);
    let z = cube(l - 0.089_484_18 * a - 1.291_485_5 * b);
    let byte = |v: f32| {
        let v = v.clamp(0.0, 1.0);
        let v = if v <= 0.003_130_8 {
            v * 12.92
        } else {
            1.055 * v.powf(1.0 / 2.4) - 0.055
        };
        (v * 255.0).round() as u8
    };
    [
        byte(4.076_741_7 * x - 3.307_711_6 * y + 0.230_969_94 * z),
        byte(-1.268_438 * x + 2.609_757_4 * y - 0.341_319_4 * z),
        byte(-0.004_196_086 * x - 0.703_418_6 * y + 1.707_614_7 * z),
    ]
}

/// `color`, a light or a shade of `base`, when `base` becomes `to`.
fn dyed(color: Rgb, base: Rgb, to: Rgb) -> Rgb {
    if color == base {
        return to;
    }
    let ([l, a, b], [bl, ba, bb], [tl, ta, tb]) = (seen(color), seen(base), seen(to));
    // As much lighter or darker, but never more than there is room for.
    let light = if l <= bl {
        (tl * l / bl.max(0.01)).max(tl - (bl - l) * 1.2)
    } else {
        let room = (1.0 - tl) / (1.0 - bl).max(0.01);
        (1.0 - (1.0 - l) * room).min(tl + (l - bl))
    };
    // Lights lose colour; both keep part of their own hue.
    let k = if light > tl {
        ((1.0 - light) / (1.0 - tl).max(0.01)).clamp(0.0, 1.0)
    } else {
        (light / tl.max(0.01)).clamp(0.0, 1.0).sqrt()
    };
    shown([
        light.clamp(0.0, 1.0),
        ta * k + (a - ba) * 0.4,
        tb * k + (b - bb) * 0.4,
    ])
}

fn mixed(from: Rgb, to: Rgb, amount: f32) -> Rgb {
    let (a, b) = (seen(from), seen(to));
    shown([0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * amount))
}

fn darker(color: Rgb) -> Rgb {
    let [l, a, b] = seen(color);
    shown([l * 0.85, a, b])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::art::Art;

    #[test]
    fn colours_survive_the_way_there_and_back() {
        for color in [0, 0xff_ffff, 0xd6_3440, 0x2f_4272, 0x01_0203, 0x7f_ff00] {
            let back = shown(seen(rgb(color)));
            for (a, b) in back.into_iter().zip(rgb(color)) {
                assert!(a.abs_diff(b) <= 1, "{color:06x} is {back:?}");
            }
        }
    }

    /// A colour left out of the drawing would never be dyed.
    #[test]
    fn every_colour_of_a_zone_is_in_the_drawing() {
        let art = Art::get();
        for cloth in CLOTHS {
            for name in cloth.pieces {
                assert!(art.find(name).is_some(), "{name}");
            }
            for color in cloth.colors {
                let there = art.pieces.iter().any(|piece| {
                    cloth.pieces.contains(&piece.name.as_str())
                        && piece.items.iter().any(|item| match &item.shape {
                            Shape::Fill {
                                paint: Paint::Rgb(c),
                                ..
                            }
                            | Shape::Stroke { color: c, .. }
                            | Shape::Glow {
                                glow: Glow::Rgb(c), ..
                            } => *c == rgb(*color),
                            _ => false,
                        })
                });
                assert!(there, "{:?}: {color:06x}", cloth.zone);
            }
        }
    }

    #[test]
    fn only_what_is_dyed_changes() {
        let mut dyes = Dyes::default();
        assert_eq!(dyes.color("falda2", rgb(0x2f_4272)), rgb(0x2f_4272));
        let green = [30, 160, 80];
        dyes.set(Zone::Skirt, Some(green));
        assert_eq!(dyes.color("falda2", rgb(0x2f_4272)), green);
        assert_eq!(dyes.color("camisa2", rgb(0xfb_fbff)), rgb(0xfb_fbff));
        // Its shade is darker and its light lighter.
        let light = |c| seen(c)[0];
        assert!(light(dyes.color("falda2", rgb(0x1f_2c54))) < light(green));
        assert!(light(dyes.color("falda2", rgb(0x6b_82bd))) > light(green));
        let art = Art::get();
        let changed = |name: &str| {
            let piece = &art.pieces[art.find(name).unwrap_or(0)];
            Dyes::default().changes(&dyes, piece)
        };
        assert!(changed("falda2") && !changed("camisa2") && !changed("cara"));
    }

    /// Even black or white leaves the folds to be seen.
    #[test]
    fn shades_are_never_lost() {
        for to in [[0xff; 3], [0x18; 3], [255, 220, 0]] {
            let mut dyes = Dyes::default();
            dyes.set(Zone::Skirt, Some(to));
            let fold = dyes.color("falda2", rgb(0x1f_2c54));
            let far = (0..3).map(|i| to[i].abs_diff(fold[i])).max();
            assert!(far > Some(4), "{to:?} and {fold:?}");
        }
    }

    #[test]
    fn gradients_are_their_own_until_dyed() {
        for shade in [Shade::Hair, Shade::Tips, Shade::Iris, Shade::Tail] {
            let plain = Dyes::default().shade(shade);
            for (&(at, color), was) in plain.iter().zip(shade.stops().2) {
                assert_eq!((at, color), (was.0, rgb(was.1)));
            }
        }
    }
}
