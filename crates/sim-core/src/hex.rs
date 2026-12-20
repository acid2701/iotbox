/// Parser Intel HEX (.hex) menjadi array word 16-bit little-endian untuk flash AVR.
pub fn parse_intel_hex(hex: &str, max_bytes: usize) -> Result<Vec<u16>, String> {
    let mut mem = vec![0xFFu8; max_bytes];
    let mut upper_addr: usize = 0;
    let mut highest_byte: usize = 0;
    let mut saw_eof = false;

    for (line_idx, raw_line) in hex.lines().enumerate() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        if !line.starts_with(':') {
            return Err(format!("Baris HEX {} tidak diawali ':'", line_idx + 1));
        }
        let bytes = decode_hex_bytes(&line[1..])
            .map_err(|e| format!("Baris HEX {}: {}", line_idx + 1, e))?;
        if bytes.len() < 5 {
            return Err(format!("Baris HEX {} terlalu pendek", line_idx + 1));
        }

        let count = bytes[0] as usize;
        if bytes.len() != count + 5 {
            return Err(format!("Baris HEX {} panjang byte tidak cocok", line_idx + 1));
        }

        let checksum: u8 = bytes.iter().fold(0u8, |acc, &b| acc.wrapping_add(b));
        if checksum != 0 {
            return Err(format!("Checksum HEX tidak valid di baris {}", line_idx + 1));
        }

        let addr = ((bytes[1] as usize) << 8) | (bytes[2] as usize);
        let rec_type = bytes[3];
        let data = &bytes[4..4 + count];

        match rec_type {
            0x00 => {
                let base = upper_addr + addr;
                if base + count > max_bytes {
                    return Err(format!(
                        "Ukuran program melebihi kapasitas flash ({} byte)",
                        max_bytes
                    ));
                }
                mem[base..base + count].copy_from_slice(data);
                if base + count > highest_byte {
                    highest_byte = base + count;
                }
            }
            0x01 => {
                saw_eof = true;
                break;
            }
            0x02 if count == 2 => {
                upper_addr = (((data[0] as usize) << 8) | (data[1] as usize)) << 4;
            }
            0x04 if count == 2 => {
                upper_addr = (((data[0] as usize) << 8) | (data[1] as usize)) << 16;
            }
            0x03 | 0x05 => {}
            _ => {
                return Err(format!(
                    "Tipe record HEX 0x{:02X} tidak didukung di baris {}",
                    rec_type,
                    line_idx + 1
                ));
            }
        }
    }

    if !saw_eof && highest_byte == 0 {
        return Err("Berkas HEX kosong atau tidak memiliki record data".to_string());
    }

    // Minimal alokasi sesuai ukuran program yang terisi (genap 2 byte per word)
    let word_count = ((highest_byte + 1) / 2).max(1);
    let mut words = Vec::with_capacity(word_count);
    for i in 0..word_count {
        let lo = mem[i * 2] as u16;
        let hi = mem[i * 2 + 1] as u16;
        words.push(lo | (hi << 8));
    }
    Ok(words)
}

fn decode_hex_bytes(s: &str) -> Result<Vec<u8>, String> {
    if s.len() % 2 != 0 {
        return Err("panjang karakter heksa ganjil".to_string());
    }
    let mut out = Vec::with_capacity(s.len() / 2);
    let raw = s.as_bytes();
    for pair in raw.chunks_exact(2) {
        let hi = hex_nibble(pair[0])?;
        let lo = hex_nibble(pair[1])?;
        out.push((hi << 4) | lo);
    }
    Ok(out)
}

fn hex_nibble(b: u8) -> Result<u8, String> {
    match b {
        b'0'..=b'9' => Ok(b - b'0'),
        b'a'..=b'f' => Ok(b - b'a' + 10),
        b'A'..=b'F' => Ok(b - b'A' + 10),
        _ => Err(format!("karakter heksa tidak valid '{}'", b as char)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_valid_intel_hex() {
        let sample = ":040000000C94340028\n:00000001FF\n";
        let words = parse_intel_hex(sample, 32768).expect("valid hex");
        assert_eq!(words, vec![0x940C, 0x0034]);
    }

    #[test]
    fn rejects_bad_checksum() {
        let bad = ":020000000000FF\n:00000001FF\n";
        assert!(parse_intel_hex(bad, 32768).is_err());
    }
}
