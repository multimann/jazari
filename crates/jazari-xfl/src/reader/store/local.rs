//! Recovery of damaged `.fla` archives from their local file headers.
//!
//! Flash CC saves a `.fla` incrementally: it appends entries and rewrites the
//! central directory, which leaves orphan entries behind and, in a real file,
//! a central directory whose declared size was one record too large (other
//! ZIP readers refuse such a file). Every local header carries the entry's
//! name and method, and its sizes unless a data descriptor follows, so the
//! entries can be found by walking the headers from the start of the file,
//! as 7-Zip does. A stretch that is not a header (an orphan's garbage, the
//! old central directory) is skipped by searching for the next signature;
//! every candidate header is validated before it is trusted.

use std::io::{self, BufReader, Read, Seek, SeekFrom};

use flate2::Crc;
use flate2::bufread::DeflateDecoder;

/// Signature of a local file header.
const LOCAL_SIG: [u8; 4] = *b"PK\x03\x04";
/// Signature of a central directory file header.
const CENTRAL_SIG: [u8; 4] = *b"PK\x01\x02";
/// Size of the fixed part of a central directory file header.
const CENTRAL_LEN: u64 = 46;
/// Optional signature of a data descriptor.
const DESCRIPTOR_SIG: [u8; 4] = *b"PK\x07\x08";
/// Size of the fixed part of a local file header.
const HEADER_LEN: u64 = 30;
/// Most entries one scan returns.
const MAX_ENTRIES: usize = 200_000;
/// Longest entry name accepted (XFL names are short; garbage is not).
const MAX_NAME: usize = 4096;
/// Bytes read at a time while searching for a signature.
const SEARCH_CHUNK: usize = 64 * 1024;

/// An entry found through its local header.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LocalEntry {
    /// The entry name as stored (not normalised).
    pub name: String,
    /// Compression method: 0 (stored) or 8 (deflate).
    pub method: u16,
    /// Offset of the entry's data in the file.
    pub data_start: u64,
    /// Length of the compressed data.
    pub compressed: u64,
    /// CRC-32 of the uncompressed data, when known.
    pub crc: Option<u32>,
    /// Uncompressed size, when known.
    pub size: Option<u64>,
}

/// Every entry whose local header can be found, in file order. A name may
/// occur more than once (an older copy and a newer one). `max_bytes` bounds
/// the inflating done to size entries that use a data descriptor.
pub(crate) fn scan<R: Read + Seek>(reader: &mut R, max_bytes: u64) -> io::Result<Vec<LocalEntry>> {
    let len = reader.seek(SeekFrom::End(0))?;
    let mut out = Vec::new();
    let mut search = Search::new(LOCAL_SIG);
    let mut pos = 0u64;
    while pos.saturating_add(HEADER_LEN) <= len && out.len() < MAX_ENTRIES {
        match header_at(reader, pos, len, max_bytes)? {
            Some((entry, next)) => {
                out.push(entry);
                pos = next;
            }
            None => match search.next(reader, pos + 1, len, plausible_local)? {
                Some(found) => pos = found,
                None => break,
            },
        }
    }
    Ok(out)
}

/// The names in the central directory records from `from` to the end of the
/// file, in order: every record of the directory, including those its end
/// record leaves out when it declares too few entries.
pub(crate) fn central_names<R: Read + Seek>(reader: &mut R, from: u64) -> io::Result<Vec<String>> {
    let len = reader.seek(SeekFrom::End(0))?;
    let mut out = Vec::new();
    let mut search = Search::new(CENTRAL_SIG);
    let mut pos = from;
    while pos.saturating_add(CENTRAL_LEN) <= len && out.len() < MAX_ENTRIES {
        let mut head = [0u8; CENTRAL_LEN as usize];
        reader.seek(SeekFrom::Start(pos))?;
        reader.read_exact(&mut head)?;
        let name_len = usize::from(u16_at(&head, 28));
        let mut name = vec![0u8; name_len.min(MAX_NAME)];
        if !plausible_central(&head) || reader.read_exact(&mut name).is_err() {
            match search.next(reader, pos + 1, len, plausible_central)? {
                Some(found) => {
                    pos = found;
                    continue;
                }
                None => break,
            }
        }
        let rest = u64::from(u16_at(&head, 30)) + u64::from(u16_at(&head, 32));
        out.push(String::from_utf8_lossy(&name).into_owned());
        pos += CENTRAL_LEN + name_len as u64 + rest;
    }
    Ok(out)
}

