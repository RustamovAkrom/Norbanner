//! Drawn into memory, with nothing on the screen.

use std::{fs, path::Path, time::Instant};

use anyhow::{Context, Result};
use norbanner_mascot::{
    Mascot, STAGE,
    poses::Pose,
    words::{About, Lang},
};
use windows::Win32::{
    Foundation::POINT,
    Graphics::{
        Direct3D11::{
            D3D11_BIND_RENDER_TARGET, D3D11_CPU_ACCESS_READ, D3D11_MAP_READ,
            D3D11_MAPPED_SUBRESOURCE, D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT,
            D3D11_USAGE_STAGING, ID3D11Texture2D,
        },
        Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC},
    },
    System::{
        ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX},
        Threading::GetCurrentProcess,
        WindowsProgramming::QueryThreadCycleTime,
    },
};

use super::{
    bubble::Words,
    gpu::{Canvas, Gpu},
    puppet::{Pipeline, Place},
    settings::Settings,
};

/// Where the layer is inside of the texture, as Windows may put it.
pub(super) const AT: (i32, i32) = (13, 7);

pub(super) fn texture(
    gpu: &Gpu,
    (width, height): (u32, u32),
    read: bool,
) -> Result<ID3D11Texture2D> {
    let desc = D3D11_TEXTURE2D_DESC {
        Width: width,
        Height: height,
        MipLevels: 1,
        ArraySize: 1,
        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Usage: if read {
            D3D11_USAGE_STAGING
        } else {
            D3D11_USAGE_DEFAULT
        },
        BindFlags: if read {
            0
        } else {
            D3D11_BIND_RENDER_TARGET.0 as u32
        },
        CPUAccessFlags: if read {
            D3D11_CPU_ACCESS_READ.0 as u32
        } else {
            0
        },
        MiscFlags: 0,
    };
    let mut made = None;
    // SAFETY: A plain description and an out-pointer to a local.
    unsafe { gpu.d3d.CreateTexture2D(&desc, None, Some(&mut made))? };
    made.context("no texture")
}

/// The texture's pixels, blue first.
pub(super) fn pixels(gpu: &Gpu, from: &ID3D11Texture2D, size: (u32, u32)) -> Result<Vec<[u8; 4]>> {
    let copy = texture(gpu, size, true)?;
    let mut all = Vec::with_capacity((size.0 * size.1) as usize);
    // SAFETY: Both are of this device and as large; the rows are read while
    // the copy is mapped.
    unsafe {
        gpu.ctx.CopyResource(&copy, from);
        let mut map = D3D11_MAPPED_SUBRESOURCE::default();
        gpu.ctx.Map(&copy, 0, D3D11_MAP_READ, 0, Some(&mut map))?;
        for y in 0..size.1 {
            let row = map.pData.cast::<u8>().add((y * map.RowPitch) as usize);
            all.extend_from_slice(std::slice::from_raw_parts(row.cast(), size.0 as usize));
        }
        gpu.ctx.Unmap(&copy, 0);
    }
    Ok(all)
}

/// Saves the pixels with their transparency, for whoever wants to see them:
/// raw, blue first, with the size in the name.
pub(super) fn save(name: &str, (width, height): (u32, u32), all: &[[u8; 4]]) -> Result<()> {
    let Some(folder) = std::env::var_os("MASCOT_PICTURES") else {
        return Ok(());
    };
    let file = Path::new(&folder).join(format!("{name}.{width}x{height}.bgra"));
    fs::write(file, all.as_flattened())?;
    Ok(())
}

struct Easel {
    gpu: Gpu,
    pipeline: Pipeline,
}

impl Easel {
    fn new() -> Result<Self> {
        let gpu = Gpu::new()?;
        Ok(Self {
            pipeline: Pipeline::new(&gpu.d3d, &gpu.factory, &gpu.dc)?,
            gpu,
        })
    }

    fn paint(
        &self,
        her: &mut Mascot,
        canvas: &Canvas,
        unit: f64,
        settings: &Settings,
    ) -> Result<()> {
        self.pipeline.dye(settings.dyes());
        let look = her.look(settings.outfit(), settings.accessory());
        let (view, whole) = canvas.target(&self.gpu)?;
        let place = Place {
            scale: unit as f32,
            offset: (
                canvas.at.x as f32 - (STAGE.0 * unit) as f32,
                canvas.at.y as f32 - (STAGE.1 * unit) as f32,
            ),
        };
        self.pipeline.paint(
            &self.gpu.d3d,
            &self.gpu.ctx,
            &view,
            whole,
            &her.frame(&look),
            place,
            canvas.rect(),
            1.0,
        )
    }
}

fn posed(pose: Pose) -> Mascot {
    let mut her = Mascot::new(5);
    her.keep(Some(pose));
    for _ in 0..90 {
        her.pass(1.0 / 60.0);
    }
    her
}

