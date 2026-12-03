//! Finding the bytecode in an executable, on fake ELF and Mach-O files:
//! the layout logic, without running `codesign` (the CLI tests build a
//! real executable on the host).

use super::{cover_payload, payload, payload_end, payload_range, TRAILER_MAGIC};

/// The start of an ELF file: its magic, then nothing that matters here.
fn elf(length: usize) -> Vec<u8> {
    let mut bytes = b"\x7fELF\x02\x01\x01".to_vec();
    bytes.resize(length, 0xaa);
    bytes
}

/// A 64-bit Mach-O file of `length` bytes with two load commands: the
/// `__LINKEDIT` segment, from `linkedit` to the end, and, when given, a
/// code signature at `signature`.
fn mach_o(length: usize, linkedit: u64, signature: Option<u32>) -> Vec<u8> {
    let mut bytes = Vec::new();
    let commands = 1 + signature.is_some() as u32;
    for word in [0xfeed_facfu32, 0x0100_000c, 0, 2, commands, 0, 0, 0] {
        bytes.extend_from_slice(&word.to_le_bytes());
    }
    // LC_SEGMENT_64, 72 bytes: name, vmaddr, vmsize, fileoff, filesize,
    // then protections, section count and flags.
    bytes.extend_from_slice(&0x19u32.to_le_bytes());
    bytes.extend_from_slice(&72u32.to_le_bytes());
    bytes.extend_from_slice(b"__LINKEDIT\0\0\0\0\0\0");
    let file_size = length as u64 - linkedit;
    for word in [0x1_0000_8000u64, 0x4000, linkedit, file_size] {
        bytes.extend_from_slice(&word.to_le_bytes());
    }
    bytes.extend_from_slice(&[0; 16]);
    if let Some(offset) = signature {
        // LC_CODE_SIGNATURE, 16 bytes: dataoff, datasize.
        for word in [0x1du32, 16, offset, length as u32 - offset] {
            bytes.extend_from_slice(&word.to_le_bytes());
        }
    }
    bytes.resize(length, 0xbb);
    bytes
}

fn trailer_before(bytes: &[u8], end: u64) -> [u8; 16] {
    bytes[end as usize - 16..end as usize].try_into().unwrap()
}

#[test]
fn an_elf_executable_ends_with_its_trailer() {
    let mut file = elf(1001);
    let bytecode = b"BAZZCODE and the rest".to_vec();
    file.extend(payload(file.len(), &bytecode));
    assert_eq!(file.len() % 16, 0);
    let end = payload_end(&file[..64], file.len() as u64);
    assert_eq!(end, file.len() as u64);
    let range = payload_range(end, &trailer_before(&file, end)).expect("a trailer");
    assert_eq!(
        &file[range.start as usize..range.end as usize],
        bytecode.as_slice()
    );
}

#[test]
fn a_signed_mach_o_executable_has_its_trailer_before_the_signature() {
    let bytecode = vec![7u8; 300];
    let mut file = mach_o(4096, 1024, None);
    file.extend(payload(file.len(), &bytecode));
    let signature = file.len() as u32;
    // What `codesign --sign -` leaves: a signature after the trailer, and
    // a load command that points at it.
    let mut signed = mach_o(signature as usize + 500, 1024, Some(signature));
    signed[200..signature as usize].copy_from_slice(&file[200..]);
    let end = payload_end(&signed, signed.len() as u64);
    assert_eq!(end, signature as u64);
    let range = payload_range(end, &trailer_before(&signed, end)).expect("a trailer");
    assert_eq!(
        &signed[range.start as usize..range.end as usize],
        bytecode.as_slice()
    );
}

#[test]
fn plain_bazz_has_no_trailer() {
    let file = elf(4096);
    let end = payload_end(&file, file.len() as u64);
    assert_eq!(payload_range(end, &trailer_before(&file, end)), None);
    let file = mach_o(4096, 1024, Some(3000));
    let end = payload_end(&file, file.len() as u64);
    assert_eq!(end, 3000);
    assert_eq!(payload_range(end, &trailer_before(&file, end)), None);
}

#[test]
fn a_trailer_that_names_more_bytes_than_there_are_is_no_trailer() {
    let mut trailer = [0u8; 16];
    trailer[..8].copy_from_slice(&1000u64.to_le_bytes());
    trailer[8..].copy_from_slice(TRAILER_MAGIC);
    assert_eq!(payload_range(500, &trailer), None);
    assert_eq!(payload_range(1016, &trailer), Some(0..1000));
}

#[test]
fn the_linkedit_segment_grows_to_cover_the_payload() {
    let mut file = mach_o(40_000, 32_768, None);
    file.extend(payload(file.len(), &[1; 100_000]));
    cover_payload(&mut file).expect("a __LINKEDIT segment");
    let field = |at: usize| u64::from_le_bytes(file[at..at + 8].try_into().unwrap());
    let segment = 32;
    assert_eq!(field(segment + 40), 32_768, "fileoff stays");
    assert_eq!(field(segment + 48), file.len() as u64 - 32_768, "filesize");
    assert_eq!(
        field(segment + 32) % (16 * 1024),
        0,
        "vmsize is whole pages"
    );
    assert!(field(segment + 32) >= field(segment + 48));
}

#[test]
fn a_file_without_linkedit_cannot_be_covered() {
    let mut file = elf(100);
    assert!(cover_payload(&mut file).is_err());
}
