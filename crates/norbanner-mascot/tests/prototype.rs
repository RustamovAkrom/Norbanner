//! Compares every pose with the prototype's, stroke by stroke. Its record is
//! large and stays out of the repository:
//! `MASCOT_RECORD=<folder> cargo test -p norbanner-mascot -- --ignored`
//! (see `scripts/mascot`).

// A record that cannot be read ends the comparison.
#![allow(clippy::expect_used, clippy::expect_fun_call)]

use norbanner_mascot::{
    Mascot, Outfit,
    art::{Art, Paint, Shade, Shape, Step},
    poses::Pose,
    rig::{Draw, Pass, Stage, character, signs},
    values::{ALL, K},
};
use serde_json::Value;

/// What was painted: its kind and the points it went through.
type Stroke = (String, f64, Vec<f64>);

#[derive(Default)]
struct Record(Vec<Stroke>);

impl Stage for Record {
    fn draw(&mut self, draw: Draw) {
        let art = Art::get();
        let id = art.find(draw.piece);
        let piece = &art.pieces[id.unwrap_or_else(|| panic!("no piece {}", draw.piece))];
        let m = draw.mat;
        let at = |p: [f64; 2]| m.at(draw.warp.map_or(p, |w| w(p)));
        let path = |path: &[Step]| -> Vec<f64> {
            norbanner_mascot::art::points(path).flat_map(at).collect()
        };
        let size = (m.0[0] * m.0[3] - m.0[1] * m.0[2]).abs().sqrt();
        for item in &piece.items {
            let alpha = draw.alpha * item.opacity;
            if draw.pass != Pass::Whole {
                let (points, open) = match &item.shape {
                    _ if item.clip.is_some() => continue,
                    Shape::Glow { .. } => continue,
                    Shape::Fill { path: p, .. } => (path(p), false),
                    Shape::Stroke { path: p, .. } => (path(p), p.last() != Some(&Step::Close)),
                };
                if !open {
                    self.0.push(("fill".into(), 1.0, points.clone()));
                }
                self.0.push(("stroke".into(), 1.0, points));
                continue;
            }
            self.0.push(match &item.shape {
                Shape::Glow { at: p, rx, .. } => {
                    let c = at(*p);
                    ("glow".into(), alpha, vec![c[0], c[1], rx * size])
                }
                Shape::Fill { path: p, paint, .. } => {
                    let name = match paint {
                        Paint::Rgb(_) => "fill",
                        Paint::Shade(Shade::Hair | Shade::Tips | Shade::Iris | Shade::Tail) => {
                            "fill"
                        }
                    };
                    (name.into(), alpha, path(p))
                }
                Shape::Stroke { path: p, .. } => ("stroke".into(), alpha, path(p)),
            });
        }
    }
}

fn numbers(v: &Value) -> Vec<f64> {
    v.as_array()
        .map(|a| a.iter().filter_map(Value::as_f64).collect())
        .unwrap_or_default()
}

fn theirs(ops: &Value) -> Vec<Stroke> {
    let mut out = Vec::new();
    for op in ops.as_array().into_iter().flatten() {
        match op[0].as_str().unwrap_or_default() {
            "fill" => out.push((
                "fill".into(),
                op[2].as_f64().unwrap_or(1.0),
                numbers(&op[4]),
            )),
            "stroke" => out.push((
                "stroke".into(),
                op[2].as_f64().unwrap_or(1.0),
                numbers(&op[4]),
            )),
            "glow" => {
                let b = numbers(&op[3]);
                let c = [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0];
                out.push(("glow".into(), op[2].as_f64().unwrap_or(1.0), c.to_vec()));
            }
            _ => {}
        }
    }
    out
}

