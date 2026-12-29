//! What a plugin says about itself: the README of its repository, or of its
//! folder in one, and the pictures in it.

use std::fmt::Write as _;

use super::Source;
use crate::google_fonts::get;

pub const RAW: &str = "raw.githubusercontent.com";
const MAX_TEXT: usize = 512 * 1024;
const MAX_PICTURE: usize = 6 * 1024 * 1024;

/// As [`get`]. While a plugin of Norbanner's is being made, its files are
/// read from the copy of the repository in `NORBANNER_PLUGINS_FROM`; never in
/// what is given to the users.
pub fn fetch(host: &str, path: &str, max: usize) -> Result<Vec<u8>, String> {
    #[cfg(debug_assertions)]
    if let Some(from) = std::env::var_os("NORBANNER_PLUGINS_FROM")
        && let Some(file) = path.strip_prefix("/NobodyNot543/Norbanner/HEAD/")
    {
        return std::fs::read(std::path::Path::new(&from).join(file))
            .map_err(|_| "404".to_string());
    }
    get(host, path, max)
}

/// Where the source's files are: `/owner/repo/HEAD/` and its folder's.
fn roots(source: &Source) -> (String, String) {
    let all = format!("/{}/HEAD/", source.repository);
    let own = match &source.folder {
        Some(name) => format!("{all}plugins/{name}/"),
        None => all.clone(),
    };
    (all, own)
}

/// The README in `lang` (a code such as `es`) if there is one, or the usual.
///
/// # Errors
/// `bad_repository`, `no_readme`, or what went wrong.
pub fn readme(id: &str, lang: &str) -> Result<String, String> {
    let source = Source::parse(id).ok_or("bad_repository")?;
    find(&roots(&source).1, lang)
}

fn find(own: &str, lang: &str) -> Result<String, String> {
    let mut names = Vec::new();
    if (2..=8).contains(&lang.len()) && lang.chars().all(|c| c.is_ascii_alphabetic() || c == '-') {
        names.push(format!("README.{lang}.md"));
    }
    names.extend(["README.md", "readme.md", "Readme.md"].map(String::from));
    for name in names {
        match fetch(RAW, &format!("{own}{name}"), MAX_TEXT) {
            Ok(body) => return Ok(String::from_utf8_lossy(&body).into_owned()),
            Err(error) if error.ends_with("404") => {}
            Err(error) => return Err(error),
        }
    }
    Err("no_readme".into())
}

/// How to make a plugin: the README of Norbanner's own `plugins` folder.
///
/// # Errors
/// As [`readme`].
pub fn guide(lang: &str) -> Result<String, String> {
    find("/NobodyNot543/Norbanner/HEAD/plugins/", lang)
}

/// Where a link in its README leads: another site, or a file on its page.
#[must_use]
pub fn link(id: &str, href: &str) -> Option<String> {
    let href = href.trim();
    if href.starts_with("https://") {
        let safe = |c: char| c.is_ascii_graphic() && !matches!(c, '"' | '<' | '>' | '\\' | '`');
        return href.chars().all(safe).then(|| href.to_owned());
    }
    if href.is_empty() || href.starts_with('#') {
        return None;
    }
    let source = Source::parse(id)?;
    let (_, path) = place(&source, href)?;
    let path = path.strip_prefix(&roots(&source).0)?.to_owned();
    Some(format!(
        "https://github.com/{}/blob/HEAD/{path}",
        source.repository
    ))
}

/// A picture its README shows, as a `data:` address the window can draw.
///
/// # Errors
/// `bad_picture` when it is not a picture kept on GitHub, or what went wrong.
pub fn picture(id: &str, link: &str) -> Result<String, String> {
    let source = Source::parse(id).ok_or("bad_repository")?;
    let (host, path) = place(&source, link).ok_or("bad_picture")?;
    let body = fetch(host, &path, MAX_PICTURE)?;
    let kind = kind(&body).ok_or("bad_picture")?;
    Ok(format!("data:image/{kind};base64,{}", base64(&body)))
}

/// The host and path of a picture: a file of the repository, or one at
/// GitHub's own addresses.
fn place(source: &Source, link: &str) -> Option<(&'static str, String)> {
    let link = link.trim();
    let (all, own) = roots(source);
    if let Some(rest) = link.strip_prefix("https://") {
        let (host, path) = rest.split_once('/')?;
        let host = [
            RAW,
            "user-images.githubusercontent.com",
            "camo.githubusercontent.com",
        ]
        .into_iter()
        .find(|h| h.eq_ignore_ascii_case(host));
        if let Some(host) = host {
            return Some((host, format!("/{}", clean(path)?)));
        }
        // The page of a file: `github.com/owner/repo/raw|blob/<branch>/<file>`.
        let path = rest.strip_prefix("github.com/")?;
        let mut parts = path.splitn(4, '/');
        let (owner, repo, view) = (parts.next()?, parts.next()?, parts.next()?);
        if !matches!(view, "raw" | "blob") {
            return None;
        }
        return Some((RAW, format!("/{owner}/{repo}/{}", clean(parts.next()?)?)));
    }
    if link.contains(':') || link.starts_with("//") {
        return None;
    }
    let base = if link.starts_with('/') { &all } else { &own };
    let path = join(base.trim_start_matches('/'), link.trim_start_matches('/'))?;
    // Still in the repository.
    let path = format!("/{path}");
    path.starts_with(&all).then_some((RAW, path))
}

