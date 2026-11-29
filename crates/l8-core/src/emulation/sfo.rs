//! Reads a PlayStation `PARAM.SFO` file: the title and category of a PS3 or PS4 game folder.
//!
//! Layout (little-endian): a 20-byte header (`\0PSF`, version, key table offset, data table offset, entry
//! count), then 16-byte index entries (key offset u16, data format u16, data length u32, max length u32,
//! data offset u32). Keys are NUL-terminated ASCII; `TITLE` and `CATEGORY` are UTF-8 strings.

use std::path::Path;

const MAGIC: &[u8; 4] = b"\0PSF";
/// Real files are a few kilobytes; a bigger one is not a PARAM.SFO.
const MAX_SIZE: u64 = 64 * 1024;

/// The fields L8Play uses.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SfoInfo {
    pub title: Option<String>,
    /// `HG`/`DG` (PS3 game), `GD` (PS3 update/patch), `gd` (PS4 game), `gp` (PS4 patch)…
    pub category: Option<String>,
}

/// Reads `path`, or `None` when it is missing or not a PARAM.SFO.
pub fn read_sfo(path: &Path) -> Option<SfoInfo> {
    let size = std::fs::metadata(path).ok()?.len();
    if size > MAX_SIZE {
        return None;
    }
    parse_sfo(&std::fs::read(path).ok()?)
}

pub fn parse_sfo(bytes: &[u8]) -> Option<SfoInfo> {
    if bytes.get(0..4)? != MAGIC {
        return None;
    }
    let u16_at = |offset: usize| bytes.get(offset..offset + 2).map(|b| u16::from_le_bytes([b[0], b[1]]) as usize);
    let u32_at =
        |offset: usize| bytes.get(offset..offset + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize);
    let key_table = u32_at(8)?;
    let data_table = u32_at(12)?;
    let count = u32_at(16)?;
    let mut info = SfoInfo::default();
    for index in 0..count.min(256) {
        let entry = 20 + index * 16;
        let key_start = key_table.checked_add(u16_at(entry)?)?;
        let length = u32_at(entry + 4)?;
        let data_start = data_table.checked_add(u32_at(entry + 12)?)?;
        let key_bytes = bytes.get(key_start..)?;
        let key_end = key_bytes.iter().position(|&byte| byte == 0)?;
        let key = std::str::from_utf8(&key_bytes[..key_end]).ok()?;
        if key != "TITLE" && key != "CATEGORY" {
            continue;
        }
        let Some(raw) = bytes.get(data_start..data_start.checked_add(length)?) else { continue };
        let text: String = String::from_utf8_lossy(raw)
            .trim_end_matches('\0')
            .chars()
            .map(|c| if c.is_control() { ' ' } else { c })
            .collect();
        let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
        if text.is_empty() {
            continue;
        }
        if key == "TITLE" {
            info.title = Some(text);
        } else {
            info.category = Some(text);
        }
    }
    Some(info)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Builds a minimal PARAM.SFO holding `pairs` (UTF-8 strings).
    pub fn build_sfo(pairs: &[(&str, &str)]) -> Vec<u8> {
        let mut keys = Vec::new();
        let mut data = Vec::new();
        let mut index = Vec::new();
        for (key, value) in pairs {
            let key_offset = keys.len() as u16;
            keys.extend_from_slice(key.as_bytes());
            keys.push(0);
            let data_offset = data.len() as u32;
            data.extend_from_slice(value.as_bytes());
            data.push(0);
            let length = value.len() as u32 + 1;
            index.extend_from_slice(&key_offset.to_le_bytes());
            index.extend_from_slice(&0x0204u16.to_le_bytes());
            index.extend_from_slice(&length.to_le_bytes());
            index.extend_from_slice(&length.to_le_bytes());
            index.extend_from_slice(&data_offset.to_le_bytes());
        }
        let key_table = 20 + index.len() as u32;
        let data_table = key_table + keys.len() as u32;
        let mut bytes = MAGIC.to_vec();
        bytes.extend_from_slice(&0x0101u32.to_le_bytes());
        bytes.extend_from_slice(&key_table.to_le_bytes());
        bytes.extend_from_slice(&data_table.to_le_bytes());
        bytes.extend_from_slice(&(pairs.len() as u32).to_le_bytes());
        bytes.extend(index);
        bytes.extend(keys);
        bytes.extend(data);
        bytes
    }

    #[test]
    fn reads_the_title_and_category() {
        let bytes = build_sfo(&[("APP_VER", "01.00"), ("CATEGORY", "gd"), ("TITLE", "Bloodborne\u{2122}\n")]);
        let info = parse_sfo(&bytes);
        assert_eq!(info, Some(SfoInfo { title: Some("Bloodborne\u{2122}".into()), category: Some("gd".into()) }));
    }

    #[test]
    fn rejects_other_files_and_survives_bad_offsets() {
        assert_eq!(parse_sfo(b"not an sfo"), None);
        let mut bytes = build_sfo(&[("TITLE", "Game")]);
        bytes[12] = 0xFF; // data table far past the end
        assert_eq!(parse_sfo(&bytes), Some(SfoInfo::default()));
    }
}