/// Reads the data of `entry`, checking its CRC and size when they are known.
/// At most `max_bytes` are returned; a larger entry is an error.
pub(crate) fn read_entry<R: Read + Seek>(
    reader: &mut R,
    entry: &LocalEntry,
    max_bytes: u64,
) -> io::Result<Vec<u8>> {
    reader.seek(SeekFrom::Start(entry.data_start))?;
    let raw = BufReader::new(reader.take(entry.compressed));
    let mut out = Vec::new();
    match entry.method {
        0 => raw.take(max_bytes + 1).read_to_end(&mut out)?,
        8 => DeflateDecoder::new(raw)
            .take(max_bytes + 1)
            .read_to_end(&mut out)?,
        m => return Err(invalid(format!("compression method {m} is not supported"))),
    };
    if out.len() as u64 > max_bytes {
        return Err(invalid("the entry is too large".to_owned()));
    }
    if entry.size.is_some_and(|size| size != out.len() as u64) {
        return Err(invalid(
            "the entry's size does not match its header".to_owned(),
        ));
    }
    if let Some(crc) = entry.crc {
        let mut sum = Crc::new();
        sum.update(&out);
        if sum.sum() != crc {
            return Err(invalid(
                "the entry's CRC does not match its header".to_owned(),
            ));
        }
    }
    Ok(out)
}

fn invalid(message: String) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

fn u16_at(b: &[u8], i: usize) -> u16 {
    u16::from_le_bytes([b[i], b[i + 1]])
}

fn u32_at(b: &[u8], i: usize) -> u32 {
    u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]])
}

/// The entry whose header starts at `pos`, and where the next one may start;
/// `None` when no plausible header is there.
fn header_at<R: Read + Seek>(
    reader: &mut R,
    pos: u64,
    len: u64,
    max_bytes: u64,
) -> io::Result<Option<(LocalEntry, u64)>> {
    let mut head = [0u8; HEADER_LEN as usize];
    reader.seek(SeekFrom::Start(pos))?;
    if reader.read_exact(&mut head).is_err() || !plausible_local(&head) {
        return Ok(None);
    }
    let flags = u16_at(&head, 6);
    let method = u16_at(&head, 8);
    let crc = u32_at(&head, 14);
    let compressed = u64::from(u32_at(&head, 18));
    let size = u64::from(u32_at(&head, 22));
    let name_len = usize::from(u16_at(&head, 26));
    let extra_len = u64::from(u16_at(&head, 28));
    let mut name = vec![0u8; name_len];
    if reader.read_exact(&mut name).is_err() || name.contains(&0) {
        return Ok(None);
    }
    let name = match String::from_utf8(name) {
        Ok(name) => name,
        // Bit 11 promises UTF-8; without it, keep what can be read.
        Err(_) if flags & 0x800 != 0 => return Ok(None),
        Err(e) => String::from_utf8_lossy(e.as_bytes()).into_owned(),
    };
    let data_start = pos + HEADER_LEN + name_len as u64 + extra_len;
    if data_start > len {
        return Ok(None);
    }
    let descriptor = flags & 0x08 != 0;
    if !descriptor || compressed != 0 {
        // ZIP64 placeholders are not followed: XFL entries are small.
        if compressed == u64::from(u32::MAX) || data_start + compressed > len {
            return Ok(None);
        }
        let entry = LocalEntry {
            name,
            method,
            data_start,
            compressed,
            crc: (!descriptor).then_some(crc),
            size: (!descriptor).then_some(size),
        };
        return Ok(Some((entry, data_start + compressed)));
    }
    // A data descriptor follows the data, so the header holds no sizes.
    // Deflate data ends by itself: inflate it to learn its length. Stored
    // data with a descriptor cannot be delimited safely and is not
    // recovered.
    if method != 8 {
        return Ok(None);
    }
    reader.seek(SeekFrom::Start(data_start))?;
    let mut decoder = DeflateDecoder::new(BufReader::new(&mut *reader));
    let inflated = io::copy(&mut (&mut decoder).take(max_bytes + 1), &mut io::sink());
    let compressed = decoder.total_in();
    match inflated {
        Ok(n) if n <= max_bytes => {}
        _ => return Ok(None),
    }
    drop(decoder);
    let end = data_start + compressed;
    let (crc, size, next) = read_descriptor(reader, end, len)?;
    let entry = LocalEntry {
        name,
        method,
        data_start,
        compressed,
        crc,
        size,
    };
    Ok(Some((entry, next)))
}

/// The CRC and size in the data descriptor at `pos`, and the position after
/// it. Unknown values when it cannot be read.
fn read_descriptor<R: Read + Seek>(
    reader: &mut R,
    pos: u64,
    len: u64,
) -> io::Result<(Option<u32>, Option<u64>, u64)> {
    let mut d = [0u8; 16];
    reader.seek(SeekFrom::Start(pos))?;
    let n = (len.saturating_sub(pos)).min(16) as usize;
    reader.read_exact(&mut d[..n])?;
    let (at, skip) = if n >= 16 && d[..4] == DESCRIPTOR_SIG {
        (4, 16)
    } else if n >= 12 {
        (0, 12)
    } else {
        return Ok((None, None, pos));
    };
    Ok((
        Some(u32_at(&d, at)),
        Some(u64::from(u32_at(&d, at + 8))),
        pos + skip,
    ))
}

