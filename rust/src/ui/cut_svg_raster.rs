//! F3.5 S5: the one place a drawing's 512 px transparent preview raster is made and cached per file.
//! The output png is the resume marker.

use std::path::{Path, PathBuf};

use crate::fx_svg;
use crate::subprocess;

/// `dir` is [`crate::layout::Tree::svg_raster_dir`]; an existing png there is returned untouched.
pub fn make(program: &str, path: &str, dir: &Path, log: &dyn Fn(&str)) -> Result<PathBuf, String> {
    let out = dir.join(fx_svg::raster_file_name(path));
    if out.exists() {
        return Ok(out);
    }
    std::fs::create_dir_all(dir).map_err(|err| format!("{}: {err}", dir.display()))?;
    // A raster picture needs no drawing step: its copy is the picture scaled, shape and alpha kept.
    if fx_svg::is_raster(path) {
        let px = fx_svg::PREVIEW_RASTER_PX as i32;
        let pixbuf = gtk4::gdk_pixbuf::Pixbuf::from_file_at_scale(path, px, px, true)
            .map_err(|err| format!("{path}: {err}"))?;
        pixbuf
            .savev(&out, "png", &[])
            .map_err(|err| format!("{}: {err}", out.display()))?;
        return Ok(out);
    }
    let argv = fx_svg::ffmpeg_raster(program, path, &out.display().to_string());
    let refs: Vec<&str> = argv.iter().map(String::as_str).skip(1).collect();
    // No svg decoder on this box (Alpine ffmpeg without librsvg): a real .svg fails here, honestly.
    subprocess::run(program, &refs, |line| log(line))?;
    // Exit 0 without a file is a failure too: it would mark the file ready and paint nothing.
    if !out.exists() {
        return Err(format!(
            "{} produced no raster at {}",
            program,
            out.display()
        ));
    }
    Ok(out)
}
