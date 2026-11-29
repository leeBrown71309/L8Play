//! Tells a GameCube disc from a Wii disc: both use `.iso`, `.rvz`, `.gcz`… so the file type is not enough.
//!
//! - Plain disc images carry a magic word: Wii `0x5D1C9EA3` at offset 0x18, GameCube `0xC2339F3D` at 0x1C.
//! - RVZ and WIA images store the disc type (1 = GameCube, 2 = Wii) right after their 0x48-byte first header.
//! - GCZ images store a sub-type (0 = GameCube, 1 = Wii) at offset 4.
//! - WBFS and WAD only exist for the Wii.

use std::io::Read;
use std::path::Path;

use crate::emulation::systems::GameSystem;

const WII_MAGIC: [u8; 4] = [0x5D, 0x1C, 0x9E, 0xA3];
const GAMECUBE_MAGIC: [u8; 4] = [0xC2, 0x33, 0x9F, 0x3D];

/// The system of a Dolphin game file, `None` when it cannot be told (the caller picks a default).
pub fn nintendo_disc_system(path: &Path) -> Option<GameSystem> {
    let extension = path.extension()?.to_string_lossy().to_lowercase();
    match extension.as_str() {
        "wbfs" | "wad" => return Some(GameSystem::Wii),
        "gcm" | "dol" => return Some(GameSystem::GameCube),
        _ => {}
    }
    let mut header = [0u8; 0x4C];
    let mut file = std::fs::File::open(path).ok()?;
    let read = file.read(&mut header).ok()?;
    system_from_header(&extension, &header[..read])
}

fn system_from_header(extension: &str, header: &[u8]) -> Option<GameSystem> {
    let word = |offset: usize| header.get(offset..offset + 4).map(|b| [b[0], b[1], b[2], b[3]]);
    match extension {
        "rvz" | "wia" => match word(0x48).map(u32::from_be_bytes)? {
            1 => Some(GameSystem::GameCube),
            2 => Some(GameSystem::Wii),
            _ => None,
        },
        "gcz" => match word(4).map(u32::from_le_bytes)? {
            0 => Some(GameSystem::GameCube),
            1 => Some(GameSystem::Wii),
            _ => None,
        },
        _ => {
            if word(0x18) == Some(WII_MAGIC) {
                Some(GameSystem::Wii)
            } else if word(0x1C) == Some(GAMECUBE_MAGIC) {
                Some(GameSystem::GameCube)
            } else {
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_each_image_kind() {
        let mut iso = vec![0u8; 0x4C];
        iso[0x18..0x1C].copy_from_slice(&WII_MAGIC);
        assert_eq!(system_from_header("iso", &iso), Some(GameSystem::Wii));
        let mut iso = vec![0u8; 0x4C];
        iso[0x1C..0x20].copy_from_slice(&GAMECUBE_MAGIC);
        assert_eq!(system_from_header("iso", &iso), Some(GameSystem::GameCube));

        let mut rvz = vec![0u8; 0x4C];
        rvz[0x48..0x4C].copy_from_slice(&2u32.to_be_bytes());
        assert_eq!(system_from_header("rvz", &rvz), Some(GameSystem::Wii));
        let mut gcz = vec![0u8; 0x4C];
        gcz[4..8].copy_from_slice(&0u32.to_le_bytes());
        assert_eq!(system_from_header("gcz", &gcz), Some(GameSystem::GameCube));

        assert_eq!(system_from_header("iso", &[0u8; 8]), None);
    }
}