/// She is drawn in her part of the texture, and only there.
#[test]
fn she_stays_in_her_part() -> Result<()> {
    let easel = Easel::new()?;
    let unit = 240.0 / STAGE.3;
    let size = (
        (STAGE.2 * unit).ceil() as u32 + 1,
        (STAGE.3 * unit).ceil() as u32 + 1,
    );
    let whole = (size.0 + 40, size.1 + 30);
    for pose in [
        Pose::Normal,
        Pose::Strolling,
        Pose::Running,
        Pose::Leaping,
        Pose::Falling,
        Pose::Carrying,
        Pose::Peeking,
        Pose::Sitting,
        Pose::Sleeping,
        Pose::Held,
    ] {
        let texture = texture(&easel.gpu, whole, false)?;
        let canvas = Canvas {
            texture: &texture,
            at: POINT { x: AT.0, y: AT.1 },
            size,
        };
        easel.paint(&mut posed(pose), &canvas, unit, &Settings::default())?;
        let all = pixels(&easel.gpu, &texture, whole)?;
        let rect = canvas.rect();
        let (mut hers, mut out, mut edge) = (0, 0, 0);
        for (i, pixel) in all.iter().enumerate() {
            let (x, y) = ((i % whole.0 as usize) as i32, (i / whole.0 as usize) as i32);
            let inside =
                (rect.left..rect.right).contains(&x) && (rect.top..rect.bottom).contains(&y);
            if pixel[3] > 8 {
                if !inside {
                    out += 1;
                } else {
                    hers += 1;
                    if x == rect.left || x == rect.right - 1 || y == rect.top {
                        edge += 1;
                    }
                }
            }
        }
        save(&format!("{pose:?}"), whole, &all)?;
        assert!(hers > 5000, "{pose:?} shows {hers} pixels");
        assert_eq!((out, edge), (0, 0), "{pose:?} goes out of her part");
    }
    Ok(())
}

/// Every line fits in its bubble, in every language.
#[test]
fn her_words_fit() -> Result<()> {
    let easel = Easel::new()?;
    for lang in [Lang::En, Lang::Es, Lang::Fr, Lang::Pt] {
        let words = Words::new(&easel.gpu, About::Morning.line(lang, 0.0), 1.5)?;
        let size = words.size();
        let whole = (size.0 + 40, size.1 + 30);
        let texture = texture(&easel.gpu, whole, false)?;
        let canvas = Canvas {
            texture: &texture,
            at: POINT { x: AT.0, y: AT.1 },
            size,
        };
        words.draw(&easel.gpu, &canvas, 0.35)?;
        let all = pixels(&easel.gpu, &texture, whole)?;
        save(&format!("bubble-{lang:?}"), whole, &all)?;
        let rect = canvas.rect();
        assert!(all.iter().filter(|p| p[3] > 200).count() > 1000);
        for (i, pixel) in all.iter().enumerate() {
            let (x, y) = ((i % whole.0 as usize) as i32, (i / whole.0 as usize) as i32);
            let inside =
                (rect.left..rect.right).contains(&x) && (rect.top..rect.bottom).contains(&y);
            assert!(inside || pixel[3] == 0, "{lang:?} at {x}, {y}");
        }
    }
    Ok(())
}

/// A large one, for her icon and her page:
/// `MASCOT_PICTURES=<folder> cargo test portrait -- --ignored`.
#[test]
#[ignore = "saves pictures"]
fn portrait() -> Result<()> {
    let easel = Easel::new()?;
    let unit = 1024.0 / STAGE.3;
    let size = (
        (STAGE.2 * unit).ceil() as u32 + 1,
        (STAGE.3 * unit).ceil() as u32 + 1,
    );
    for pose in [
        Pose::Normal,
        Pose::Waving,
        Pose::Running,
        Pose::Sitting,
        Pose::Dancing,
        Pose::Carrying,
        Pose::Sleeping,
        Pose::Petted,
        Pose::Eating,
    ] {
        let texture = texture(&easel.gpu, size, false)?;
        let canvas = Canvas {
            texture: &texture,
            at: POINT::default(),
            size,
        };
        easel.paint(&mut posed(pose), &canvas, unit, &Settings::default())?;
        save(
            &format!("portrait-{pose:?}"),
            size,
            &pixels(&easel.gpu, &texture, size)?,
        )?;
    }
    Ok(())
}