/// Whether the fixed part of a local header (or as much of it as `head`
/// holds) could start an entry this module recovers: the signature, a known
/// version, no encryption, stored or deflated data, and a name.
fn plausible_local(head: &[u8]) -> bool {
    if head.len() < HEADER_LEN as usize {
        // Too little to judge: let the full check decide.
        return head.starts_with(&LOCAL_SIG);
    }
    let version = u16_at(head, 4) & 0xFF;
    let encrypted = u16_at(head, 6) & 1 != 0;
    let method = u16_at(head, 8);
    let name_len = usize::from(u16_at(head, 26));
    head.starts_with(&LOCAL_SIG)
        && version <= 63
        && !encrypted
        && matches!(method, 0 | 8)
        && (1..=MAX_NAME).contains(&name_len)
}

/// Whether the fixed part of a central directory record (or as much of it
/// as `head` holds) has the signature and a usable name length.
fn plausible_central(head: &[u8]) -> bool {
    if head.len() < CENTRAL_LEN as usize {
        return head.starts_with(&CENTRAL_SIG);
    }
    head.starts_with(&CENTRAL_SIG) && (1..=MAX_NAME).contains(&usize::from(u16_at(head, 28)))
}

/// A forward search for a signature that keeps the stretch of the file it
/// read last. A candidate is checked on those bytes first (`plausible`), so
/// a stretch dense with false signatures (garbage, or a hostile file) is
/// searched in one pass instead of one read per candidate.
struct Search {
    sig: [u8; 4],
    /// File offset of `window[0]`.
    base: u64,
    window: Vec<u8>,
}

impl Search {
    fn new(sig: [u8; 4]) -> Self {
        Self {
            sig,
            base: 0,
            window: Vec::new(),
        }
    }

    /// The first offset at or after `from` where the signature starts and
    /// `plausible` accepts the bytes from there to the end of the window.
    fn next<R: Read + Seek>(
        &mut self,
        reader: &mut R,
        from: u64,
        len: u64,
        plausible: fn(&[u8]) -> bool,
    ) -> io::Result<Option<u64>> {
        let mut at = from;
        while at < len {
            let offset = at
                .checked_sub(self.base)
                .and_then(|o| usize::try_from(o).ok())
                .filter(|&o| o < self.window.len());
            let start = match offset {
                Some(o) => o,
                None => {
                    reader.seek(SeekFrom::Start(at))?;
                    self.base = at;
                    self.window.clear();
                    reader
                        .by_ref()
                        .take(SEARCH_CHUNK as u64)
                        .read_to_end(&mut self.window)?;
                    if self.window.is_empty() {
                        return Ok(None);
                    }
                    0
                }
            };
            let rest = &self.window[start..];
            let found = rest
                .windows(4)
                .enumerate()
                .find(|&(i, w)| w == self.sig && plausible(&rest[i..]))
                .map(|(i, _)| i);
            if let Some(i) = found {
                return Ok(Some(at + i as u64));
            }
            // Go on from the window's last 3 bytes, where a signature may
            // start, with a new window.
            let end = self.base + self.window.len() as u64;
            if end >= len {
                return Ok(None);
            }
            at = end.saturating_sub(3).max(at + 1);
            self.window.clear();
        }
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    const LIMIT: u64 = 1 << 20;

    /// A local entry as bytes: header, name and data. `descriptor` writes
    /// zero sizes in the header and a signed data descriptor after the data.
    fn local(name: &str, data: &[u8], deflate: bool, descriptor: bool) -> Vec<u8> {
        let payload = if deflate {
            let mut e = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::fast());
            std::io::Write::write_all(&mut e, data).unwrap();
            e.finish().unwrap()
        } else {
            data.to_vec()
        };
        let mut crc = Crc::new();
        crc.update(data);
        let (crc, csize, size) = (crc.sum(), payload.len() as u32, data.len() as u32);
        let mut out = Vec::new();
        out.extend_from_slice(&LOCAL_SIG);
        out.extend_from_slice(&20u16.to_le_bytes());
        let flags: u16 = 0x800 | if descriptor { 0x08 } else { 0 };
        out.extend_from_slice(&flags.to_le_bytes());
        out.extend_from_slice(&(if deflate { 8u16 } else { 0 }).to_le_bytes());
        out.extend_from_slice(&[0; 4]); // time, date
        for v in if descriptor {
            [0, 0, 0]
        } else {
            [crc, csize, size]
        } {
            out.extend_from_slice(&v.to_le_bytes());
        }
        out.extend_from_slice(&(name.len() as u16).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(name.as_bytes());
        out.extend_from_slice(&payload);
        if descriptor {
            out.extend_from_slice(&DESCRIPTOR_SIG);
            for v in [crc, csize, size] {
                out.extend_from_slice(&v.to_le_bytes());
            }
        }
        out
    }

    fn read_all(bytes: &[u8]) -> Vec<(String, Vec<u8>)> {
        let mut cursor = Cursor::new(bytes);
        let entries = scan(&mut cursor, LIMIT).unwrap();
        entries
            .iter()
            .map(|e| (e.name.clone(), read_entry(&mut cursor, e, LIMIT).unwrap()))
            .collect()
    }

    #[test]
    fn walks_stored_deflated_and_descriptor_entries() {
        let mut bytes = local("mimetype", b"application/vnd.adobe.xfl", false, false);
        bytes.extend(local("DOMDocument.xml", &[b'x'; 5000], true, false));
        bytes.extend(local("LIBRARY/a.xml", b"<DOMSymbolItem/>", true, true));
        let got = read_all(&bytes);
        let names: Vec<&str> = got.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names, ["mimetype", "DOMDocument.xml", "LIBRARY/a.xml"]);
        assert_eq!(got[1].1, vec![b'x'; 5000]);
        assert_eq!(got[2].1, b"<DOMSymbolItem/>");
    }

