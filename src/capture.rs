//! Lossless replay export with the guest’s stereo mix. The encoder receives the same composition as
//! a normal --dump. Stream to a pipe so long replays need no raw frame tree.
use crate::Result;
use std::{
    fs::File,
    io::{BufWriter, Write},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
};
pub struct Capture {
    encoder: Child,
    audio: BufWriter<File>,
    work: tempfile::TempDir,
    output: PathBuf,
}
impl Capture {
    pub fn open(path: &Path, size: (u32, u32)) -> Result<Self> {
        if path.try_exists()? {
            return Err("Video output already exists".into());
        }
        // Use the destination volume, not the system temporary partition.
        let work = tempfile::tempdir_in(path.parent().unwrap_or(Path::new(".")))?;
        let audio = BufWriter::new(File::create(work.path().join("mix.pcm"))?);
        let rate = format!(
            "{}/{}",
            zakuro_core::kernel::thread::CPU_CLOCK_HZ,
            zakuro_core::CYCLES_PER_FRAME
        );
        let child = Command::new("ffmpeg")
            .args([
                "-v",
                "error",
                "-nostdin",
                "-n",
                "-f",
                "rawvideo",
                "-pixel_format",
                "rgba",
                "-video_size",
                &format!("{}x{}", size.0, size.1),
                "-framerate",
                &rate,
                "-i",
                "pipe:0",
                "-c:v",
                "libx264rgb",
                "-crf",
                "0",
                "-preset",
                "ultrafast",
                "-threads",
                "3",
                "-f",
                "matroska",
            ])
            .arg(work.path().join("picture.mkv"))
            .stdin(Stdio::piped())
            .spawn()?;
        Ok(Self {
            encoder: child,
            audio,
            work,
            output: path.to_owned(),
        })
    }
    pub fn frame(&mut self, pixels: &[u8], samples: &[[i16; 2]]) -> Result<()> {
        self.encoder.stdin.as_mut().unwrap().write_all(pixels)?;
        // Only samples produced by exported frames, before desktop gain or pacing.
        for sample in samples.iter().flatten() {
            self.audio.write_all(&sample.to_le_bytes())?;
        }
        Ok(())
    }
    pub fn finish(mut self) -> Result<()> {
        if !self.encoder.wait()?.success() {
            return Err("ffmpeg could not finish video output".into());
        }
        self.audio.flush()?;
        // A second pass needs no platform-specific pipe handles or re-encoding.
        let status = Command::new("ffmpeg")
            .args(["-v", "error", "-nostdin", "-n", "-i"])
            .arg(self.work.path().join("picture.mkv"))
            .args(["-f", "s16le", "-ar"])
            .arg((zakuro_core::AUDIO_SAMPLE_RATE.round() as u32).to_string())
            .args(["-ac", "2", "-i"])
            .arg(self.work.path().join("mix.pcm"))
            .args(["-c", "copy", "-f", "matroska"])
            .arg(&self.output)
            .status()?;
        if !status.success() {
            return Err("ffmpeg could not combine replay video and audio".into());
        }
        Ok(())
    }
}
impl Drop for Capture {
    fn drop(&mut self) {
        let _ = self.encoder.wait();
    }
}