/// Dyed from head to tail, in both outfits:
/// `MASCOT_PICTURES=<folder> cargo test dyed_portrait -- --ignored`.
#[test]
#[ignore = "saves pictures"]
fn dyed_portrait() -> Result<()> {
    let easel = Easel::new()?;
    let unit = 640.0 / STAGE.3;
    let size = (
        (STAGE.2 * unit).ceil() as u32 + 1,
        (STAGE.3 * unit).ceil() as u32 + 1,
    );
    let tries: [(&str, &str, &str); 4] = [
        ("own", "shirt", "{}"),
        (
            "mint",
            "shirt",
            r##"{"hairColor":"#f4e6d0","tips":"#5fd3bc","eyes":"#2fa58f","lace":"#fff4c8","bows":"#ff9ec4","shirtColor":"#ffd9e8","skirt":"#8a5fd3","belt":"#f0f0f0","stockings":"#ffffff","shoes":"#d35f8a","tail":"#7fc4ff"}"##,
        ),
        (
            "night",
            "shirt",
            r##"{"hairColor":"#1c2f6b","tips":"#38d0ff","eyes":"#ffd23a","bows":"#ffd23a","shirtColor":"#202028","skirt":"#b3122e","stockings":"#101014","shoes":"#111111","tail":"#26408f"}"##,
        ),
        (
            "coat",
            "jacket",
            r##"{"hairColor":"#d8d8e2","tips":"#8f5fff","eyes":"#8f5fff","jacketColor":"#e8b93a","shirtColor":"#303038","skirt":"#3a8f4f","shoes":"#ffffff","tail":"#e8e8f0"}"##,
        ),
    ];
    for (i, (name, clothes, colors)) in tries.into_iter().enumerate() {
        let settings = Settings {
            clothes: clothes.into(),
            colors: serde_json::from_str(colors)?,
            ..Settings::default()
        };
        let texture = texture(&easel.gpu, size, false)?;
        let canvas = Canvas {
            texture: &texture,
            at: POINT::default(),
            size,
        };
        easel.paint(&mut posed(Pose::Waving), &canvas, unit, &settings)?;
        let all = pixels(&easel.gpu, &texture, size)?;
        save(&format!("dyed-{i}-{name}"), size, &all)?;
    }
    Ok(())
}

fn cycles() -> u64 {
    let mut spent = 0;
    // SAFETY: This thread's own counter.
    unsafe {
        let thread = windows::Win32::System::Threading::GetCurrentThread();
        let _ = QueryThreadCycleTime(thread, &mut spent);
    }
    spent
}

fn memory() -> (f64, f64) {
    let mut all = PROCESS_MEMORY_COUNTERS_EX::default();
    // SAFETY: This process, and a local of the size given.
    unsafe {
        let _ = GetProcessMemoryInfo(
            GetCurrentProcess(),
            (&raw mut all).cast(),
            size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32,
        );
    }
    let mb = |bytes: usize| bytes as f64 / 1_048_576.0;
    (mb(all.WorkingSetSize), mb(all.PrivateUsage))
}

/// What a frame of hers takes: `cargo test --release her_cost -- --ignored
/// --nocapture`.
#[test]
#[ignore = "measures; run it in release"]
fn her_cost() -> Result<()> {
    let easel = Easel::new()?;
    println!("before: {:.1?} MB working/private", memory());
    for (tall, pose) in [
        (200.0, Pose::Normal),
        (260.0, Pose::Normal),
        (260.0, Pose::Running),
        (260.0, Pose::Eating),
        (260.0, Pose::Sleeping),
        (390.0, Pose::Running),
    ] {
        let unit = tall / STAGE.3;
        let size = (
            (STAGE.2 * unit).ceil() as u32 + 1,
            (STAGE.3 * unit).ceil() as u32 + 1,
        );
        let texture = texture(&easel.gpu, size, false)?;
        let canvas = Canvas {
            texture: &texture,
            at: POINT::default(),
            size,
        };
        let mut her = posed(pose);
        easel.paint(&mut her, &canvas, unit, &Settings::default())?;
        let (from, began) = (cycles(), Instant::now());
        const FRAMES: u32 = 240;
        for _ in 0..FRAMES {
            her.pass(1.0 / 60.0);
            easel.paint(&mut her, &canvas, unit, &Settings::default())?;
            // SAFETY: Plain call.
            unsafe { easel.gpu.ctx.Flush() };
        }
        let spent = (cycles() - from) as f64 / f64::from(FRAMES) / 1e6;
        // Reading waits for the graphics card to end.
        let _ = pixels(&easel.gpu, &texture, size)?;
        println!(
            "{pose:?} {tall}: {spent:.2} Mcycles, {:.2} ms a frame in all, pictures {:.1} MB",
            began.elapsed().as_secs_f64() * 1000.0 / f64::from(FRAMES),
            easel.pipeline.bytes() as f64 / 1_048_576.0,
        );
    }
    println!("after: {:.1?} MB working/private", memory());
    Ok(())
}

/// What she sees of this desktop now.
#[test]
#[ignore = "prints what is open"]
fn her_view() {
    println!("{:?}", super::senses::areas());
    let began = Instant::now();
    let all = super::senses::windows();
    println!("in {:?}: {all:#?}", began.elapsed());
}
