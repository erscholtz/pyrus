/// Space above an invoke that doesn't start a section, in points.
pub const ENTRY_GAP: f32 = 3.0;
/// Space above an invoke whose layout has a `---` rule, in points.
pub const SECTION_GAP: f32 = 6.0;

#[derive(Debug, Clone, PartialEq)]
pub struct Hir {
    pub file: String,
    pub config: Config,
    pub invokes: Vec<Invoke>,
}

impl Hir {
    pub fn new(file: &str) -> Self {
        Self {
            file: file.to_string(),
            config: Config::default(),
            invokes: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DocType {
    A4,
    Letter,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DocOrientation {
    Portrait,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Config {
    pub doc_type: DocType,
    pub orientation: DocOrientation,
    pub top_margin: f32,
    pub bottom_margin: f32,
    pub left_margin: f32,
    pub right_margin: f32,
    pub padding: usize,
}

impl Config {
    pub fn new(
        doc_type: DocType,
        doc_orientation: DocOrientation,
        top: f32,
        bottom: f32,
        left: f32,
        right: f32,
        padding: usize,
    ) -> Self {
        Self {
            doc_type,
            orientation: doc_orientation,
            top_margin: top,
            bottom_margin: bottom,
            left_margin: left,
            right_margin: right,
            padding: padding,
        }
    }
}

impl Default for Config {
    fn default() -> Self {
        Self {
            doc_type: DocType::Letter,
            orientation: DocOrientation::Portrait,
            top_margin: 40 as f32,
            bottom_margin: 40 as f32,
            left_margin: 40 as f32,
            right_margin: 40 as f32,
            padding: 1,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Invoke {
    pub name: String,
    pub before: f32,
    pub after: f32,
    pub rows: Vec<Row>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Row {
    Cells(Vec<Cell>),
    Rule, // ---
}

#[derive(Debug, Clone, PartialEq)]
pub struct Cell {
    pub alignment: Align,
    pub paragraphs: Vec<Paragraph>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Align {
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Paragraph {
    pub bulleted: bool,
    pub content: String,
    pub spans: Vec<Span>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Span {
    pub text: String,
    pub style: Style,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Style {
    pub font: Font,
    pub size: Sizing,
    pub link: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Sizing {
    Sm,
    Md,
    Lg,
    Xl,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Font {
    Serif,
    Bold,
    Italic,
    Nerd,
}
