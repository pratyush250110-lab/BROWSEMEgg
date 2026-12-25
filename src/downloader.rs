use crate::model::AppEvent;
use reqwest::Client;
use std::{
    env,
    path::PathBuf,
    sync::{Arc, mpsc::Sender},
    time::{SystemTime, UNIX_EPOCH},
};
use tokio::{io::AsyncWriteExt, sync::Semaphore};
use url::Url;

pub async fn download(
    client: Client,
    address: String,
    id: u64,
    events: Sender<AppEvent>,
    slots: Arc<Semaphore>,
) -> Result<String, String> {
    let _slot = slots
        .acquire_owned()
        .await
        .map_err(|_| "Download manager is shutting down".to_owned())?;

    let url = Url::parse(&address).map_err(|error| format!("Invalid URL: {error}"))?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err("Only HTTP and HTTPS downloads are supported.".to_owned());
    }

    let response = client
        .get(url.clone())
        .send()
        .await
        .map_err(|error| format!("Download request failed: {error}"))?
        .error_for_status()
        .map_err(|error| format!("Server rejected the download: {error}"))?;

    let total = response.content_length();
    let folder = download_folder();
    tokio::fs::create_dir_all(&folder)
        .await
        .map_err(|error| format!("Cannot create download folder: {error}"))?;

    let destination = folder.join(make_filename(&url, id));
    let temporary = destination.with_file_name(format!(
        "{}.partial",
        destination
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("download")
    ));

    let mut response = response;
    let mut file = tokio::fs::File::create(&temporary)
        .await
        .map_err(|error| format!("Cannot create download file: {error}"))?;
    let transfer: Result<(), String> = async {
        let mut received = 0_u64;

        while let Some(chunk) = response
            .chunk()
            .await
            .map_err(|error| format!("Download interrupted: {error}"))?
        {
            file.write_all(&chunk)
                .await
                .map_err(|error| format!("Could not write download: {error}"))?;
            received += chunk.len() as u64;
            let _ = events.send(AppEvent::DownloadProgress {
                id,
                received,
                total,
            });
        }

        file.flush()
            .await
            .map_err(|error| format!("Could not finish writing file: {error}"))?;
        Ok(())
    }
    .await;

    drop(file);
    if let Err(error) = transfer {
        let _ = tokio::fs::remove_file(&temporary).await;
        return Err(error);
    }

    tokio::fs::rename(&temporary, &destination)
        .await
        .map_err(|error| format!("Could not save completed file: {error}"))?;

    Ok(destination.to_string_lossy().to_string())
}

fn download_folder() -> PathBuf {
    let home = env::var_os("USERPROFILE")
        .or_else(|| env::var_os("HOME"))
        .map(PathBuf::from)
        .unwrap_or_else(|| env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));

    home.join("Downloads").join("BROWSEMEgg")
}

fn make_filename(url: &Url, id: u64) -> String {
    let source_name = url
        .path_segments()
        .and_then(|segments| segments.filter(|part| !part.is_empty()).next_back())
        .unwrap_or("download.bin");

    let safe_name: String = source_name
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() || matches!(character, '.' | '-' | '_') {
                character
            } else {
                '_'
            }
        })
        .take(100)
        .collect();

    let safe_name = safe_name.trim_matches(&['.', '_', '-'][..]);
    let safe_name = if safe_name.is_empty() {
        "download.bin"
    } else {
        safe_name
    };
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or_default();

    format!("{timestamp}-{id}-{safe_name}")
}
