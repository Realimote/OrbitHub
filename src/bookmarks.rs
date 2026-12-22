//! Read Chromium profiles and Firefox HTML exports only on an explicit picker request. No browser process,
//! history database, favicon lookup or config write is involved.
use data_logic::config::{CategoryId, Item};
use serde_json::Value;
use std::{collections::HashSet, fs, io::Read, path::Path};

#[derive(Clone)]
pub struct Bookmark {
    pub name: String,
    pub url: String,
}

impl Bookmark {
    pub fn draft(&self) -> Option<Item> {
        let mut item = crate::editor::new_item(CategoryId::Websites)?;
        if let Item::Url { name, url, .. } = &mut item {
            name.clone_from(&self.name);
            url.clone_from(&self.url);
        }
        Some(item)
    }
}

pub fn scan() -> Vec<Bookmark> {
    std::env::var_os("LOCALAPPDATA").map_or_else(Vec::new, |root| read_profiles(Path::new(&root)))
}

fn read_profiles(root: &Path) -> Vec<Bookmark> {
    let mut result = Vec::new();
    let mut seen = HashSet::new();
    for browser in [
        "Microsoft/Edge",
        "Google/Chrome",
        "BraveSoftware/Brave-Browser",
        "Vivaldi",
    ] {
        let base = root.join(browser).join("User Data");
        let mut profiles = vec![base.join("Default")];
        if let Ok(entries) = fs::read_dir(&base) {
            profiles.extend(
                entries
                    .flatten()
                    .filter(|entry| {
                        entry
                            .file_name()
                            .to_string_lossy()
                            .strip_prefix("Profile ")
                            .is_some_and(|n| n.parse::<u32>().is_ok())
                            && entry.file_type().is_ok_and(|t| t.is_dir())
                    })
                    .map(|entry| entry.path()),
            );
        }
        profiles.sort();
        for profile in profiles {
            let Ok(bytes) = read_file(&profile.join("Bookmarks")) else {
                continue;
            };
            let Ok(doc) = serde_json::from_slice::<Value>(&bytes) else {
                continue;
            };
            let Some(roots) = doc["roots"].as_object() else {
                continue;
            };
            for folder in roots.values() {
                collect(folder, &mut result, &mut seen);
            }
        }
    }
    result.sort_by_cached_key(|b| b.name.to_lowercase());
    result
}

fn collect(node: &Value, out: &mut Vec<Bookmark>, seen: &mut HashSet<String>) {
    if let Some(children) = node["children"].as_array() {
        for child in children {
            collect(child, out, seen);
        }
    } else if node["type"] == "url" {
        if let Some(url) = node["url"].as_str() {
            add(node["name"].as_str().unwrap_or_default(), url, out, seen);
        }
    }
}

fn add(name: &str, raw: &str, out: &mut Vec<Bookmark>, seen: &mut HashSet<String>) {
    let Ok(url) = crate::launch::web_url(raw) else {
        return;
    };
    // Never offer credentials embedded in a bookmark for persistence.
    if url::Url::parse(&url).is_ok_and(|u| !u.username().is_empty() || u.password().is_some())
        || !seen.insert(url.clone())
    {
        return;
    }
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    out.push(Bookmark {
        name: if name.is_empty() { url.clone() } else { name },
        url,
    });
}