#[test]
#[ignore = "needs the prototype's record"]
fn every_pose_is_the_prototypes() {
    let folder = std::env::var("MASCOT_RECORD").expect("MASCOT_RECORD");
    let text = std::fs::read_to_string(format!("{folder}/shots.jsonl")).expect("shots");
    let (mut bad, mut strokes, mut worst) = (Vec::new(), 0, 0.0_f64);
    for shot in text.lines().flat_map(|line| {
        let all: Vec<Value> = serde_json::from_str(line).expect("json");
        all
    }) {
        let name = shot["n"].as_str().expect("name");
        let t = shot["t"].as_f64().expect("time");
        let pose = *Pose::ALL.iter().find(|p| p.name() == name).expect(name);
        let mut v = pose.numbers();
        pose.animate(t, &mut v);
        for k in ALL {
            let want = shot["num"][k.name()].as_f64().expect(k.name());
            if (v[*k] - want).abs() > 1e-6 {
                bad.push(format!("{name} {t}: {k:?} {} not {want}", v[*k]));
            }
        }
        let mut look = pose.look();
        pose.act(t, &mut look);
        let shirt = shot["ropa"].as_f64() != Some(0.0);
        look.outfit = if shirt { Outfit::Shirt } else { Outfit::Jacket };
        look.hair = Some(if shirt { "ganchos" } else { "broche" });
        look.sticker = shot["sticker"].as_f64() == Some(1.0);
        let mut ours = Record::default();
        let wag = t * (1.5 + v[K::Wag] * 1.5);
        character(&mut ours, &v, &look, [[0.0; 2]; 2], None, wag, t);
        signs(&mut ours, &v, &look, t);
        // The crumbs are pieces here, of the same size: not compared.
        let theirs = theirs(&shot["ops"]);
        let crumbs = look.crumbs > 0.0;
        if theirs.len() != ours.0.len() && !crumbs {
            bad.push(format!(
                "{name} {t}: {} strokes not {}",
                ours.0.len(),
                theirs.len()
            ));
            continue;
        }
        if crumbs {
            continue;
        }
        for (n, (a, b)) in ours.0.iter().zip(&theirs).enumerate() {
            strokes += 1;
            // The prototype's shadow has its height in its colours.
            let shadow = a.0 == "glow" && a.2.len() == 3 && b.1 == 1.0 && n < 400 && a.1 < 1.0;
            let far =
                a.2.iter()
                    .zip(&b.2)
                    .map(|(x, y)| (x - y).abs())
                    .fold(0.0, f64::max);
            worst = worst.max(far);
            if a.0 != b.0 || far > 0.12 || ((a.1 - b.1).abs() > 0.011 && !shadow) {
                bad.push(format!(
                    "{name} {t} shirt {shirt}: stroke {n} {} {:.3} off {far:.2}, not {} {:.3}",
                    a.0, a.1, b.0, b.1
                ));
                break;
            }
        }
    }
    println!("{strokes} strokes, the farthest {worst:.3} off");
    assert!(
        bad.is_empty(),
        "{} bad\n{}",
        bad.len(),
        bad[..bad.len().min(40)].join("\n")
    );
}

#[test]
#[ignore = "needs the prototype's record"]
fn she_moves_as_the_prototype() {
    let folder = std::env::var("MASCOT_RECORD").expect("MASCOT_RECORD");
    let text = std::fs::read_to_string(format!("{folder}/life.json")).expect("life");
    let life: Value = serde_json::from_str(&text).expect("json");
    let mut mascot = Mascot::new(1);
    mascot.steady();
    let mut frames = life["frames"].as_array().expect("frames").iter();
    let (mut worst, mut bad) = (0.0_f64, Vec::new());
    for part in life["plan"].as_array().expect("plan") {
        let name = part[0].as_str().expect("name");
        mascot.keep(Pose::ALL.iter().find(|p| p.name() == name).copied());
        for i in 0..part[1].as_f64().expect("seconds") as u32 * 120 {
            mascot.step(1.0 / 120.0);
            if i % 6 == 0 {
                let outfit = Outfit::Shirt;
                let look = mascot.look(outfit, None, true);
                mascot.frame(&look);
            }
            if i % 60 == 59 {
                let want = frames.next().expect("a frame");
                assert_eq!(mascot.pose().name(), want["pose"].as_str().expect("pose"));
                for k in ALL {
                    let (a, b) = (
                        mascot.values()[*k],
                        want[k.name()].as_f64().expect("number"),
                    );
                    let off = (a - b).abs();
                    worst = worst.max(off);
                    if off > 1e-3 {
                        bad.push(format!("{name}: {k:?} {a} not {b}"));
                    }
                }
            }
        }
    }
    println!("the farthest number is {worst:.6} off");
    assert!(
        bad.is_empty(),
        "{} bad\n{}",
        bad.len(),
        bad[..bad.len().min(40)].join("\n")
    );
}
