//! The Blender kit: the build of asset-tooling's `shade-workshop` that
//! `assets/shade-workshop.pin.json` names. Natively it is the folder `scripts/fetch-kit.sh` checks
//! and unpacks it into, in the browser the archive beside the page.

use render_engine::material::{StandardMaterial, TextureData};
use render_engine::mesh::MeshData;
use render_engine::world::{MaterialId, World};
use render_engine_kits::scene::{KitMaterial, TextureRef};
use render_engine_kits::texture::Encoding;
use render_engine_kits::{Files, Kit};
use std::collections::HashMap;

#[cfg(target_arch = "wasm32")]
const PIN: &str = include_str!("../../../assets/shade-workshop.pin.json");
/// Every key of the kit begins with it.
const PREFIX: &str = "shade-workshop.kit.";

/// The kit, read: a mesh for each piece by its short name, and the one material they share.
pub struct Release {
    pub meshes: HashMap<String, MeshData>,
    surface: StandardMaterial,
    color: TextureData,
    normal: TextureData,
    packed: TextureData,
}

impl Release {
    pub fn read(files: impl Files, encoding: Encoding) -> Result<Self, String> {
        let kit = Kit::open(files).map_err(|error| error.to_string())?;
        let mut meshes = HashMap::new();
        let mut surface: Option<KitMaterial> = None;
        for key in kit.keys() {
            let scene = kit.scene(key, "default").map_err(|e| e.to_string())?;
            let name = key.strip_prefix(PREFIX).unwrap_or(key);
            let [part] = <[_; 1]>::try_from(scene.parts)
                .map_err(|parts| format!("{key} has {} parts, not one", parts.len()))?;
            surface.get_or_insert(part.material);
            meshes.insert(name.to_owned(), part.mesh);
        }
        let surface = surface.ok_or("the kit is empty")?;
        let map = |texture: &Option<TextureRef>| {
            let texture = texture.as_ref().ok_or("the kit's atlas is not whole")?;
            let mut data = kit
                .texture_data(texture, encoding)
                .map_err(|error| error.to_string())?;
            data.sampler.anisotropy_clamp = Some(8);
            Ok::<_, String>(data)
        };
        Ok(Self {
            color: map(&surface.base_color_texture)?,
            normal: map(&surface.normal_map_texture)?,
            packed: map(&surface.metallic_roughness_texture)?,
            surface: surface.material,
            meshes,
        })
    }

    /// Puts the shared material into the world.
    pub fn material(&self, world: &mut World) -> MaterialId {
        // One map holds occlusion, roughness and metalness.
        let packed = Some(world.add_texture(&self.packed));
        let material = StandardMaterial {
            base_color_texture: Some(world.add_texture(&self.color)),
            normal_map_texture: Some(world.add_texture(&self.normal)),
            metallic_roughness_texture: packed,
            occlusion_texture: packed,
            ..self.surface
        };
        world.add_material(&material)
    }
}

/// Reads the kit from `$SHADE_KIT`, any build of it, or from `target/shade-workshop`.
#[cfg(not(target_arch = "wasm32"))]
pub fn read(encoding: Encoding) -> Result<Release, String> {
    let folder = std::env::var_os("SHADE_KIT").map_or_else(
        || concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/shade-workshop").into(),
        std::path::PathBuf::from,
    );
    Release::read(render_engine_kits::Dir(folder), encoding)
        .map_err(|error| format!("no kit: {error}; scripts/fetch-kit.sh fetches it"))
}

/// Fetches the kit's archive from beside the page.
#[cfg(target_arch = "wasm32")]
pub async fn fetch(encoding: Encoding) -> Result<Release, String> {
    use wasm_bindgen::{JsCast, JsValue};
    use wasm_bindgen_futures::JsFuture;
    let failed = |error: JsValue| format!("the kit did not come: {error:?}");
    let window = web_sys::window().ok_or("no window")?;
    // The hash in the address keeps a cached older release away.
    let pin: serde_json::Value = serde_json::from_str(PIN).map_err(|e| e.to_string())?;
    let build = pin["tarSha256"].as_str().unwrap_or_default();
    let address = format!("shade-workshop.kit.tar?{build}");
    let answer = JsFuture::from(window.fetch_with_str(&address)).await;
    let answer: web_sys::Response = answer.map_err(failed)?.dyn_into().map_err(failed)?;
    if !answer.ok() {
        return Err(format!("the kit did not come: HTTP {}", answer.status()));
    }
    let body = JsFuture::from(answer.array_buffer().map_err(failed)?).await;
    let bytes = js_sys::Uint8Array::new(&body.map_err(failed)?).to_vec();
    Release::read(untar(&bytes)?, encoding)
}

/// The files of a plain tar archive.
#[cfg(any(target_arch = "wasm32", test))]
fn untar(tar: &[u8]) -> Result<HashMap<String, Vec<u8>>, String> {
    const DAMAGED: &str = "the kit's archive is damaged";
    let mut files = HashMap::new();
    let mut at = 0;
    while let Some(header) = tar.get(at..at + 512) {
        if header.iter().all(|byte| *byte == 0) {
            break;
        }
        let text = |from: usize, long: usize| {
            let field = &header[from..from + long];
            let end = field.iter().position(|byte| *byte == 0).unwrap_or(long);
            std::str::from_utf8(&field[..end]).map_err(|_| DAMAGED)
        };
        let size = usize::from_str_radix(text(124, 12)?.trim(), 8).map_err(|_| DAMAGED)?;
        let (name, folder) = (text(0, 100)?, text(345, 155)?);
        let name = if folder.is_empty() {
            name.to_owned()
        } else {
            format!("{folder}/{name}")
        };
        let start = at + 512;
        let bytes = start.checked_add(size).and_then(|end| tar.get(start..end));
        let bytes = bytes.ok_or(DAMAGED)?;
        if matches!(header[156], b'0' | 0) {
            files.insert(name.trim_start_matches("./").to_owned(), bytes.to_vec());
        }
        at = start + size.div_ceil(512) * 512;
    }
    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_archive_gives_its_files_back_and_a_cut_one_an_error() {
        let mut tar = vec![0; 512];
        tar[..12].copy_from_slice(b"resources/a\0");
        tar[124..136].copy_from_slice(b"00000001130\0");
        tar[156] = b'0';
        let long = vec![7; 600];
        tar.extend(&long);
        assert_eq!(untar(&tar).unwrap()["resources/a"], long);
        assert!(untar(&tar[..900]).is_err());
    }
}
