//! Parse only the current selection. Never execute project files or playlists.
use serde_json::Value;

fn selections(profile: &Value) -> Option<Vec<String>> {
    let general = profile.get("general").unwrap_or(profile);
    let monitors = general
        .get("wallpaperconfig")
        .unwrap_or(general)
        .get("selectedwallpapers")?
        .as_object()?;
    let preferred = general
        .pointer("/browser/lastselectedmonitor")
        .and_then(Value::as_str);
    let mut paths = Vec::new();
    let selected = preferred.and_then(|id| monitors.get(id));
    for item in selected.into_iter().chain(monitors.values()) {
        let Some(file) = item.get("file").unwrap_or(item).as_str() else {
            continue;
        };
        let path = file.replace('\\', "/");
        if !path.is_empty() && !paths.contains(&path) {
            paths.push(path);
            if paths.len() == 16 {
                break;
            }
        }
    }
    Some(paths)
}

pub fn projects(config: &Value, username: &str) -> Vec<String> {
    let Some(root) = config.as_object() else {
        return vec![];
    };
    let user = username.to_lowercase();
    if let Some((_, profile)) = root.iter().find(|(k, _)| k.to_lowercase() == user) {
        return selections(profile).unwrap_or_default();
    }
    if let Some(paths) = selections(config) {
        return paths;
    }
    // Some installations use an alias. Avoid guessing between multiple profiles.
    let mut profiles = root
        .iter()
        .filter(|(name, _)| !name.starts_with("defaultuser"))
        .filter_map(|(_, profile)| selections(profile));
    let first = profiles.next().unwrap_or_default();
    if profiles.next().is_none() {
        first
    } else {
        vec![]
    }
}

pub fn image(path: &str) -> bool {
    path.rsplit_once('.').is_some_and(|(_, ext)| {
        matches!(
            ext.to_ascii_lowercase().as_str(),
            "jpg" | "jpeg" | "png" | "gif" | "bmp" | "webp"
        )
    })
}

pub fn preview(project: &Value) -> Option<String> {
    ["preview", "file"]
        .into_iter()
        .filter_map(|key| project.get(key)?.as_str())
        .map(|name| name.replace('\\', "/"))
        .find(|name| {
            image(name)
                && !name.contains(':')
                && name
                    .split('/')
                    .all(|part| !part.is_empty() && !part.ends_with([' ', '.']))
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn current_user_and_last_selected_monitor_win_over_other_entries() {
        let profile = json!({"general":{"browser":{"lastselectedmonitor":"B"},
        "wallpaperconfig":{"selectedwallpapers":{
            "A":{"file":"C:/A/project.json"},
            "B":{"file":r"D:\壁纸\project.json","playlist":{"items":["old"]}},
            "C":{"playlist":{"items":["not current"]}}
        }}}});
        let config = json!({"ALICE":profile, "Bob":profile});
        assert_eq!(
            projects(&config, "Alice"),
            ["D:/壁纸/project.json", "C:/A/project.json"]
        );
        assert!(projects(&config, "Unknown").is_empty());
        assert_eq!(projects(&json!({"steamuser":profile}), "Alice").len(), 2);
        assert!(projects(&json!(null), "Alice").is_empty());
    }
    #[test]
    fn only_local_project_images_are_candidates() {
        for name in [
            "../other.png",
            r"..\bad.jpg",
            "https://example.com/a.jpg",
            r"\\host\a.png",
            "C:/abs.jpg",
            "file.gif:stream.jpg",
            "scene.pkg",
            "index.html",
        ] {
            assert_eq!(preview(&json!({"preview":name,"file":"movie.mp4"})), None);
        }
        assert_eq!(
            preview(&json!({"preview":"textures/海.GIF","file":"scene.json"})).as_deref(),
            Some("textures/海.GIF")
        );
        assert_eq!(
            preview(&json!({"file":"photo.jpg"})).as_deref(),
            Some("photo.jpg")
        );
    }
}