/// The address without what comes after it, safe to ask for.
fn clean(path: &str) -> Option<String> {
    let path = path.split(['?', '#']).next()?;
    let mut out = String::with_capacity(path.len());
    for byte in path.bytes() {
        match byte {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' => out.push(byte as char),
            b'/' | b'-' | b'_' | b'.' | b'~' | b'%' | b'+' | b'@' | b'(' | b')' => {
                out.push(byte as char);
            }
            _ => write!(out, "%{byte:02X}").ok()?,
        }
    }
    (!out.is_empty()).then_some(out)
}

/// `link` from the folder `base`, with its `.` and `..` followed.
fn join(base: &str, link: &str) -> Option<String> {
    let link = clean(link)?;
    let mut parts: Vec<&str> = base.split('/').filter(|p| !p.is_empty()).collect();
    for part in link.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            _ => parts.push(part),
        }
    }
    Some(parts.join("/"))
}

/// What kind of picture the bytes are, by how they start.
fn kind(bytes: &[u8]) -> Option<&'static str> {
    let start = &bytes[..bytes.len().min(512)];
    if start.starts_with(b"\x89PNG") {
        Some("png")
    } else if start.starts_with(b"\xff\xd8\xff") {
        Some("jpeg")
    } else if start.starts_with(b"GIF8") {
        Some("gif")
    } else if start.starts_with(b"RIFF") && start.get(8..12) == Some(b"WEBP") {
        Some("webp")
    } else if String::from_utf8_lossy(start).contains("<svg") {
        // Drawn as a picture, it runs nothing.
        Some("svg+xml")
    } else {
        None
    }
}

fn base64(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for three in bytes.chunks(3) {
        let all = (0..3).fold(0_u32, |all, i| {
            (all << 8) | u32::from(three.get(i).copied().unwrap_or(0))
        });
        for i in 0..4 {
            if i <= three.len() {
                out.push(DIGITS[(all >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_come_only_from_github() -> Result<(), String> {
        let source = Source::parse("o/r/plugins/pet").ok_or("no source")?;
        let at = |link| place(&source, link).map(|(host, path)| format!("{host}{path}"));
        for (link, wanted) in [
            ("art/a b.png", "/o/r/HEAD/plugins/pet/art/a%20b.png"),
            ("./art/a.png?raw=true", "/o/r/HEAD/plugins/pet/art/a.png"),
            ("../../assets/a.png", "/o/r/HEAD/assets/a.png"),
            ("/assets/a.png", "/o/r/HEAD/assets/a.png"),
            ("https://github.com/x/y/blob/main/a.png", "/x/y/main/a.png"),
            (
                "https://raw.githubusercontent.com/x/y/main/a.png",
                "/x/y/main/a.png",
            ),
        ] {
            assert_eq!(at(link), Some(format!("{RAW}{wanted}")), "{link}");
        }
        for link in [
            "../../../../../x/y/a.png",
            "https://img.shields.io/badge/a.svg",
            "http://github.com/x/y/raw/main/a.png",
            "file:///C:/a.png",
            "//example.com/a.png",
            "javascript:alert(1)",
            "https://github.com/login",
            "",
        ] {
            assert_eq!(at(link), None, "{link}");
        }
        Ok(())
    }

    #[test]
    fn links_lead_to_safe_places() {
        let at = |href| link("o/r/plugins/pet", href);
        for (href, wanted) in [
            ("https://example.com/a?b=1#c", "https://example.com/a?b=1#c"),
            (
                "README.es.md",
                "https://github.com/o/r/blob/HEAD/plugins/pet/README.es.md",
            ),
            ("../../LICENSE", "https://github.com/o/r/blob/HEAD/LICENSE"),
        ] {
            assert_eq!(at(href).as_deref(), Some(wanted));
        }
        for href in [
            "#part",
            "",
            "http://example.com",
            "javascript:alert(1)",
            "file:///C:/Windows/notepad.exe",
            "ms-settings:display",
            "https://example.com/\" & calc",
            "../../../../x",
        ] {
            assert_eq!(at(href), None, "{href}");
        }
    }

    #[test]
    fn pictures_are_known_by_their_bytes() {
        assert_eq!(kind(b"\x89PNG\r\n"), Some("png"));
        assert_eq!(kind(b"<?xml?><svg xmlns=\"\">"), Some("svg+xml"));
        assert_eq!(kind(b"<html><script>"), None);
        assert_eq!(kind(b""), None);
    }

    #[test]
    fn base64_is_the_usual() {
        for (plain, wanted) in [
            ("", ""),
            ("M", "TQ=="),
            ("Ma", "TWE="),
            ("Man", "TWFu"),
            ("light w", "bGlnaHQgdw=="),
        ] {
            assert_eq!(base64(plain.as_bytes()), wanted);
        }
    }

    #[test]
    #[ignore = "needs the network"]
    fn reads_a_readme_online() -> Result<(), String> {
        let text = readme("NobodyNot543/WinRaptor", "es")?;
        assert!(text.contains("WinRaptor"));
        let logo = picture("NobodyNot543/WinRaptor", "docs/logo.png")?;
        assert!(logo.starts_with("data:image/png;base64,iVBOR"));
        Ok(())
    }
}
