use crate::{
    browser, downloader,
    model::{AppEvent, BlockKind, Bookmark, BrowserPage},
};
use eframe::egui;
use std::{
    sync::{
        Arc,
        mpsc::{self, Receiver, Sender},
    },
    time::Duration,
};
use tokio::{runtime::Runtime, sync::Semaphore};
use url::Url;

struct DownloadItem {
    id: u64,
    address: String,
    received: u64,
    total: Option<u64>,
    state: String,
    saved_path: Option<String>,
}

pub struct BrowserApp {
    address: String,
    page: Option<BrowserPage>,
    status: String,
    busy: bool,
    history: Vec<String>,
    history_index: usize,
    downloads: Vec<DownloadItem>,
    show_downloads: bool,
    bookmarks: Vec<Bookmark>,
    show_bookmarks: bool,
    next_download_id: u64,
    active_request_id: u64,
    runtime: Runtime,
    client: reqwest::Client,
    sender: Sender<AppEvent>,
    receiver: Receiver<AppEvent>,
    download_slots: Arc<Semaphore>,
}

impl BrowserApp {
    pub fn new(creation_context: &eframe::CreationContext<'_>) -> Self {
        creation_context.egui_ctx.set_visuals(egui::Visuals::dark());

        let (sender, receiver) = mpsc::channel();
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("browsem-network")
            .enable_all()
            .build()
            .expect("failed to create async runtime");

        Self {
            address: String::new(),
            page: None,
            status: "Ready — enter a website or search term".to_owned(),
            busy: false,
            history: Vec::new(),
            history_index: 0,
            downloads: Vec::new(),
            show_downloads: false,
            bookmarks: storage::load_bookmarks(),
            show_bookmarks: false,
            next_download_id: 1,
            active_request_id: 0,
            runtime,
            client: browser::build_client(),
            sender,
            receiver,
            download_slots: Arc::new(Semaphore::new(3)),
        }
    }

    fn navigate(&mut self, input: &str, record_history: bool) {
        let address = match normalize_address(input) {
            Ok(address) => address,
            Err(error) => {
                self.status = error;
                return;
            }
        };

        self.address = address.clone();
        if record_history && self.history.get(self.history_index) != Some(&address) {
            self.history.truncate(self.history_index.saturating_add(1));
            self.history.push(address.clone());
            self.history_index = self.history.len().saturating_sub(1);
        }

        self.active_request_id += 1;
        let request_id = self.active_request_id;
        self.busy = true;
        self.status = format!("Loading {address}");
        let client = self.client.clone();
        let sender = self.sender.clone();

        self.runtime.spawn(async move {
            let result = browser::fetch_page(client, address).await;
            let _ = sender.send(AppEvent::PageLoaded { request_id, result });
        });
    }

    fn go_back(&mut self) {
        if self.history_index > 0 {
            self.history_index -= 1;
            if let Some(address) = self.history.get(self.history_index).cloned() {
                self.navigate(&address, false);
            }
        }
    }

    fn go_forward(&mut self) {
        if self.history_index + 1 < self.history.len() {
            self.history_index += 1;
            if let Some(address) = self.history.get(self.history_index).cloned() {
                self.navigate(&address, false);
            }
        }
    }

    fn start_download(&mut self, address: String) {
        let id = self.next_download_id;
        self.next_download_id += 1;
        self.downloads.push(DownloadItem {
            id,
            address: address.clone(),
            received: 0,
            total: None,
            state: "Queued".to_owned(),
            saved_path: None,
        });

        let client = self.client.clone();
        let sender = self.sender.clone();
        let slots = Arc::clone(&self.download_slots);
        self.runtime.spawn(async move {
            let result = downloader::download(client, address, id, sender.clone(), slots).await;
            let _ = sender.send(AppEvent::DownloadFinished { id, result });
        });
        self.show_downloads = true;
        self.status = "Download added to the queue".to_owned();
    }

    fn toggle_current_bookmark(&mut self) {
        let Some(page) = self.page.as_ref() else {
            return;
        };
        let url = page.url.clone();
        if let Some(index) = self.bookmarks.iter().position(|bookmark| bookmark.url == url) {
            self.bookmarks.remove(index);
        } else {
            self.bookmarks.push(Bookmark {
                title: page.title.clone(),
                url,
            });
        }
        self.persist_bookmarks();
    }

