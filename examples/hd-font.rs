//! Generate a local texture pack using the player's Redux US font sheets.
//! cargo run --release --example hd-font -- game.3ds SJ-HD-Font.zip
//! Append --ui-only to keep the original text font and label positions.
#[path = "../src/compression.rs"]
mod compression;
#[allow(dead_code)]
#[path = "../src/hd_font/pack.rs"]
mod hd_font;
use mido::Result;
use std::{env, io::Write, path::Path};
use zakuro_fs::Title;
use zip::{write::SimpleFileOptions, CompressionMethod, ZipWriter};

fn main() -> Result<()> {
    let args: Vec<_> = env::args_os().skip(1).collect();
    let (input, output, ui_only) = match args.as_slice() {
        [input, output] => (input, output, false),
        [input, output, mode] if mode == "--ui-only" => (input, output, true),
        _ => return Err("Usage: hd-font <Redux US game> <new .zip> [--ui-only]".into()),
    };
    let game = Title::load(Path::new(input))?;
    let output = Path::new(output);
    let tmp = tempfile::NamedTempFile::new_in(output.parent().unwrap_or(Path::new(".")))?;
    let mut zip = ZipWriter::new(tmp);
    let settings = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    hd_font::write(&game, ui_only, |name, bytes| {
        zip.start_file(name, settings)?;
        zip.write_all(bytes)?;
        Ok(())
    })?;
    zip.finish()?.persist_noclobber(output)?;
    println!(
        "Drop {} on the game window to review and install.",
        output.display()
    );
    Ok(())
}
