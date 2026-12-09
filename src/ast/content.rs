#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Content {
    pub blocks: Vec<ContentBlock>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ContentBlock {
    Paragraph(InlineText),
    BulletList(Vec<InlineText>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InlineText {
    pub parts: Vec<Inline>,
    pub raw: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Inline {
    Text(String),
    Bold(String),
    Italic(String),
    NerdFont(String),
    Link { label: String, href: String },
}

impl ToString for Inline {
    fn to_string(&self) -> String {
        match self {
            Self::Text(text) => text.to_string(),
            Self::Bold(text) => format!("**{text}**"),
            Self::Italic(text) => format!("*{text}*"),
            Self::NerdFont(text) => format!("`{text}`"),
            Self::Link { label, href } => format!("[{label}]({href})"),
        }
    }
}