    fn remove_bookmark(&mut self, url: &str) {
        self.bookmarks.retain(|bookmark| bookmark.url != url);
        self.persist_bookmarks();
    }

    fn persist_bookmarks(&mut self) {
        match storage::save_bookmarks(&self.bookmarks) {
            Ok(()) => self.status = "Bookmarks saved".to_owned(),
            Err(error) => self.status = error,
        }
    }

    fn receive_events(&mut self) {
        while let Ok(event) = self.receiver.try_recv() {
            match event {
                AppEvent::PageLoaded { request_id, result } => {
                    if request_id != self.active_request_id {
                        continue;
                    }
                    self.busy = false;
                    match result {
                        Ok(page) => {
                            self.status = format!("Loaded {}", page.url);
                            self.address = page.url.clone();
                            self.page = Some(page);
                        }
                        Err(error) => {
                            self.status = error;
                            self.page = None;
                        }
                    }
                }
                AppEvent::DownloadProgress {
                    id,
                    received,
                    total,
                } => {
                    if let Some(item) = self.downloads.iter_mut().find(|item| item.id == id) {
                        item.received = received;
                        item.total = total;
                        item.state = "Downloading".to_owned();
                    }
                }
                AppEvent::DownloadFinished { id, result } => {
                    if let Some(item) = self.downloads.iter_mut().find(|item| item.id == id) {
                        match result {
                            Ok(path) => {
                                item.state = "Complete".to_owned();
                                item.saved_path = Some(path);
                                if let Some(total) = item.total {
                                    item.received = total;
                                }
                            }
                            Err(error) => item.state = format!("Failed: {error}"),
                        }
                    }
                }
            }
        }
    }
}

