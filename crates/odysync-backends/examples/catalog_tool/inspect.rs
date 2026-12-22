//! Reading what an installer is, without running it.

use std::io::Read;

/// The text each installer technology leaves in its own program.
///
/// Whichever comes first in the file is what the file is: an installer may
/// carry another one inside, never in front of itself.
const MARKS: [(&[u8], &str); 4] = [
    (b".wixburn", "burn"),
    (b"Nullsoft.NSIS.exehead", "nsis"),
    (b"NullsoftInst", "nsis"),
    (b"JR.Inno.Setup", "inno"),
];

/// An OLE compound file, which is what a Windows Installer package is.
const OLE: [u8; 8] = [0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1];

/// `msi`, `nsis`, `inno`, `burn` or `other`. Reads in pieces of 64 KB.
pub fn kind_of(mut file: impl Read) -> std::io::Result<&'static str> {
    const PIECE: usize = 64 * 1024;
    let longest = MARKS.iter().map(|(m, _)| m.len()).max().unwrap_or(1);
    // The tail of one piece is kept in front of the next, so that a mark
    // lying across the border is still found.
    let mut buf: Vec<u8> = Vec::with_capacity(PIECE + longest);
    let mut first = true;
    loop {
        let kept = buf.len();
        file.by_ref().take(PIECE as u64).read_to_end(&mut buf)?;
        if buf.len() == kept {
            return Ok("other");
        }
        if first && buf.starts_with(&OLE) {
            return Ok("msi");
        }
        first = false;
        let hit = MARKS
            .iter()
            .filter_map(|(mark, kind)| {
                let at = buf.windows(mark.len()).position(|w| w == *mark)?;
                Some((at, *kind))
            })
            .min_by_key(|(at, _)| *at);
        if let Some((_, kind)) = hit {
            return Ok(kind);
        }
        let keep_from = buf.len().saturating_sub(longest - 1);
        buf.drain(..keep_from);
    }
}
