use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct EmojiItem {
    pub emoji: String,
    pub name: String,
    pub keywords: String,
}

const EMOJI_JSON: &str = include_str!("../assets/emojis.json");

pub fn all() -> &'static [EmojiItem] {
    static DATA: std::sync::OnceLock<Vec<EmojiItem>> = std::sync::OnceLock::new();
    DATA.get_or_init(|| {
        #[derive(serde::Deserialize)]
        struct Raw {
            emoji: String,
            name: String,
            keywords: String,
        }
        let raw: Vec<Raw> = serde_json::from_str(EMOJI_JSON).unwrap_or_else(|error| {
            eprintln!("Emoji dataset could not be parsed: {error}");
            Vec::new()
        });
        raw.into_iter()
            .map(
                |Raw {
                     emoji,
                     name,
                     keywords,
                 }| EmojiItem {
                    emoji,
                    name,
                    keywords,
                },
            )
            .collect()
    })
}
