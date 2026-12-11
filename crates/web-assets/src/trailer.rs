use crate::{BundleError, error::ensure};
use bytes::Bytes;
use sha2::{Digest, Sha256};
use std::io::{Read, Seek, SeekFrom};

pub(super) fn read(input: &mut (impl Read + Seek)) -> Result<Bytes, BundleError> {
    const FOOTER: usize = 48;
    let end = input.seek(SeekFrom::End(-(FOOTER as i64)))?;
    let mut footer = [0; FOOTER];
    input.read_exact(&mut footer)?;
    ensure(&footer[..8] == b"FCWEBUI1", "unknown standalone web footer")?;
    let size = u64::from_le_bytes(footer[8..16].try_into()?);
    ensure(
        size != 0 && size <= super::archive::MAX_ARCHIVE as u64 && size < end,
        "invalid standalone web bundle size",
    )?;
    input.seek(SeekFrom::Start(end - size))?;
    let mut bytes = vec![0; usize::try_from(size)?];
    input.read_exact(&mut bytes)?;
    ensure(
        Sha256::digest(&bytes)[..] == footer[16..],
        "standalone web bundle checksum mismatch",
    )?;
    Ok(Bytes::from(bytes))
}
