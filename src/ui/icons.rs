//! Fixed-size placeholders. Only an add or an explicit refresh can enqueue a download.
use crate::{icons::Key, runtime};
use gpui::{prelude::*, App, Global, RenderImage};
use image::{Frame, RgbaImage};
use std::{collections::HashMap, sync::Arc};

#[derive(Default)]
struct Icons {
    entries: HashMap<Key, Entry>,
    tick: u64,
}
struct Entry {
    generation: u64,
    used: u64,
    image: Option<Arc<RenderImage>>,
}
impl Global for Icons {}

pub fn lookup(key: Key, cx: &mut App) -> Option<Arc<RenderImage>> {
    if let Some(icons) = cx.try_global::<Icons>() {
        if icons.entries.contains_key(&key) {
            let icons = cx.global_mut::<Icons>();
            icons.tick += 1;
            let entry = icons.entries.get_mut(&key)?;
            entry.used = icons.tick;
            return entry.image.clone();
        }
        // Bound queued work even if a Shell extension never replies.
        if icons.entries.len() >= 160 {
            return None;
        }
    }
    request(key, false, cx);
    None
}
pub fn refresh(key: Key, cx: &mut App) {
    if matches!(key, Key::Site(_)) && runtime::snapshot().config.settings.search.favicons {
        request(key, true, cx);
    }
}
fn request(key: Key, refresh: bool, cx: &mut App) {
    if !cx.has_global::<Icons>() {
        cx.set_global(Icons::default());
    }
    let icons = cx.global_mut::<Icons>();
    icons.tick += 1;
    let generation = icons.tick;
    icons
        .entries
        .entry(key.clone())
        .or_insert(Entry {
            generation,
            used: generation,
            image: None,
        })
        .generation = generation;
    cx.spawn(async move |cx| {
        let image = runtime::load_icon(key.clone(), refresh)
            .await
            .and_then(|p| {
                RgbaImage::from_raw(p.width, p.height, p.bgra)
                    .map(|raw| Arc::new(RenderImage::new(vec![Frame::new(raw)])))
            });
        let _ = cx.update(|cx| {
            let icons = cx.global_mut::<Icons>();
            let Some(entry) = icons
                .entries
                .get_mut(&key)
                .filter(|e| e.generation == generation)
            else {
                return;
            };
            let old = image.and_then(|image| entry.image.replace(image));
            let evicted = if icons.entries.len() > 128 {
                let least = icons
                    .entries
                    .iter()
                    .min_by_key(|(_, e)| e.used)
                    .map(|(k, _)| k.clone());
                least
                    .and_then(|k| icons.entries.remove(&k))
                    .and_then(|e| e.image)
            } else {
                None
            };
            for image in old.into_iter().chain(evicted) {
                cx.drop_image(image, None);
            }
            cx.refresh_windows();
        });
    })
    .detach();
}

pub fn element(image: Arc<RenderImage>) -> gpui::AnyElement {
    gpui::img(image).size(gpui::px(20.)).into_any_element()
}
pub fn item(item: &data_logic::config::Item, cx: &mut App) -> Option<gpui::AnyElement> {
    let key = Key::item(item)?;
    fallback(item, &key, lookup(key.clone(), cx))
}

/// Settings can contain hundreds of rows. Touch the LRU only for visible tiles.
pub fn tile(item: &data_logic::config::Item, placeholder: gpui::Div, cx: &App) -> gpui::Div {
    let Some(key) = Key::item(item) else {
        return placeholder;
    };
    let image = cx
        .try_global::<Icons>()
        .and_then(|cache| cache.entries.get(&key)?.image.clone());
    let content = fallback(item, &key, image).unwrap_or_else(|| placeholder.into_any_element());
    gpui::div()
        .relative()
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .size(gpui::px(28.))
        .child(content)
        .child(
            gpui::canvas(
                |_, _, _| (),
                move |bounds, _, window, cx| {
                    if window.content_mask().bounds.intersects(&bounds) {
                        let _ = lookup(key, cx);
                    }
                },
            )
            .absolute()
            .size_full(),
        )
}

fn fallback(
    item: &data_logic::config::Item,
    key: &Key,
    image: Option<Arc<RenderImage>>,
) -> Option<gpui::AnyElement> {
    let site = matches!(key, Key::Site(_));
    image.map(element).or_else(|| {
        if !site {
            return None;
        }
        let letter = item
            .name()?
            .trim()
            .chars()
            .next()?
            .to_uppercase()
            .to_string();
        Some(
            gpui::div()
                .text_sm()
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .child(letter)
                .into_any_element(),
        )
    })
}
