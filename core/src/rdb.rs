//! Rigid disk blocks: the partition table of an Amiga hard disc.

/// Blocks to a cylinder of the table's own making.
const FRONT: usize = 64;

fn checksum(b: &mut [u8]) {
    b[8..12].fill(0);
    let n = u32::from_be_bytes(b[4..8].try_into().unwrap()) as usize;
    let s = b[..n * 4].chunks(4).fold(0u32, |s, c| s.wrapping_add(u32::from_be_bytes(c.try_into().unwrap())));
    b[8..12].copy_from_slice(&s.wrapping_neg().to_be_bytes());
}

/// A table for one bootable partition of so many blocks, which starts straight after it: 32 blocks to a cylinder.
pub fn table(blocks: u64, kind: u32) -> Vec<u8> {
    let cylinders = (blocks / 32) as u32;
    let mut out = vec![0u8; FRONT * 512];
    let none = u32::MAX;
    let first = (FRONT / 32) as u32;
    let put = |b: &mut [u8], i: usize, v: u32| b[i * 4..i * 4 + 4].copy_from_slice(&v.to_be_bytes());
    {
        let b = &mut out[..512];
        b[..4].copy_from_slice(b"RDSK");
        for (i, v) in [(1, 64), (3, 7), (4, 512), (5, 0x17), (6, none), (7, 1), (8, none), (9, none), (16, cylinders + first), (17, 32), (18, 1), (19, 1), (20, cylinders + first), (32, 0), (33, FRONT as u32 - 1), (34, first), (35, cylinders + first - 1), (36, 32), (38, 1)] {
            put(b, i, v);
        }
        for i in 10..16 {
            put(b, i, none);
        }
        b[160..168].copy_from_slice(b"MacAmiga");
        b[168..184].copy_from_slice(b"Hard disc       ");
        b[184..188].copy_from_slice(b"1.0 ");
        checksum(b);
    }
    let b = &mut out[512..1024];
    b[..4].copy_from_slice(b"PART");
    for (i, v) in [(1, 64), (3, 7), (4, none), (5, 1)] {
        put(b, i, v);
    }
    b[36..40].copy_from_slice(&[3, b'D', b'H', b'0']);
    // The environment: 16 longs of it, and 128 to a block.
    for (i, v) in [(0, 16), (1, 128), (3, 1), (4, 1), (5, 32), (6, 2), (9, first), (10, cylinders + first - 1), (11, 30), (13, 0x1FE00), (14, 0x7FFF_FFFE), (15, 0), (16, kind)] {
        put(b, 32 + i, v);
    }
    checksum(b);
    out
}