    #[test]
    fn garbage_between_entries_is_skipped() {
        let mut bytes = b"PK\x03\x04 not a header PK".to_vec();
        bytes.extend(local("a.xml", b"first", true, false));
        bytes.extend(b"\x00garbage, an old central directory: PK\x01\x02....".iter());
        bytes.extend(local("a.xml", b"second", true, false));
        let got = read_all(&bytes);
        assert_eq!(
            got,
            [
                ("a.xml".to_owned(), b"first".to_vec()),
                ("a.xml".to_owned(), b"second".to_vec())
            ]
        );
    }

    #[test]
    fn a_truncated_entry_is_not_recovered() {
        let mut bytes = local("a.xml", b"whole", false, false);
        let tail = local("b.xml", &[b'y'; 400], false, false);
        bytes.extend(&tail[..tail.len() - 100]);
        let got = read_all(&bytes);
        assert_eq!(got, [("a.xml".to_owned(), b"whole".to_vec())]);
    }

    #[test]
    fn corrupt_data_fails_its_crc() {
        let mut bytes = local("a.xml", b"payload", false, false);
        let last = bytes.len() - 1;
        bytes[last] ^= 0xFF;
        let mut cursor = Cursor::new(&bytes);
        let entries = scan(&mut cursor, LIMIT).unwrap();
        assert_eq!(entries.len(), 1);
        assert!(read_entry(&mut cursor, &entries[0], LIMIT).is_err());
    }

    /// A reader that counts the bytes read through it.
    struct Counting<R> {
        inner: R,
        read: u64,
    }

    impl<R: Read> Read for Counting<R> {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            let n = self.inner.read(buf)?;
            self.read += n as u64;
            Ok(n)
        }
    }

    impl<R: Seek> Seek for Counting<R> {
        fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
            self.inner.seek(pos)
        }
    }

    #[test]
    fn dense_false_signatures_are_searched_in_one_pass() {
        // 256 KiB of signatures that start nothing (a hostile file): each
        // candidate once cost a fresh 64 KiB read, seconds per megabyte.
        let mut bytes = LOCAL_SIG.repeat(32 * 1024);
        bytes.extend(CENTRAL_SIG.repeat(32 * 1024));
        bytes.extend(local("a.xml", b"x", false, false));
        let len = bytes.len() as u64;
        let mut reader = Counting {
            inner: Cursor::new(&bytes),
            read: 0,
        };
        let entries = scan(&mut reader, LIMIT).unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].name, "a.xml");
        assert!(reader.read < 2 * len, "{} bytes read of {len}", reader.read);
        reader.read = 0;
        assert!(central_names(&mut reader, 0).unwrap().is_empty());
        assert!(reader.read < 2 * len, "{} bytes read of {len}", reader.read);
    }

    #[test]
    fn signatures_across_search_chunks_are_found() {
        let mut bytes = vec![0u8; SEARCH_CHUNK - 2];
        bytes.extend(local("a.xml", b"x", false, false));
        assert_eq!(read_all(&bytes).len(), 1);
        assert!(read_all(&[]).is_empty());
        assert!(read_all(&vec![b'P'; 3 * SEARCH_CHUNK]).is_empty());
    }
}
