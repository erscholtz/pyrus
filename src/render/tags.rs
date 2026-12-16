//! Logical structure for the rendered PDF: the tag tree (tagged PDF) and the
//! outline (bookmarks).
//!
//! The renderer draws content in reading order and reports, as it goes, which
//! invoke it is in and what it drew. This module turns that stream into
//! `Sect > H2, Div > H3, P, L > LI > Lbl + LBody` and a matching outline.

use std::num::NonZeroU16;

use krilla::destination::XyzDestination;
use krilla::geom::Point;
use krilla::outline::{Outline, OutlineNode};
use krilla::tagging::{Identifier, Tag, TagGroup, TagKind, TagTree};

use crate::layout::InvokeRole;

/// A tag tree node whose link annotations may not exist yet. Annotations can
/// only be added to the page once its surface is finished, so links refer to
/// their annotation by index and are resolved in [`Structure::finish`].
pub enum Node {
    Leaf(Identifier),
    Annot(usize),
    Group(TagKind, Vec<Node>),
}

impl Node {
    pub fn group(tag: impl Into<TagKind>, children: Vec<Node>) -> Self {
        Node::Group(tag.into(), children)
    }

    fn resolve(self, annots: &[Identifier]) -> krilla::tagging::Node {
        match self {
            Node::Leaf(id) => id.into(),
            Node::Annot(index) => annots[index].clone().into(),
            Node::Group(tag, children) => TagGroup::with_children(
                tag,
                children.into_iter().map(|c| c.resolve(annots)).collect(),
            )
            .into(),
        }
    }
}

/// Heading level for a block, given its invoke's role and where it sits in
/// that invoke. Only the first row is ever a heading; for entries only its
/// first cell (the title, not the date beside it).
pub fn heading_level(role: InvokeRole, row: usize, cell: usize) -> Option<u16> {
    if row != 0 {
        return None;
    }
    match role {
        InvokeRole::Title => Some(1),
        InvokeRole::Section => Some(2),
        InvokeRole::Entry if cell == 0 => Some(3),
        InvokeRole::Entry | InvokeRole::Body => None,
    }
}

/// Builds the tag tree and outline as the renderer walks the page.
#[derive(Default)]
pub struct Structure {
    root: Vec<Node>,
    /// Children of the open `Sect`, if any.
    section: Option<Vec<Node>>,
    /// Children of the open entry `Div`, if any.
    entry: Option<Vec<Node>>,
    outline: Vec<OutlineNode>,
    outline_section: Option<OutlineNode>,
}

impl Structure {
    /// Called when the renderer reaches the first block of a new invoke.
    pub fn begin_invoke(&mut self, role: InvokeRole) {
        self.close_entry();
        match role {
            InvokeRole::Title => self.close_section(),
            InvokeRole::Section => {
                self.close_section();
                self.section = Some(Vec::new());
            }
            InvokeRole::Entry => self.entry = Some(Vec::new()),
            InvokeRole::Body => {}
        }
    }

    /// Add a block-level node to the innermost open container.
    pub fn push(&mut self, node: Node) {
        if let Some(entry) = &mut self.entry {
            entry.push(node);
        } else if let Some(section) = &mut self.section {
            section.push(node);
        } else {
            self.root.push(node);
        }
    }

    /// Add a heading, and an outline entry for levels 2 and 3.
    pub fn push_heading(&mut self, level: u16, title: String, children: Vec<Node>, at: Point) {
        let level = NonZeroU16::new(level).expect("heading levels start at 1");
        if level.get() >= 2 {
            let node = OutlineNode::new(title.clone(), XyzDestination::new(0, at));
            match (level.get(), &mut self.outline_section) {
                (2, slot) => *slot = Some(node.with_open(true)),
                (_, Some(section)) => section.push_child(node),
                (_, None) => self.outline.push(node),
            }
        }
        self.push(Node::group(Tag::Hn(level, Some(title)), children));
    }

    fn close_entry(&mut self) {
        if let Some(children) = self.entry.take() {
            self.push(Node::group(Tag::Div, children));
        }
    }

    fn close_section(&mut self) {
        self.close_entry();
        if let Some(children) = self.section.take() {
            self.root.push(Node::group(Tag::Section, children));
        }
        if let Some(node) = self.outline_section.take() {
            self.outline.push(node);
        }
    }

    /// Resolve link annotations and produce the final tag tree and outline.
    pub fn finish(mut self, annots: &[Identifier]) -> (TagTree, Outline) {
        self.close_section();
        let mut tree = TagTree::new();
        for node in self.root {
            tree.push(node.resolve(annots));
        }
        let mut outline = Outline::new();
        for node in self.outline {
            outline.push_child(node);
        }
        (tree, outline)
    }
}
