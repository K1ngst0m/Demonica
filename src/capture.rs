//! Lossless, silent frame export. The encoder receives the same composition as
//! a normal --dump. Stream to a pipe so long replays need no raw frame tree.
use crate::Result;
use std::{
    io::Write,
    path::Path,
    process::{Child, Command, Stdio},
};
pub struct Capture(Child);
impl Capture {
    pub fn open(path: &Path) -> Result<Self> {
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
                "1200x720",
                "-framerate",
                &rate,
                "-i",
                "pipe:0",
                "-an",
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
            .arg(path)
            .stdin(Stdio::piped())
            .spawn()?;
        Ok(Self(child))
    }
    pub fn frame(&mut self, pixels: &[u8]) -> Result<()> {
        self.0.stdin.as_mut().unwrap().write_all(pixels)?;
        Ok(())
    }
    pub fn finish(mut self) -> Result<()> {
        if !self.0.wait()?.success() {
            return Err("ffmpeg could not finish video output".into());
        }
        Ok(())
    }
}
impl Drop for Capture {
    fn drop(&mut self) {
        let _ = self.0.wait();
    }
}
