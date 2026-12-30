//! Bounded, read-only inspector for a deliberately narrow Debian payload tar grammar.
//! Build with `rustc --edition 2024 -O scripts/linux-mobile/librem_deb_member.rs -o <reader>`.
use std::fs::File;
use std::io::{self, Read};
use std::process::{Command, Stdio};

const LIMIT: u64 = 256 * 1024 * 1024;
const MAX_PAYLOAD: u64 = 128 * 1024 * 1024;
const MAX_MEMBERS: usize = 4096;
const EXPECTED: &[u8] = b"usr/bin/fusuma-showcase-mobile";

fn invalid(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}
fn field(bytes: &[u8]) -> io::Result<&[u8]> {
    let end = bytes.iter().position(|b| *b == 0).unwrap_or(bytes.len());
    if bytes[end..].iter().any(|b| *b != 0) {
        return Err(invalid("noncanonical string field"));
    }
    Ok(&bytes[..end])
}
fn number(bytes: &[u8]) -> io::Result<u64> {
    let s = bytes
        .iter()
        .copied()
        .skip_while(|b| *b == b' ' || *b == 0)
        .collect::<Vec<_>>();
    let end = s
        .iter()
        .position(|b| *b == 0 || *b == b' ')
        .unwrap_or(s.len());
    if end == 0
        || s[end..].iter().any(|b| *b != 0 && *b != b' ')
        || s[..end].iter().any(|b| !(b'0'..=b'7').contains(b))
    {
        return Err(invalid("non-octal tar field"));
    }
    s[..end].iter().try_fold(0u64, |v, b| {
        v.checked_mul(8)
            .and_then(|v| v.checked_add((b - b'0') as u64))
            .ok_or_else(|| invalid("tar number overflow"))
    })
}
fn canonical(name: &[u8]) -> bool {
    !name.is_empty()
        && !name.starts_with(b"/")
        && name
            .split(|b| *b == b'/')
            .all(|c| !c.is_empty() && c != b"." && c != b"..")
}
fn inspect<R: Read, P: Read>(mut input: R, mut payload: P) -> io::Result<()> {
    let mut consumed = 0u64;
    let mut found = false;
    let mut members = 0usize;
    loop {
        let mut h = [0u8; 512];
        input.read_exact(&mut h)?;
        consumed = consumed
            .checked_add(512)
            .ok_or_else(|| invalid("stream overflow"))?;
        if consumed > LIMIT {
            return Err(invalid("tar stream limit exceeded"));
        }
        if h.iter().all(|b| *b == 0) {
            // Require a second terminator and only zero padding thereafter, within the stream limit.
            let mut end = [0u8; 512];
            input.read_exact(&mut end)?;
            consumed += 512;
            if consumed > LIMIT || end.iter().any(|b| *b != 0) {
                return Err(invalid("bad tar terminator"));
            }
            let mut buf = [0u8; 8192];
            loop {
                let n = input.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                consumed += n as u64;
                if consumed > LIMIT || buf[..n].iter().any(|b| *b != 0) {
                    return Err(invalid("bad or oversized tar padding"));
                }
            }
            if !found {
                return Err(invalid("expected member missing"));
            }
            return Ok(());
        }
        members += 1;
        if members > MAX_MEMBERS {
            return Err(invalid("too many members"));
        }
        let gnu = &h[257..265] == b"ustar  \0";
        if !gnu && &h[257..263] != b"ustar\0" {
            return Err(invalid("unsupported tar format"));
        }
        // Old GNU headers use this area for other fields, not the POSIX prefix.
        // This restricted subset accepts them only when those fields are zero.
        if gnu && h[345..500].iter().any(|b| *b != 0) {
            return Err(invalid("unsupported GNU header extension"));
        }
        let sum: u64 = h
            .iter()
            .enumerate()
            .map(|(i, b)| {
                if (148..156).contains(&i) {
                    32
                } else {
                    *b as u64
                }
            })
            .sum();
        if number(&h[148..156])? != sum {
            return Err(invalid("invalid tar checksum"));
        }
        let prefix = field(&h[345..500])?;
        let leaf = field(&h[..100])?;
        let mut path = Vec::new();
        if !prefix.is_empty() {
            path.extend_from_slice(prefix);
            path.push(b'/');
        }
        path.extend_from_slice(leaf);
        if path.starts_with(b"./") {
            path.drain(..2);
        }
        let kind = h[156];
        if kind != 0 && kind != b'0' && kind != b'5' {
            return Err(invalid("unsupported member type"));
        }
        if kind == b'5' && path.last() == Some(&b'/') {
            path.pop();
        }
        // A root directory is the only empty normalized name permitted.
        if !canonical(&path) && !(kind == b'5' && path.is_empty()) {
            return Err(invalid("noncanonical member name"));
        }
        let size = number(&h[124..136])?;
        if kind == b'5' && size != 0 {
            return Err(invalid("directory has contents"));
        }
        let padded = size
            .checked_add(511)
            .ok_or_else(|| invalid("member overflow"))?
            / 512
            * 512;
        consumed = consumed
            .checked_add(padded)
            .ok_or_else(|| invalid("stream overflow"))?;
        if consumed > LIMIT {
            return Err(invalid("tar stream limit exceeded"));
        }
        let selected = path == EXPECTED;
        if selected {
            if kind == b'5' || found || size == 0 || size > MAX_PAYLOAD {
                return Err(invalid("invalid or duplicate expected member"));
            }
            found = true;
        }
        let mut remaining = size;
        let mut a = [0u8; 8192];
        let mut b = [0u8; 8192];
        while remaining != 0 {
            let n = remaining.min(a.len() as u64) as usize;
            input.read_exact(&mut a[..n])?;
            if selected {
                payload.read_exact(&mut b[..n])?;
                if a[..n] != b[..n] {
                    return Err(invalid("payload mismatch"));
                }
            }
            remaining -= n as u64;
        }
        if selected && payload.read(&mut b[..1])? != 0 {
            return Err(invalid("payload length mismatch"));
        }
        let pad = (padded - size) as usize;
        if pad != 0 {
            input.read_exact(&mut a[..pad])?;
            if a[..pad].iter().any(|b| *b != 0) {
                return Err(invalid("nonzero member padding"));
            }
        }
    }
}
fn run() -> io::Result<()> {
    let mut args = std::env::args_os().skip(1);
    let package = args
        .next()
        .ok_or_else(|| invalid("expected package and staged payload"))?;
    let payload = args
        .next()
        .ok_or_else(|| invalid("expected package and staged payload"))?;
    if args.next().is_some() {
        return Err(invalid("unexpected argument"));
    }
    let file = File::open(payload)?;
    let mut child = Command::new("dpkg-deb")
        .arg("--fsys-tarfile")
        .arg(package)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let result = inspect(
        child
            .stdout
            .take()
            .ok_or_else(|| invalid("missing tar output"))?,
        file,
    );
    if result.is_err() {
        let _ = child.kill();
    }
    let status = child.wait()?;
    result?;
    if !status.success() {
        return Err(invalid("dpkg-deb failed"));
    }
    println!("unique expected member matches staged payload");
    Ok(())
}
fn main() {
    if let Err(e) = run() {
        eprintln!("librem member reader: {e}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn member(name: &[u8], contents: &[u8], kind: u8) -> Vec<u8> {
        let mut h = [0u8; 512];
        h[..name.len()].copy_from_slice(name);
        h[124..136].copy_from_slice(format!("{:011o}\0", contents.len()).as_bytes());
        h[148..156].fill(b' ');
        h[156] = kind;
        h[257..263].copy_from_slice(b"ustar\0");
        let sum: u64 = h.iter().map(|b| *b as u64).sum();
        h[148..156].copy_from_slice(format!("{:06o}\0 ", sum).as_bytes());
        let mut result = h.to_vec();
        result.extend_from_slice(contents);
        result.resize(result.len().div_ceil(512) * 512, 0);
        result
    }
    fn archive(parts: &[Vec<u8>]) -> Vec<u8> {
        let mut b = parts.concat();
        b.resize(b.len() + 1024, 0);
        b
    }
    #[test]
    fn unique_member_matches_and_empty_duplicate_rejects() {
        let ok = member(b"./usr/bin/fusuma-showcase-mobile", b"abc", b'0');
        assert!(inspect(archive(std::slice::from_ref(&ok)).as_slice(), &b"abc"[..]).is_ok());
        let duplicate = member(EXPECTED, b"", b'0');
        assert!(inspect(archive(&[ok.clone(), duplicate]).as_slice(), &b"abc"[..]).is_err());
        assert!(inspect(archive(&[ok]).as_slice(), &b"abd"[..]).is_err());
    }
    // Model an independently matching payload for each member. The EOF between
    // copies satisfies each member's length check; removing `found` must not
    // make an otherwise valid second member acceptable.
    struct RepeatedPayload {
        position: usize,
    }
    impl Read for RepeatedPayload {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            if self.position == 3 {
                self.position = 0;
                return Ok(0);
            }
            let count = buf.len().min(3 - self.position);
            buf[..count].copy_from_slice(&b"abc"[self.position..self.position + count]);
            self.position += count;
            Ok(count)
        }
    }
    #[test]
    fn nonempty_duplicate_is_rejected_even_when_both_members_match() {
        let first = member(b"./usr/bin/fusuma-showcase-mobile", b"abc", b'0');
        let second = member(EXPECTED, b"abc", b'0');
        for parts in [
            [first.clone(), second.clone()],
            [second.clone(), first.clone()],
        ] {
            let error =
                inspect(archive(&parts).as_slice(), RepeatedPayload { position: 0 }).unwrap_err();
            assert_eq!(error.to_string(), "invalid or duplicate expected member");
        }
    }
    #[test]
    fn member_limit_accepts_boundary_and_rejects_one_more() {
        let other = member(b"usr/share/control", b"", b'0');
        let mut parts = vec![other; MAX_MEMBERS - 1];
        parts.push(member(EXPECTED, b"abc", b'0'));
        assert!(inspect(archive(&parts).as_slice(), &b"abc"[..]).is_ok());
        parts.push(member(b"usr/share/extra", b"", b'0'));
        let error = inspect(archive(&parts).as_slice(), &b"abc"[..]).unwrap_err();
        assert_eq!(error.to_string(), "too many members");
    }
    #[test]
    fn rejects_aliases_extensions_bad_headers_and_truncation() {
        for path in [
            b"usr/bin/../bin/fusuma-showcase-mobile".as_slice(),
            b"/usr/bin/fusuma-showcase-mobile",
            b"././usr/bin/fusuma-showcase-mobile",
        ] {
            assert!(
                inspect(
                    archive(&[member(path, b"abc", b'0')]).as_slice(),
                    &b"abc"[..]
                )
                .is_err()
            );
        }
        for kind in *b"21xL" {
            assert!(
                inspect(
                    archive(&[member(EXPECTED, b"abc", kind)]).as_slice(),
                    &b"abc"[..]
                )
                .is_err()
            );
        }
        let mut corrupt = archive(&[member(EXPECTED, b"abc", b'0')]);
        corrupt[10] ^= 1;
        assert!(inspect(corrupt.as_slice(), &b"abc"[..]).is_err());
        let mut cut = archive(&[member(EXPECTED, b"abc", b'0')]);
        cut.truncate(700);
        assert!(inspect(cut.as_slice(), &b"abc"[..]).is_err());
        assert!(
            inspect(
                archive(&[member(EXPECTED, b"abc", b'0')]).as_slice(),
                &b"abc!"[..]
            )
            .is_err()
        );
    }
}