#[derive(Debug, thiserror::Error)]
pub enum ImportError {
    #[error("unreadable bookmark file")]
    Read(#[from] std::io::Error),
    #[error("bookmark file exceeds the limit")]
    TooLarge,
    #[error("expected a UTF-8 bookmark export")]
    Format,
}

fn read_file(path: &Path) -> Result<Vec<u8>, ImportError> {
    const LIMIT: u64 = 32 * 1024 * 1024;
    let file = fs::File::open(path)?;
    let mut bytes = Vec::new();
    file.take(LIMIT + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > LIMIT {
        return Err(ImportError::TooLarge);
    }
    Ok(bytes)
}

/// Firefox uses Netscape bookmark HTML, with optional end tags and embedded
/// icon data. Tokenize as inert text, retaining only link targets and titles.
pub fn read_html(path: &Path) -> Result<Vec<Bookmark>, ImportError> {
    use html5gum::{DefaultEmitter, Token, Tokenizer};
    let bytes = read_file(path)?;
    let text = std::str::from_utf8(&bytes).map_err(|_| ImportError::Format)?;
    let mut emitter = DefaultEmitter::default();
    emitter.naively_switch_states(true);
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    let mut href = None;
    let mut title = String::new();
    let mut export = false;
    for token in Tokenizer::new_with_emitter(text, emitter).flatten() {
        match token {
            Token::Doctype(d) => export |= d.name.eq_ignore_ascii_case(b"netscape-bookmark-file-1"),
            Token::StartTag(tag) if tag.name.as_slice() == b"dl" => export = true,
            Token::StartTag(mut tag) if tag.name.as_slice() == b"a" => {
                title.clear();
                href = tag.attributes.remove(b"href".as_slice());
            }
            Token::String(part) if href.is_some() => {
                title.push_str(&String::from_utf8_lossy(&part))
            }
            Token::EndTag(tag) if tag.name.as_slice() == b"a" => {
                if let Some(raw) = href.take() {
                    add(
                        &title,
                        String::from_utf8_lossy(&raw).trim(),
                        &mut out,
                        &mut seen,
                    );
                }
            }
            _ => {}
        }
    }
    if !export {
        return Err(ImportError::Format);
    }
    out.sort_by_cached_key(|b| b.name.to_lowercase());
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn combines_profiles_skips_broken_files_and_unsafe_schemes() {
        let root = tempfile::tempdir().unwrap();
        let write = |profile: &str, data: &str| {
            let dir = root.path().join(profile);
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join("Bookmarks"), data).unwrap();
        };
        write(
            "Microsoft/Edge/User Data/Default",
            r#"{"roots":{"bookmark_bar":{"children":[{"children":[
            {"type":"url","name":"  项目\n文档 ","url":"https://example.org"},
            {"type":"url","url":"javascript:alert(1)"},{"type":"url","url":"file:///secret"},
            {"type":"url","url":"chrome://settings"},{"type":"url","url":"https://user@example.org/"}
        ]}]}}}"#,
        );
        write("Google/Chrome/User Data/Default", "{");
        write(
            "Google/Chrome/User Data/Profile 2",
            r#"{"roots":{"other":{"children":[
            {"type":"url","url":"https://example.org/"},{"type":"url","url":"http://example.net/a?q=2#b"}
        ]}}}"#,
        );
        let choices = read_profiles(root.path());
        assert_eq!(choices.len(), 2);
        assert_eq!(choices[0].name, "http://example.net/a?q=2#b");
        let entry = &choices[1];
        assert_eq!(entry.name, "项目 文档");
        assert!(
            matches!(entry.draft(),Some(Item::Url{name,url,..}) if name==entry.name && url=="https://example.org/")
        );
        assert_ne!(entry.draft().unwrap().id(), entry.draft().unwrap().id());
    }

    #[test]
    fn firefox_export_decodes_entities_and_ignores_non_bookmarks() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("书签.html");
        fs::write(
            &path,
            r#"<!DOCTYPE NETSCAPE-Bookmark-file-1>
        <DL><p><DT><H3>folder</H3><DL><p>
        <DT><A ICON="data:image/png;base64,AAAA" HREF="https://example.org/a?x=1&amp;y=2"
               ADD_DATE="0">中文 &amp; <b>Rust</b> &#x2605;</A>
        <DT><a href='https://example.org/a?x=1&amp;y=2'>duplicate</a>
        <DT><a href="https://example.net"></a>
        <DT><a href="javascript:alert(1)">skip</a>
        <DT><a href="https://user@example.net/">skip</a>
        <!-- <A HREF="https://comment.example">skip</A> -->
        <script>"<a href='https://script.example'>skip</a>"</script>
        </DL></DL>"#,
        )
        .unwrap();
        let sites = read_html(&path).unwrap();
        assert_eq!(sites.len(), 2);
        assert_eq!(sites[0].name, "https://example.net/");
        assert_eq!(sites[1].name, "中文 & Rust ★");
        assert_eq!(sites[1].url, "https://example.org/a?x=1&y=2");
    }

    #[test]
    fn distinguishes_missing_invalid_and_empty_exports() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("bookmarks.htm");
        assert!(matches!(read_html(&path), Err(ImportError::Read(_))));
        fs::write(&path, "<html><a href='https://example.org'>page</a></html>").unwrap();
        assert!(matches!(read_html(&path), Err(ImportError::Format)));
        fs::write(&path, "<DL><p></DL>").unwrap();
        assert!(read_html(&path).unwrap().is_empty());
    }
}
