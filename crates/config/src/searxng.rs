use serde::Deserialize;

#[derive(Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Searxng {
    pub enabled: bool,
    pub url: String,
    pub fetch_max_bytes: usize,
    pub fetch_timeout_seconds: usize,
    pub fetch_max_redirects: usize,
    pub search_timeout_seconds: usize,
    pub allowed_private_cidrs: Vec<String>,
    pub categories: Vec<String>,
}

impl Default for Searxng {
    fn default() -> Self {
        Self {
            enabled: false,
            url: "http://localhost:8080".into(),
            fetch_max_bytes: 10485760,
            fetch_timeout_seconds: 15,
            fetch_max_redirects: 5,
            search_timeout_seconds: 15,
            allowed_private_cidrs: Vec::new(),
            categories: [
                "general",
                "images",
                "videos",
                "news",
                "map",
                "music",
                "it",
                "science",
                "files",
                "social media",
            ]
            .into_iter()
            .map(String::from)
            .collect(),
        }
    }
}
