use super::BinderFileHeader;
use crate::{from_path_hash, sort::sort_unstable_dotnet};
use sb_io::{Error, Reader, Result, Writer};

/// Reads over the start of the table. Nothing in it is needed.
pub fn skip(br: &mut Reader) -> Result<()> {
    br.read_i64()?; // Hashes offset
    br.read_i32()?; // Bucket count
    br.read_u8()?; // Hash table header size (0x10)?
    br.read_u8()?; // Bucket size (8)?
    br.read_u8()?; // Hash size (8)?
    br.read_u8()?; // 0
    Ok(())
}

fn is_prime(candidate: usize) -> bool {
    candidate >= 2 && (2..).take_while(|i| i * i <= candidate).all(|i| !candidate.is_multiple_of(i))
}

pub fn write(bw: &mut Writer, files: &[BinderFileHeader]) -> Result<()> {
    let group_count = (files.len() / 7..=100_000)
        .find(|&count| is_prime(count))
        .ok_or_else(|| Error::invalid_operation("Could not determine hash group count."))?;

    let mut groups: Vec<Vec<(u32, i32)>> = vec![Vec::new(); group_count];
    for (i, file) in files.iter().enumerate() {
        let name = file.name.as_deref().ok_or_else(|| {
            Error::invalid_operation(format!("File {i} of the binder has no name, which its hash table needs."))
        })?;
        let hash = from_path_hash(name);
        groups[hash as usize % group_count].push((hash, i as i32));
    }
    for group in &mut groups {
        sort_unstable_dotnet(group, |a, b| a.0 < b.0);
    }

    bw.reserve_i64("HashesOffset")?;
    bw.write_u32(group_count as u32);
    bw.write_bytes(&[0x10, 8, 8, 0]);

    let mut index = 0;
    for group in &groups {
        bw.write_i32(group.len() as i32);
        bw.write_i32(index);
        index += group.len() as i32;
    }

    bw.fill_i64("HashesOffset", bw.position())?;
    for (hash, index) in groups.into_iter().flatten() {
        bw.write_u32(hash);
        bw.write_i32(index);
    }
    Ok(())
}
