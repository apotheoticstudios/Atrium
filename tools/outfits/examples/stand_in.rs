//! Takes the place of BodySlide in the tests: writes down its arguments, one in each line, and its
//! settings, and makes the files that it is told to.
use std::env;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

/// A file beside the one with the arguments.
fn calls_beside(name: &str) -> PathBuf {
    Path::new(&env::var_os("STAND_IN_CALLS").unwrap()).with_file_name(name)
}

fn main() {
    let mut calls = OpenOptions::new()
        .create(true)
        .append(true)
        .open(env::var_os("STAND_IN_CALLS").unwrap())
        .unwrap();
    for argument in env::args().skip(1) {
        writeln!(calls, "{argument}").unwrap();
    }
    // Without the preset, BodySlide only writes a line into its log and builds another shape. It
    // cuts the spaces around the name.
    let preset = env::args().skip_while(|a| a != "-p").nth(1);
    if let Some((file, name)) = preset.as_ref().and_then(|p| p.split_once('?')) {
        let presets = fs::read(file).unwrap();
        let start = [b"<Preset name=\"", name.trim().as_bytes(), b"\""].concat();
        let at = presets.windows(start.len()).position(|p| p == start);
        let shape = at.map_or(&b"default"[..], |at| &presets[at..]);
        fs::write(calls_beside("shape"), shape).unwrap();
    }
    let settings = fs::read_to_string("Config.xml").unwrap_or_default();
    fs::write(env::var_os("STAND_IN_CONFIG").unwrap(), settings).unwrap();
    // Which parts it leaves out.
    let ticked = fs::read_to_string("BuildSelection.xml").unwrap_or_default();
    fs::write(calls_beside("ticked"), ticked).unwrap();
    // What it gets under another name.
    if let Ok(files) = fs::read_dir("SliderSets/Atrium build") {
        let mut files: Vec<_> = files.map(|file| file.unwrap().path()).collect();
        files.sort();
        let all: Vec<_> = files.iter().map(|file| fs::read(file).unwrap()).collect();
        fs::write(calls_beside("renamed"), all.concat()).unwrap();
    }
    // It saves the size of its window.
    if let Ok(mut saved) = OpenOptions::new().append(true).open("BodySlide.xml") {
        write!(saved, "<!-- saved -->").unwrap();
    }
    let mesh = env::var_os("STAND_IN_MESH").map(|file| fs::read(file).unwrap());
    let mesh = mesh.unwrap_or(b"mesh".to_vec());
    let makes = |files: &str| {
        for file in files.lines() {
            fs::create_dir_all(Path::new(file).parent().unwrap()).unwrap();
            fs::write(file, &mesh).unwrap();
        }
    };
    if let Ok(seconds) = env::var("STAND_IN_WAITS") {
        makes(&env::var("STAND_IN_FIRST").unwrap());
        std::thread::sleep(std::time::Duration::from_secs(seconds.parse().unwrap()));
    }
    makes(&env::var("STAND_IN_MAKES").unwrap());
}
