//! What is on the partitions that a system does not open: the name of the file
//! system from its first blocks, or at least the kind from the partition table.
use serde::{Deserialize, Serialize};

/// A partition without a drive letter or mount point.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Partition {
    /// `ext4`, `btrfs`, or just `Linux` when nothing better is known.
    pub fs: String,
    pub size: u64,
    #[serde(default)]
    pub label: String,
}
/// How much of the start of a partition `detect` wants to see.
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
pub const HEAD: usize = 0x1_1000;

/// The file system by the signature in its first blocks.
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
pub fn detect(b: &[u8]) -> Option<&'static str> {
    let has = |at: usize, what: &[u8]| b.get(at..at + what.len()) == Some(what);
    let word = |at: usize| {
        let v = b.get(at..at + 4)?;
        Some(u32::from_le_bytes(v.try_into().ok()?))
    };
    Some(if has(0, b"LUKS\xba\xbe") {
        "LUKS"
    } else if has(3, b"-FVE-FS-") {
        "BitLocker"
    } else if has(3, b"NTFS    ") {
        "NTFS"
    } else if has(3, b"EXFAT   ") {
        "exFAT"
    } else if has(3, b"\0\0\0\0ReFS") || has(0, b"\0\0\0ReFS") {
        "ReFS"
    } else if has(82, b"FAT32") {
        "FAT32"
    } else if has(54, b"FAT16") {
        "FAT16"
    } else if has(54, b"FAT12") {
        "FAT12"
    } else if has(0x438, &[0x53, 0xef]) {
        // Extents, 64 bits or flexible groups came with ext4, a journal with ext3.
        if word(0x460)? & 0x2c0 != 0 {
            "ext4"
        } else if word(0x45c)? & 4 != 0 {
            "ext3"
        } else {
            "ext2"
        }
    } else if has(0x1_0040, b"_BHRfS_M") {
        "btrfs"
    } else if has(0, b"XFSB") {
        "XFS"
    } else if has(0x400, &[0x10, 0x20, 0xf5, 0xf2]) {
        "F2FS"
    } else if has(0x200, b"LABELONE") {
        "LVM"
    } else if has(0xff6, b"SWAPSPACE2") {
        "swap"
    } else if has(32, b"NXSB") {
        "APFS"
    } else if has(0x400, b"H+") || has(0x400, b"HX") {
        "HFS+"
    } else if has(0, b"hsqs") {
        "SquashFS"
    } else if has(0x8001, b"CD001") {
        "ISO 9660"
    } else {
        return None;
    })
}
/// The names that lsblk uses, as people write them.
#[cfg_attr(not(any(target_os = "linux", test)), allow(dead_code))]
pub fn spelled(fs: &str) -> &str {
    match fs {
        "vfat" => "FAT32",
        "ntfs" | "ntfs3" => "NTFS",
        "exfat" => "exFAT",
        "xfs" => "XFS",
        "f2fs" => "F2FS",
        "crypto_LUKS" => "LUKS",
        "LVM2_member" => "LVM",
        "linux_raid_member" => "RAID",
        "zfs_member" => "ZFS",
        "apfs" => "APFS",
        "hfsplus" => "HFS+",
        "iso9660" => "ISO 9660",
        "udf" => "UDF",
        "squashfs" => "SquashFS",
        other => other,
    }
}
/// One entry of a partition table, as Windows reports it.
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
#[derive(Debug, PartialEq)]
pub struct Entry {
    pub number: u32,
    pub start: u64,
    pub size: u64,
    /// The kind from the table. Empty for ordinary data.
    pub kind: &'static str,
}
/// The answer to IOCTL_DISK_GET_DRIVE_LAYOUT_EX, without entries that hold
/// nothing of the user.
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
pub fn layout(b: &[u8]) -> Vec<Entry> {
    let word = |at: usize| Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?));
    let long = |at: usize| Some(u64::from_le_bytes(b.get(at..at + 8)?.try_into().ok()?));
    let count = word(4).unwrap_or(0).min(128) as usize;
    let entry = |i: usize| {
        let at = 48 + i * 144;
        let kind = match word(at)? {
            0 => mbr(*b.get(at + 32)?)?,
            1 => gpt(b.get(at + 32..at + 48)?)?,
            _ => return None,
        };
        let size = long(at + 16).filter(|s| *s > 0)?;
        Some(Entry {
            number: word(at + 24)?,
            start: long(at + 8)?,
            size,
            kind,
        })
    };
    (0..count).filter_map(entry).collect()
}
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
fn mbr(kind: u8) -> Option<&'static str> {
    Some(match kind {
        // Empty, extended, and the stand-in for a GPT.
        0 | 5 | 0xf | 0xee => return None,
        0xb | 0xc => "FAT32",
        0x82 => "swap",
        0x83 => "Linux",
        0x8e => "LVM",
        0xfd => "RAID",
        0xaf => "HFS+",
        0xef => "EFI",
        0xa5 | 0xa6 | 0xa9 => "BSD",
        _ => "",
    })
}
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
fn gpt(guid: &[u8]) -> Option<&'static str> {
    // The first field is enough to tell the known kinds apart.
    let first = u32::from_le_bytes(guid.get(..4)?.try_into().ok()?);
    Some(match first {
        // Unused, and the reserve of Windows that has no content.
        0 | 0xe3c9_e316 => return None,
        0xc12a_7328 => "EFI",
        0x0fc6_3daf | 0x4f68_bce3 | 0x4447_9540 | 0x933a_c7e1 | 0xb921_b045 => "Linux",
        0x0657_fd6d => "swap",
        0xe6d6_d379 => "LVM",
        0xca7d_7ccb => "LUKS",
        0xa19d_880f => "RAID",
        0x4846_5300 => "HFS+",
        0x7c34_57ef => "APFS",
        0xde94_bba4 => "Windows RE",
        _ => "",
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn file_systems_are_known_by_their_first_blocks() {
        let with = |marks: &[(usize, &[u8])]| {
            let mut b = vec![0; HEAD];
            for (at, what) in marks {
                b[*at..at + what.len()].copy_from_slice(what)
            }
            detect(&b)
        };
        let ext: (usize, &[u8]) = (0x438, &[0x53, 0xef]);
        assert_eq!(with(&[ext, (0x460, &[0xc2, 2])]), Some("ext4"));
        assert_eq!(with(&[ext, (0x45c, &[4])]), Some("ext3"));
        assert_eq!(with(&[ext]), Some("ext2"));
        assert_eq!(with(&[(0x1_0040, b"_BHRfS_M")]), Some("btrfs"));
        assert_eq!(with(&[(3, b"EXFAT   ")]), Some("exFAT"));
        assert_eq!(with(&[(82, b"FAT32   ")]), Some("FAT32"));
        assert_eq!(with(&[(32, b"NXSB")]), Some("APFS"));
        assert_eq!(with(&[]), None);
        // A short read is no reason to fall over.
        assert_eq!(detect(&[]), None);
        assert_eq!(spelled("crypto_LUKS"), "LUKS");
        assert_eq!(spelled("ext4"), "ext4");
    }
    #[test]
    fn partition_tables_of_windows_give_the_kind() {
        let entry = |style: u32, number: u32, size: u64, kind: &[u8]| {
            let mut b = vec![0; 144];
            b[..4].copy_from_slice(&style.to_le_bytes());
            b[8..16].copy_from_slice(&1_048_576_u64.to_le_bytes());
            b[16..24].copy_from_slice(&size.to_le_bytes());
            b[24..28].copy_from_slice(&number.to_le_bytes());
            b[32..32 + kind.len()].copy_from_slice(kind);
            b
        };
        let table = |all: &[Vec<u8>]| {
            let mut b = vec![0; 48];
            b[4..8].copy_from_slice(&(all.len() as u32).to_le_bytes());
            b.extend(all.concat());
            layout(&b)
        };
        let guid = 0x0fc6_3daf_u32.to_le_bytes();
        let gpt = table(&[
            entry(1, 1, 500, &0xc12a_7328_u32.to_le_bytes()),
            entry(1, 2, 16, &0xe3c9_e316_u32.to_le_bytes()),
            entry(1, 3, 900, &guid),
        ]);
        let kinds: Vec<_> = gpt.iter().map(|e| (e.number, e.kind)).collect();
        assert_eq!(kinds, [(1, "EFI"), (3, "Linux")]);
        assert_eq!((gpt[1].start, gpt[1].size), (1_048_576, 900));
        let mbr = table(&[
            entry(0, 1, 9, &[7]),
            entry(0, 2, 9, &[0x83]),
            entry(0, 0, 0, &[0]),
        ]);
        let kinds: Vec<_> = mbr.iter().map(|e| e.kind).collect();
        assert_eq!(kinds, ["", "Linux"]);
        assert!(layout(&[]).is_empty() && layout(&[1; 60]).is_empty());
    }
}
