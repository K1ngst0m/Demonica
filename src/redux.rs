//! US Redux is the execution base. Visual choices never change the campaign
//! directory, guest clock, code, or controller state.
use crate::{boost::Boost, campaign::Campaign, ds};
use mido::Result;
use sha2::{Digest, Sha256};
use std::path::Path;
use zakuro_core::{loader, recompiled::Library, Config, System};
use zakuro_fs::Title;

pub const USA: u64 = 0x0004_0000_001c_d200;
pub const CODE: &str = "4cee2776c7d9e34e2be486c3156d8c0e559e31c3d2131f7d7c7e28f2852820ce";
const _: () = assert!(recomp_abi::ABI == 8);

pub fn verify(path: &Path) -> Result<Vec<u8>> {
    let t = Title::load(path)?;
    if t.program_id() != USA || !matches!(t.ncch.product_code.as_str(), "CTR-P-AJ9E" | "CTR-N-AJ9E")
    {
        return Err("Expected Strange Journey Redux (USA, AJ9E)".into());
    }
    if t.romfs.is_none()
        || t.ncch_offset() + t.ncch.romfs_offset + t.ncch.romfs_size > t.image().len() as u64
    {
        return Err("Incomplete Redux RomFS".into());
    }
    let code = t.code()?;
    let digest = format!("{:x}", Sha256::digest(&code));
    println!(
        "title={USA:016X} product={} code_sha256={digest}",
        t.ncch.product_code
    );
    if digest != CODE {
        return Err("Unsupported Redux executable revision".into());
    }
    Ok(code)
}

pub fn boot(
    path: &Path,
    code: &[u8],
    campaign: Campaign,
    boost: Boost,
    config: Config,
) -> Result<System> {
    let mut s = loader::load(path, config)?;
    let title = s.title.as_ref().ok_or("Missing title")?;
    if title.program_id() != USA || title.code()? != code {
        return Err("Game changed since verification".into());
    }
    // The interpreter, guest memory and recompiler must see the same
    // instructions. Keep the verified source and Redux runs untouched.
    let translated;
    let code = match campaign {
        Campaign::Redux => code,
        Campaign::ClassicPreview => {
            translated = ds::capacity::translate(code, title.exheader.text.address, &mut s.memory)?;
            &translated
        }
    };
    let hooks = boost.hooks();
    let addresses: Vec<_> = hooks.iter().map(|h| h.0).collect();
    if !hooks.is_empty() {
        println!("battle_exp={} battle_macca={}", boost.exp, boost.macca);
    }
    let image = zakuro_aot::compile_title(
        USA,
        &title.exheader,
        code,
        &addresses,
        &[],
        Default::default(),
        |_, _| {},
    );
    let entries = image.entries.len();
    if entries == 0 || !image.entries.windows(2).all(|p| p[0].0 < p[1].0) {
        return Err("Invalid AOT entries".into());
    }
    let mut lib = Library::direct(
        image
            .into_loaded_exec()?
            .with_overrides(hooks)
            .with_plugin_state(boost.state()),
    );
    if lib.check(&mut s.memory) != 0 {
        return Err("Mismatched AOT image".into());
    }
    println!(
        "backend=direct abi={} entries={entries} hardware={} resolution={}",
        recomp_abi::ABI,
        s.gpu.draws_on_gpu(),
        s.gpu.scale()
    );
    s.recompiled = Some(lib);
    Ok(s)
}
