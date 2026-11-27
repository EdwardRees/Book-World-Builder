//! Moves the pictures found in a manuscript into the asset store and points the placeholder nodes at them.
//! This is the only part of the import that touches the database or the disk; it reuses the normal
//! image import core, so the size cap, type whitelist (no SVG) and de-duplication are the same.
//!
//! The preview stores images, so cancelling a review leaves them in the asset store (de-duplicated by
//! hash, so repeating the import adds nothing). They can be removed from the Assets page.

use super::*;
use crate::commands::assets::{import_asset_bytes, update_asset_alt};
use rusqlite::Connection;
use std::collections::HashMap;
use std::path::Path;

/// (asset id, the asset's alt text after the import)
type Stored = (String, String);

fn rewrite(node: &mut Value, ids: &HashMap<String, Stored>) {
    if let Some(attrs) = node.get_mut("attrs").and_then(Value::as_object_mut) {
        if let Some(Value::String(key)) = attrs.remove("importKey") {
            match ids.get(&key) {
                Some((id, asset_alt)) => {
                    attrs.insert("assetId".into(), Value::String(id.clone()));
                    // A picture that matched an asset already described keeps that description on this use too, so
                    // the review's missing-alt count agrees with what the export gate will accept.
                    let own_empty = attrs.get("alt").and_then(Value::as_str).is_none_or(|a| a.trim().is_empty());
                    if node_is_image(attrs) && own_empty && !asset_alt.trim().is_empty() {
                        attrs.insert("alt".into(), Value::String(asset_alt.clone()));
                    }
                }
                None => {
                    // The picture could not be stored; an image node with no asset would be a broken
                    // image, so it keeps a null id that the export gate flags.
                    attrs.insert("assetId".into(), Value::Null);
                }
            }
        }
    }
    if let Some(c) = node.get_mut("content").and_then(Value::as_array_mut) {
        for x in c {
            rewrite(x, ids);
        }
    }
}

/// Scene-break ornaments carry an import key too but are decorative and have no alt text.
fn node_is_image(attrs: &serde_json::Map<String, Value>) -> bool {
    attrs.get("style").is_none()
}

fn missing_alt(node: &Value) -> usize {
    let own = usize::from(
        node.get("type").and_then(Value::as_str) == Some("image")
            && node.pointer("/attrs/alt").and_then(Value::as_str).is_none_or(|a| a.trim().is_empty()),
    );
    own + node.get("content").and_then(Value::as_array).map(|c| c.iter().map(missing_alt).sum()).unwrap_or(0)
}

/// Stores every importable picture and rewrites the chapters' placeholder nodes. Errors (a full disk,
/// an unknown world) abort the preview rather than leaving half-stored images referenced.
pub fn store_images(conn: &Connection, data_dir: &Path, world_id: &str, preview: &mut ImportPreview) -> DbResult<usize> {
    let mut ids: HashMap<String, Stored> = HashMap::new();
    for img in std::mem::take(&mut preview.images) {
        if img.skipped.is_some() || ids.contains_key(&img.sha) {
            continue;
        }
        let mut asset = import_asset_bytes(conn, data_dir, world_id, &img.name, &img.bytes)?;
        if asset.alt_text.trim().is_empty() && !img.alt.trim().is_empty() {
            asset = update_asset_alt(conn, &asset.id, &img.alt.chars().take(1000).collect::<String>())?;
        }
        ids.insert(img.sha.clone(), (asset.id, asset.alt_text));
    }
    for c in &mut preview.chapters {
        rewrite(&mut c.content, &ids);
        c.counts.images_missing_alt = missing_alt(&c.content);
    }
    Ok(ids.len())
}
