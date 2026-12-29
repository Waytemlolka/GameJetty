//! Steam appinfo v42. Only public display metadata. Index fields and string table:
//! https://github.com/xPaw/SteamAppInfo#shard-files-version-42
use std::{collections::BTreeMap, path::Path};

pub struct Entry {
    pub name: String,
    pub kind: u32,
    pub excluded: bool,
    pub installed_only: bool,
}
type Catalog = BTreeMap<u32, Entry>;

pub fn load(root: &Path) -> Catalog {
    let mut result = Catalog::new();
    if let Ok(files) = std::fs::read_dir(root.join("appcache/appinfo")) {
        for file in files.flatten() {
            if file
                .file_name()
                .to_str()
                .is_some_and(|s| s.starts_with("appinfo_") && s.ends_with(".vdf"))
                && let Some(data) = crate::licenses::limited(&file.path(), 64 << 20)
                && let Some(entries) = shard(&data)
            {
                result.extend(entries);
            }
        }
    }
    result
}
fn number(data: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(data.get(at..at + 4)?.try_into().ok()?))
}
fn shard(bytes: &[u8]) -> Option<Catalog> {
    if number(bytes, 0)? != 0x0756442a {
        return None;
    }
    let start = 44 + number(bytes, 20)? as usize;
    let end = start + number(bytes, 28)? as usize;
    let mut idx = bytes.get(44..start)?;
    let table = bytes.get(start..end)?;
    let data = bytes.get(end..end + number(bytes, 32)? as usize)?;
    let keys = table.split(|&v| v == 0).take(200_000).collect::<Vec<_>>();
    let mut result = Catalog::new();
    for _ in 0..number(bytes, 16)? {
        let id = number(idx, 0)?;
        let offset = number(idx, 4)? as usize;
        let size = number(idx, 8)? as usize;
        let len = 16 + number(idx, 12)? as usize;
        let item = idx.get(..len)?;
        idx = idx.get(len..)?;
        let kind = number(item, 53)?;

        let record = data.get(offset..offset + size)?;
        let (name, installed_only) = if matches!(kind, 1 | 2 | 8) {
            fields(record.get(20..)?, &keys).unwrap_or_default()
        } else {
            Default::default()
        };
        result.insert(
            id,
            Entry {
                name,
                installed_only,
                kind,
                excluded: *item.get(61)? != 0,
            },
        );
    }
    Some(result)
}
// Steam stores the display title under common and visibility under extended.
fn fields(mut data: &[u8], keys: &[&[u8]]) -> Option<(String, bool)> {
    let mut name = String::new();
    let mut installed_only = false;
    let mut path = Vec::new();
    while let Some((&tag, rest)) = data.split_first() {
        if tag == 8 {
            path.pop()?;
            if path.is_empty() {
                break;
            }
            data = rest;
            continue;
        }
        let key = *keys.get(number(rest, 0)? as usize)?;
        data = rest.get(4..)?;
        let flag = path.as_slice() == [b"appinfo".as_slice(), b"extended"]
            && key.eq_ignore_ascii_case(b"VisibleOnlyWhenInstalled");
        match tag {
            0 if path.len() < 48 => path.push(key),
            1 => {
                let n = data.iter().position(|&x| x == 0)?;
                if key == b"name"
                    && path.as_slice() == [b"appinfo".as_slice(), b"common"]
                    && n <= 1024
                {
                    name = std::str::from_utf8(&data[..n]).ok()?.trim().to_owned();
                }
                if flag {
                    installed_only = &data[..n] == b"1";
                }
                data = data.get(n + 1..)?;
            }
            2..=4 => {
                if flag && tag == 2 {
                    installed_only = number(data, 0)? != 0
                }
                data = data.get(4..)?
            }
            7 | 10 => data = data.get(8..)?,
            _ => break,
        }
    }
    Some((name, installed_only))
}

// Large packages are abbreviated in licenses_print. Accept a packageinfo v40
// list only when package ID, visible prefix and declared length all agree.
pub fn expand(data: &[u8], id: u32, prefix: &[u32], count: usize) -> Option<Vec<u32>> {
    if number(data, 0)? != 0x06565528 || count > 100_000 {
        return None;
    }
    let mut key = format!("\0{id}\0\x02packageid\0").into_bytes();
    key.extend(id.to_le_bytes());
    let start = data.windows(key.len()).position(|v| v == key)? + key.len();
    let data = data.get(start..)?;
    let pos = data.windows(8).position(|s| s == b"\0appids\0")?;
    if data[..pos].windows(11).any(|s| s == b"\x02packageid\0") {
        return None;
    }
    let mut data = data.get(pos + 8..)?;
    let mut ids = Vec::new();
    for i in 0..count {
        let key = format!("\x02{i}\0");
        data = data.strip_prefix(key.as_bytes())?;
        ids.push(number(data, 0)?);
        data = data.get(4..)?;
    }
    (data.first() == Some(&8) && ids.starts_with(prefix)).then_some(ids)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn malformed_offsets_are_rejected() {
        let mut b = [255; 48];
        b[..4].copy_from_slice(&0x0756442au32.to_le_bytes());
        assert!(shard(&b).is_none());
        assert!(shard(&[]).is_none());
    }
    #[test]
    fn visibility_flag_survives_trailing_terminator() {
        let data = b"\0\0\0\0\0\0\x01\0\0\0\x02\x02\0\0\0\x01\0\0\0\x08\x08\x08";
        assert!(
            fields(
                data,
                &[b"appinfo", b"extended", b"VisibleOnlyWhenInstalled"]
            )
            .unwrap()
            .1
        );
    }
    #[test]
    fn reads_only_common_title() {
        let data = b"\0\0\0\0\0\0\x01\0\0\0\x01\x02\0\0\0Test\0";
        assert_eq!(
            fields(data, &[b"appinfo", b"common", b"name"]),
            Some(("Test".into(), false))
        );
    }
}
