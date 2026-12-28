use std::{env, fs, path::PathBuf, process::Command};

// A small, self-contained application mark, shared by the EXE, the tray and the window.
fn mark(size: u32) -> Vec<u8> {
    fn segment(x: f32, y: f32, a: f32, b: f32, c: f32, d: f32) -> bool {
        let t = (((x - a) * (c - a) + (y - b) * (d - b)) / ((c - a).powi(2) + (d - b).powi(2)))
            .clamp(0., 1.);
        (x - a - t * (c - a)).hypot(y - b - t * (d - b)) < 1.45
    }
    let mut out = Vec::new();
    for row in 0..size {
        for col in 0..size {
            let mut rgb = [0u32; 3];
            let mut count = 0;
            for j in 0..4 {
                for i in 0..4 {
                    let x = (col * 4 + i) as f32 * 8. / size as f32;
                    let y = (row * 4 + j) as f32 * 8. / size as f32;
                    if ((x - 16.).abs() - 7.5)
                        .max(0.)
                        .hypot(((y - 16.).abs() - 7.5).max(0.))
                        > 8.
                    {
                        continue;
                    }
                    let test = |x, y| {
                        segment(x, y, 7.5, 11.5, 24., 11.5) || segment(x, y, 19.5, 7., 24., 11.5)
                    };
                    let color = if test(x, y) || test(32. - x, 32. - y) {
                        [255, 255, 255]
                    } else {
                        [7, 155 - (x + y) as u32, 139 - (x + y) as u32 / 2]
                    };
                    for k in 0..3 {
                        rgb[k] += color[k]
                    }
                    count += 1;
                }
            }
            for v in rgb {
                out.push((v / count.max(1)) as u8)
            }
            out.push((255 * count / 16) as u8);
        }
    }
    out
}
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let target = env::var("CARGO_CFG_TARGET_OS").unwrap();
    if target == "linux" {
        return;
    }
    fs::write(out.join("mark.rgba"), mark(64)).unwrap();
    if target == "macos" {
        // The packaging job builds the icon set from this same application mark.
        fs::write(out.join("mac-icon.rgba"), mark(1024)).unwrap();
        return;
    }
    if target != "windows" {
        return;
    }
    let sizes = [16u32, 32, 48, 64, 128];
    let mut ico = vec![0, 0, 1, 0, sizes.len() as u8, 0];
    let mut bodies = Vec::new();
    for n in sizes {
        let rgba = mark(n);
        let mut bmp = vec![];
        for val in [40, n, n * 2, 0x200001, 0, n * n * 4, 0, 0, 0, 0] {
            bmp.extend(val.to_le_bytes())
        }
        for line in rgba.chunks_exact(n as usize * 4).rev() {
            for px in line.chunks_exact(4) {
                bmp.extend([px[2], px[1], px[0], px[3]])
            }
        }
        bmp.resize(bmp.len() + ((n.div_ceil(32)) * 4 * n) as usize, 0);
        ico.extend([n as u8, n as u8, 0, 0, 1, 0, 32, 0]);
        ico.extend((bmp.len() as u32).to_le_bytes());
        ico.extend((6 + 16 * sizes.len() as u32 + bodies.len() as u32).to_le_bytes());
        bodies.extend(bmp);
    }
    ico.extend(bodies);
    fs::write(out.join("mark.ico"), ico).unwrap();
    fs::write(out.join("icon.rc"), "1 ICON \"mark.ico\"\n").unwrap();
    let gnu = env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("gnu");
    let mut cmd = Command::new(if gnu { "windres" } else { "rc.exe" });
    let obj = if gnu { "icon.o" } else { "icon.res" };
    if gnu {
        cmd.args(["-i", "icon.rc", "-O", "coff", "-o", obj]);
    } else {
        cmd.args(["/nologo", "/fo", "icon.res", "icon.rc"]);
    }
    if cmd.current_dir(&out).status().is_ok_and(|s| s.success()) {
        println!("cargo:rustc-link-arg={}", out.join(obj).display())
    } else {
        println!(
            "cargo:warning=No Windows resource compiler found. Building with the in-app icon only."
        )
    }
}
