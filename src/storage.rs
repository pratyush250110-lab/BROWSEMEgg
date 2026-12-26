use crate::model::Bookmark;
use std::{
    env,
    fs,
    path::PathBuf,
};

const MAX_BOOKMARKS: usize = 500;

fn bookmarks_path() -> PathBuf {
    let root = env::var_os("APPDATA")
        .or_else(|| env::var_os("LOCALAPPDATA"))
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
        .unwrap_or_else(|| env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));

    root.join("BROWSEMEgg").join("bookmarks.json")
}

pub fn load_bookmarks() -> Vec<Bookmark> {
    let path = bookmarks_path();
    let Ok(contents) = fs::read(path) else {
        return Vec::new();
    };

    serde_json::from_slice::<Vec<Bookmark>>(&contents)
        .unwrap_or_default()
        .into_iter()
        .take(MAX_BOOKMARKS)
        .collect()
}

pub fn save_bookmarks(bookmarks: &[Bookmark]) -> Result<(), String> {
    if bookmarks.len() > MAX_BOOKMARKS {
        return Err(format!("Bookmark limit is {MAX_BOOKMARKS}."));
    }

    let path = bookmarks_path();
    let parent = path
        .parent()
        .ok_or_else(|| "Could not resolve bookmark storage folder.".to_owned())?;
    fs::create_dir_all(parent)
        .map_err(|error| format!("Could not create bookmark folder: {error}"))?;

    let json = serde_json::to_vec_pretty(bookmarks)
        .map_err(|error| format!("Could not encode bookmarks: {error}"))?;
    let temporary = path.with_extension("json.tmp");
    fs::write(&temporary, json)
        .map_err(|error| format!("Could not write bookmarks: {error}"))?;

    if path.exists() {
        fs::remove_file(&path)
            .map_err(|error| format!("Could not replace bookmarks: {error}"))?;
    }
    fs::rename(&temporary, &path)
        .map_err(|error| format!("Could not save bookmarks: {error}"))
}