impl eframe::App for BrowserApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.receive_events();

        let mut navigation_request: Option<String> = None;
        let mut download_request: Option<String> = None;
        let mut back_requested = false;
        let mut forward_requested = false;
        let mut reload_requested = false;
        let mut toggle_bookmark_requested = false;
        let toggle_bookmarks_shortcut = ui.input(|input| {
            input.modifiers.ctrl && input.modifiers.shift && input.key_pressed(egui::Key::B)
        });
        let bookmark_shortcut = ui.input(|input| {
            input.modifiers.ctrl && input.key_pressed(egui::Key::D)
        });
        if toggle_bookmarks_shortcut {
            self.show_bookmarks = !self.show_bookmarks;
        }
        if bookmark_shortcut {
            toggle_bookmark_requested = true;
        }

        egui::Panel::top("browser_toolbar").show(ui, |ui| {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(self.history_index > 0, egui::Button::new("←"))
                    .on_hover_text("Back")
                    .clicked()
                {
                    back_requested = true;
                }
                if ui
                    .add_enabled(
                        self.history_index + 1 < self.history.len(),
                        egui::Button::new("→"),
                    )
                    .on_hover_text("Forward")
                    .clicked()
                {
                    forward_requested = true;
                }
                if ui.button("↻").on_hover_text("Reload").clicked() {
                    reload_requested = true;
                }

                let address_response = ui.add(
                    egui::TextEdit::singleline(&mut self.address)
                        .hint_text("Search or enter a website address")
                        .desired_width(ui.available_width() - 170.0),
                );
                if address_response.lost_focus()
                    && ui.input(|input| input.key_pressed(egui::Key::Enter))
                {
                    navigation_request = Some(self.address.clone());
                }

                if ui.button("Go").clicked() {
                    navigation_request = Some(self.address.clone());
                }
                if ui.button("Download").clicked()
                    && let Some(page) = &self.page
                {
                    download_request = Some(page.url.clone());
                }
                let is_bookmarked = self.page.as_ref().is_some_and(|page| {
                    self.bookmarks.iter().any(|bookmark| bookmark.url == page.url)
                });
                if ui.button(if is_bookmarked { "★ Saved" } else { "☆ Bookmark" }).clicked() {
                    toggle_bookmark_requested = true;
                }
                if ui.button(if self.show_bookmarks { "Hide bookmarks" } else { "Bookmarks" }).clicked() {
                    self.show_bookmarks = !self.show_bookmarks;
                }
                if ui
                    .button(if self.show_downloads {
                        "Hide downloads"
                    } else {
                        "Downloads"
                    })
                    .clicked()
                {
                    self.show_downloads = !self.show_downloads;
                }
            });
            ui.add_space(4.0);
        });

        if toggle_bookmark_requested {
            self.toggle_current_bookmark();
        }
        if back_requested {
            self.go_back();
        }
        if forward_requested {
            self.go_forward();
        }
        if reload_requested && !self.address.is_empty() {
            let address = self.address.clone();
            self.navigate(&address, false);
        }
        if let Some(address) = navigation_request.take() {
            self.navigate(&address, true);
        }
        if let Some(address) = download_request.take() {
            self.start_download(address);
        }

        egui::Panel::bottom("status_bar").show(ui, |ui| {
            ui.horizontal(|ui| {
                if self.busy {
                    ui.spinner();
                }
                ui.label(&self.status);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.small("Rust • text-first mode");
                });
            });
        });

        egui::CentralPanel::default().show(ui, |ui| {
            if self.show_bookmarks {
                let (open_url, remove_url) = bookmarks_panel(ui, &self.bookmarks);
                if let Some(url) = remove_url {
                    self.remove_bookmark(&url);
                }
                if let Some(url) = open_url {
                    navigation_request = Some(url);
                }
                ui.separator();
            }
            if self.show_downloads {
                downloads_panel(ui, &self.downloads);
                ui.separator();
            }

            match self.page.as_ref() {
                Some(page) => {
                    if let Some((next_navigation, next_download)) =
                        page_panel(ui, page, self.busy)
                    {
                        navigation_request = next_navigation;
                        download_request = next_download;
                    }
                }
                None if self.busy => {
                    ui.vertical_centered(|ui| {
                        ui.add_space(70.0);
                        ui.spinner();
                        ui.heading("Loading page…");
                        ui.label("The network request runs in the background.");
                    });
                }
                None => {
                    ui.vertical_centered(|ui| {
                        ui.add_space(70.0);
                        ui.heading("BROWSEMEgg");
                        ui.label("A small browser, built in Rust.");
                        ui.add_space(8.0);
                        ui.label("Enter a website address above, or type a search query.");
                        ui.add_space(14.0);
                        ui.label("Lightweight by design: text and links only in this first milestone.");
                        ui.label("JavaScript, full CSS layout, images and video are not implemented yet.");
                    });
                }
            }
        });

        if let Some(address) = navigation_request.take() {
            self.navigate(&address, true);
        }
        if let Some(address) = download_request.take() {
            self.start_download(address);
        }

        ui.ctx().request_repaint_after(Duration::from_millis(180));
    }
}

fn page_panel(
    ui: &mut egui::Ui,
    page: &BrowserPage,
    busy: bool,
) -> Option<(Option<String>, Option<String>)> {
    let mut navigation_request = None;
    let mut download_request = None;

    ui.horizontal(|ui| {
        ui.heading(&page.title);
        if busy {
            ui.spinner();
        }
    });
    ui.small(&page.url);
    ui.add_space(10.0);

    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            for block in &page.blocks {
                match &block.kind {
                    BlockKind::Heading1 => {
                        ui.heading(&block.text);
                    }
                    BlockKind::Heading2 => {
                        ui.label(egui::RichText::new(&block.text).size(22.0).strong());
                    }
                    BlockKind::Heading3 => {
                        ui.label(egui::RichText::new(&block.text).size(18.0).strong());
                    }
                    BlockKind::ListItem => {
                        ui.horizontal_wrapped(|ui| {
                            ui.label("•");
                            ui.label(&block.text);
                        });
                    }
                    BlockKind::Code => {
                        ui.group(|ui| {
                            ui.label(egui::RichText::new(&block.text).monospace());
                        });
                    }
                    BlockKind::Quote => {
                        ui.label(egui::RichText::new(&block.text).italics());
                    }
                    BlockKind::Paragraph => {
                        ui.label(&block.text);
                    }
                }
                ui.add_space(5.0);
            }

            if page.blocks.is_empty() {
                ui.label("No readable text was found on this page.");
            }

            if !page.links.is_empty() {
                ui.separator();
                ui.heading("Page links");
                for link in &page.links {
                    ui.horizontal(|ui| {
                        if ui.link(&link.text).clicked() {
                            navigation_request = Some(link.url.clone());
                        }
                        if ui
                            .small_button("↓")
                            .on_hover_text("Download this link")
                            .clicked()
                        {
                            download_request = Some(link.url.clone());
                        }
                    });
                    ui.small(egui::RichText::new(&link.url).weak());
                }
            }
        });

    if navigation_request.is_some() || download_request.is_some() {
        Some((navigation_request, download_request))
    } else {
        None
    }
}

