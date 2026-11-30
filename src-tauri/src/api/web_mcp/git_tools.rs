use super::{
    project_files,
    tools::{number, Arguments, Target, ToolResult, DENIED},
};
use serde_json::{json, Value};
use sha1::{Digest, Sha1};
use sha2::Sha256;
use std::{collections::BTreeSet, path::Path};

const MAX_INDEX_BYTES: u64 = 8 * 1024 * 1024;
const UNAVAILABLE: (&str, &str) = ("unavailable", "本地 Git 索引不可用或格式不受支持");

pub(super) fn list_tracked(target: &Target<'_>, args: &Arguments) -> ToolResult {
    let filter = args
        .get("path")
        .and_then(Value::as_str)
        .map(project_files::relative)
        .transpose()
        .map_err(|_| DENIED)?;
    let scope = Path::new(target.scope);
    let query = args
        .get("query")
        .and_then(Value::as_str)
        .map(str::to_lowercase);
    let depth = number(args.get("depth"), usize::MAX);
    let index = project_files::read_bytes(target.project_root, ".git/index", MAX_INDEX_BYTES)
        .map_err(|_| UNAVAILABLE)?;
    let names = index_paths(&index).ok_or(UNAVAILABLE)?;
    let entries = names
        .into_iter()
        .filter_map(|path| {
            let path = std::str::from_utf8(&path).ok()?;
            if path.contains('\\') {
                return None;
            }
            let path = project_files::relative(path).ok()?;
            let within_grant = path.strip_prefix(scope).ok()?;
            let within_filter = match &filter {
                Some(filter) => within_grant.strip_prefix(filter).ok()?,
                None => within_grant,
            };
            if within_grant.as_os_str().is_empty() || within_filter.components().count() > depth {
                return None;
            }
            let text = within_grant.to_str()?.replace('\\', "/");
            query
                .as_ref()
                .is_none_or(|query| text.to_lowercase().contains(query))
                .then_some(text)
        })
        .collect::<BTreeSet<_>>();
    let offset = number(args.get("offset"), 0);
    let limit = number(args.get("limit"), 200);
    let count = entries.len();
    let next_offset = (offset + limit < count).then_some(offset + limit);
    let page = entries
        .into_iter()
        .skip(offset)
        .take(limit)
        .collect::<Vec<_>>();
    Ok(json!({
        "project":target.id,"source":"git_index","entries":page,
        "returned":page.len(),"total_entries":count,"offset":offset,
        "next_offset":next_offset,"truncated":next_offset.is_some()
    }))
}

fn index_paths(index: &[u8]) -> Option<Vec<Vec<u8>>> {
    let (data, hash_size) = checked_index(index)?;
    if data.get(..4)? != b"DIRC" {
        return None;
    }
    let version = uint(data.get(4..8)?)? as usize;
    if !(2..=4).contains(&version) {
        return None;
    }
    let count = uint(data.get(8..12)?)? as usize;
    let mut cursor = 12;
    let mut previous = Vec::new();
    let mut paths = Vec::new();
    let mut decoded_bytes = 0;
    for _ in 0..count {
        let start = cursor;
        let flags_offset = start + 40 + hash_size;
        let flags = u16::from_be_bytes(data.get(flags_offset..flags_offset + 2)?.try_into().ok()?);
        cursor = flags_offset + 2;
        if flags & 0x4000 != 0 {
            if version == 2 {
                return None;
            }
            cursor += 2;
        }
        let prefix_length = if version == 4 {
            let removed = decode_removal(data, &mut cursor)?;
            previous.len().checked_sub(removed)?
        } else {
            0
        };
        let end = data
            .get(cursor..)?
            .iter()
            .take(1025)
            .position(|byte| *byte == 0)?;
        let mut name = previous.get(..prefix_length)?.to_vec();
        name.extend_from_slice(data.get(cursor..cursor + end)?);
        if name.is_empty() || name.len() > 1024 {
            return None;
        }
        decoded_bytes += name.len();
        if decoded_bytes as u64 > MAX_INDEX_BYTES * 2 {
            return None;
        }
        cursor += end + 1;
        if version < 4 {
            cursor = start + (cursor - start).next_multiple_of(8);
        }
        previous.clone_from(&name);
        paths.push(name);
    }
    while cursor < data.len() {
        let signature = data.get(cursor..cursor + 4)?;
        let size = uint(data.get(cursor + 4..cursor + 8)?)? as usize;
        // 小写签名表示必需扩展。分离索引和稀疏索引需要其他数据源。
        if !signature[0].is_ascii_uppercase() {
            return None;
        }
        cursor = cursor.checked_add(8)?.checked_add(size)?;
    }
    (cursor == data.len()).then_some(paths)
}

fn checked_index(index: &[u8]) -> Option<(&[u8], usize)> {
    for hash_size in [20, 32] {
        let split = match index.len().checked_sub(hash_size) {
            Some(split) if split >= 12 => split,
            _ => continue,
        };
        let (data, checksum) = index.split_at(split);
        let valid = if hash_size == 20 {
            Sha1::digest(data).as_slice() == checksum
        } else {
            Sha256::digest(data).as_slice() == checksum
        };
        if valid {
            return Some((data, hash_size));
        }
    }
    None
}

fn decode_removal(data: &[u8], cursor: &mut usize) -> Option<usize> {
    let mut result = 0usize;
    for _ in 0..3 {
        let byte = *data.get(*cursor)?;
        *cursor += 1;
        result = (result << 7) | usize::from(byte & 0x7f);
        if byte & 0x80 == 0 {
            return Some(result);
        }
        result += 1;
    }
    None
}

fn uint(bytes: &[u8]) -> Option<u32> {
    Some(u32::from_be_bytes(bytes.try_into().ok()?))
}
