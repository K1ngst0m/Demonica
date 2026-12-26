//! Generate a local texture pack using the player's Redux US font sheets.
//! cargo run --release --example hd-font -- game.3ds SJ-HD-Font.zip
#[path = "../src/hd_font.rs"]
mod hd_font;
use mido::Result;
use std::{env, io::Write, path::Path};
use zakuro_fs::Title;
use zip::{write::SimpleFileOptions, CompressionMethod, ZipWriter};

fn main() -> Result<()> {
    let args: Vec<_> = env::args_os().skip(1).collect();
    let [input, output] = args.as_slice() else {
        return Err("Usage: hd-font <Redux US game> <new .zip>".into());
    };
    let game = Title::load(Path::new(input))?;
    let output = Path::new(output);
    let tmp = tempfile::NamedTempFile::new_in(output.parent().unwrap_or(Path::new(".")))?;
    let mut zip = ZipWriter::new(tmp);
    let settings = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    hd_font::write(&game, |name, bytes| {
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