fn bookmarks_panel(
    ui: &mut egui::Ui,
    bookmarks: &[Bookmark],
) -> (Option<String>, Option<String>) {
    let mut open_url = None;
    let mut remove_url = None;

    ui.horizontal(|ui| {
        ui.heading("Bookmarks");
        ui.small(format!("{} / 500 saved", bookmarks.len()));
    });

    if bookmarks.is_empty() {
        ui.label("No bookmarks yet. Open a page and select ☆ Bookmark.");
        return (None, None);
    }

    egui::ScrollArea::vertical()
        .max_height(190.0)
        .show(ui, |ui| {
            for bookmark in bookmarks {
                ui.horizontal(|ui| {
                    if ui.link(&bookmark.title).clicked() {
                        open_url = Some(bookmark.url.clone());
                    }
                    if ui.small_button("×").on_hover_text("Remove bookmark").clicked() {
                        remove_url = Some(bookmark.url.clone());
                    }
                });
                ui.small(egui::RichText::new(&bookmark.url).weak());
            }
        });

    (open_url, remove_url)
}

fn downloads_panel(ui: &mut egui::Ui, downloads: &[DownloadItem]) {
    ui.horizontal(|ui| {
        ui.heading("Downloads");
        ui.small("Saved to Downloads/BROWSEMEgg");
    });

    if downloads.is_empty() {
        ui.label("No downloads yet.");
        return;
    }

    for item in downloads.iter().rev().take(6) {
        ui.group(|ui| {
            ui.horizontal(|ui| {
                ui.label(format!("#{}  {}", item.id, item.state));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if let Some(total) = item.total {
                        ui.small(format!(
                            "{} / {}",
                            format_bytes(item.received),
                            format_bytes(total)
                        ));
                    } else {
                        ui.small(format_bytes(item.received));
                    }
                });
            });

            let progress = item
                .total
                .filter(|total| *total > 0)
                .map(|total| (item.received as f32 / total as f32).clamp(0.0, 1.0))
                .unwrap_or(0.0);
            if item.state == "Complete" {
                ui.add(egui::ProgressBar::new(1.0).show_percentage());
            } else if item.state == "Downloading" {
                ui.add(egui::ProgressBar::new(progress).show_percentage());
            }
            if let Some(path) = &item.saved_path {
                ui.small(path);
            } else {
                ui.small(&item.address);
            }
        });
    }
}

fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    if (bytes as f64) >= MB {
        format!("{:.1} MiB", bytes as f64 / MB)
    } else if (bytes as f64) >= KB {
        format!("{:.1} KiB", bytes as f64 / KB)
    } else {
        format!("{bytes} B")
    }
}

fn normalize_address(input: &str) -> Result<String, String> {
    let input = input.trim();
    if input.is_empty() {
        return Err("Enter a website address or search query.".to_owned());
    }

    if input.chars().any(char::is_whitespace) {
        let mut search = Url::parse("https://duckduckgo.com/")
            .map_err(|error| format!("Could not create search URL: {error}"))?;
        search.query_pairs_mut().append_pair("q", input);
        return Ok(search.to_string());
    }

    let candidate = if input.starts_with("http://") || input.starts_with("https://") {
        input.to_owned()
    } else {
        format!("https://{input}")
    };

    let url = Url::parse(&candidate).map_err(|error| format!("Invalid address: {error}"))?;
    if !matches!(url.scheme(), "http" | "https") || url.host_str().is_none() {
        return Err("Only HTTP and HTTPS website addresses are supported.".to_owned());
    }
    Ok(url.to_string())
}
