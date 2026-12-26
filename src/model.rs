#[derive(Clone, Debug)]
pub enum BlockKind {
    Heading1,
    Heading2,
    Heading3,
    Paragraph,
    ListItem,
    Code,
    Quote,
}

#[derive(Clone, Debug)]
pub struct TextBlock {
    pub kind: BlockKind,
    pub text: String,
}

#[derive(Clone, Debug)]
pub struct PageLink {
    pub text: String,
    pub url: String,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Bookmark {
    pub title: String,
    pub url: String,
}

#[derive(Clone, Debug)]
pub struct BrowserPage {
    pub url: String,
    pub title: String,
    pub blocks: Vec<TextBlock>,
    pub links: Vec<PageLink>,
}

pub enum AppEvent {
    PageLoaded {
        request_id: u64,
        result: Result<BrowserPage, String>,
    },
    DownloadProgress {
        id: u64,
        received: u64,
        total: Option<u64>,
    },
    DownloadFinished {
        id: u64,
        result: Result<String, String>,
    },
}
