//! Mounted local filesystem capacity; no remote mount traversal by default.

use std::collections::BTreeMap;

#[cfg(target_os = "linux")]
use {
    copperlid_core::io_metrics::{FilesystemCapacity, VolumeInfo},
    std::{ffi::OsStr, fs, io, os::unix::ffi::OsStrExt},
};

/// Linux mountinfo encodes space, tab, newline and backslash as octal escapes.
fn decode_mount(input: &[u8]) -> Option<Vec<u8>> {
    let mut output = Vec::with_capacity(input.len());
    let mut offset = 0;
    while offset < input.len() {
        if input[offset] == b'\\' {
            let escape = input.get(offset + 1..offset + 4)?;
            output.push(match escape {
                b"040" => b' ',
                b"011" => b'\t',
                b"012" => b'\n',
                b"134" => b'\\',
                _ => return None,
            });
            offset += 4;
        } else {
            output.push(input[offset]);
            offset += 1;
        }
    }
    if output.first() != Some(&b'/') || output.contains(&0) {
        return None;
    }
    Some(output)
}

fn local_type(kind: &str) -> bool {
    matches!(
        kind,
        "ext2"
            | "ext3"
            | "ext4"
            | "xfs"
            | "btrfs"
            | "f2fs"
            | "vfat"
            | "exfat"
            | "ntfs3"
            | "tmpfs"
            | "squashfs"
            | "erofs"
    )
}

/// Retain only unambiguous mount paths, including unsupported types until filtering.
fn parse_mountinfo(input: &[u8]) -> BTreeMap<Vec<u8>, Option<String>> {
    let mut mounts = BTreeMap::new();
    for line in input.split(|&byte| byte == b'\n') {
        let fields: Vec<_> = line.split(|&byte| byte == b' ').collect();
        let Some(separator) = fields.iter().position(|field| *field == b"-") else {
            continue;
        };
        if separator < 6 {
            continue;
        }
        let Some(path) = fields.get(4).and_then(|field| decode_mount(field)) else {
            continue;
        };
        let kind = fields
            .get(separator + 1)
            .and_then(|field| std::str::from_utf8(field).ok());
        let kind = kind.filter(|kind| local_type(kind)).map(str::to_owned);
        mounts
            .entry(path)
            .and_modify(|value| *value = None)
            .or_insert(kind);
    }
    mounts
}

#[cfg(target_os = "linux")]
pub(crate) fn collect() -> io::Result<Vec<VolumeInfo>> {
    let mounts = parse_mountinfo(&fs::read("/proc/self/mountinfo")?);
    Ok(mounts
        .into_iter()
        .filter_map(|(path, kind)| {
            let filesystem = kind?;
            // Preserve raw pathname bytes for the system call; lossy text is display only.
            let capacity = rustix::fs::statvfs(OsStr::from_bytes(&path))
                .ok()
                .and_then(|stat| {
                    FilesystemCapacity::from_blocks(
                        stat.f_blocks,
                        stat.f_bfree,
                        stat.f_bavail,
                        stat.f_frsize,
                    )
                });
            Some(VolumeInfo {
                mount_point: String::from_utf8_lossy(&path).into_owned(),
                filesystem,
                capacity,
            })
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_mountinfo_paths_without_shell_interpretation() {
        assert_eq!(
            decode_mount(b"/a\\040b\\134c\\011d\\012e"),
            Some(b"/a b\\c\td\ne".to_vec())
        );
        assert!(decode_mount(b"/bad\\999").is_none());
        assert!(decode_mount(b"relative").is_none());
        assert!(decode_mount(b"/bad\\").is_none());
    }

    #[test]
    fn filters_network_and_ambiguous_mounts() {
        let input = b"1 0 8:1 / / rw - ext4 /dev/sda1 rw\n2 1 0:2 / /remote rw - nfs server:/ rw\n3 1 8:2 / /dup rw - ext4 /dev/sda2 rw\n4 1 0:3 / /dup rw - tmpfs tmpfs rw\n5 1 0:4 / /a\\040b rw shared:1 - tmpfs tmpfs rw\n";
        let mounts = parse_mountinfo(input);
        assert_eq!(
            mounts.get(b"/".as_slice()).unwrap().as_deref(),
            Some("ext4")
        );
        assert_eq!(mounts.get(b"/remote".as_slice()), Some(&None));
        assert_eq!(mounts.get(b"/dup".as_slice()), Some(&None));
        assert_eq!(
            mounts.get(b"/a b".as_slice()).unwrap().as_deref(),
            Some("tmpfs")
        );
    }
}
