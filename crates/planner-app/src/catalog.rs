//! A read-only snapshot of the idea tree that every screen shares, so rows can show where a task or a
//! note belongs ("Renovarea bucătăriei > Mobilă la comandă") without asking the database while drawing.

use std::collections::HashMap;

use planner_core::{Engine, Error, Idea, IdeaColor, LinkKind, NoteFilter};

/// A note as far as other screens need it: to show "Note legate" and jump to the note.
#[derive(Debug, Clone)]
pub struct NoteRef {
    pub id: String,
    pub title: String,
    pub links: Vec<(LinkKind, String)>,
}

#[derive(Debug, Default)]
pub struct Catalog {
    /// Notes that are not archived.
    pub notes: Vec<NoteRef>,
    /// Active (not archived) ideas, parents before children.
    pub ideas: Vec<Idea>,
    index: HashMap<String, usize>,
}

impl Catalog {
    pub fn load(engine: &Engine) -> Result<Self, Error> {
        let mut catalog = Self::from_ideas(engine.list_ideas(false)?);
        catalog.notes = engine
            .list_notes(&NoteFilter::default())?
            .into_iter()
            .map(|n| NoteRef {
                id: n.id,
                title: n.title,
                links: n.links.into_iter().map(|l| (l.target_kind, l.target_id)).collect(),
            })
            .collect();
        Ok(catalog)
    }

    /// Notes linked to this idea or task.
    pub fn notes_for(&self, kind: LinkKind, id: &str) -> Vec<&NoteRef> {
        self.notes
            .iter()
            .filter(|n| n.links.iter().any(|(k, t)| *k == kind && t == id))
            .collect()
    }

    pub fn from_ideas(ideas: Vec<Idea>) -> Self {
        let index = ideas.iter().enumerate().map(|(n, i)| (i.id.clone(), n)).collect();
        Self {
            notes: Vec::new(),
            ideas,
            index,
        }
    }

    pub fn get(&self, id: &str) -> Option<&Idea> {
        self.index.get(id).map(|&n| &self.ideas[n])
    }

    /// The theme at the top of an idea.
    pub fn theme(&self, id: &str) -> Option<&Idea> {
        let mut idea = self.get(id)?;
        while let Some(parent) = idea.parent_id.as_deref().and_then(|p| self.get(p)) {
            idea = parent;
        }
        Some(idea)
    }

    /// The label color of the theme an idea belongs to.
    pub fn color(&self, id: &str) -> IdeaColor {
        let mut cursor = self.get(id);
        while let Some(idea) = cursor {
            if let Some(color) = idea.color {
                return color;
            }
            cursor = idea.parent_id.as_deref().and_then(|p| self.get(p));
        }
        IdeaColor::Gray
    }

    pub fn title(&self, id: &str) -> &str {
        self.get(id).map_or("", |i| i.title.as_str())
    }

    /// "Theme > Subtheme > Topic", from the top down. Empty when the idea is unknown (archived).
    pub fn breadcrumb(&self, id: &str) -> String {
        let mut parts = Vec::new();
        let mut cursor = self.get(id);
        while let Some(idea) = cursor {
            parts.push(idea.title.as_str());
            cursor = idea.parent_id.as_deref().and_then(|p| self.get(p));
        }
        parts.reverse();
        parts.join(" > ")
    }

    /// The breadcrumbs of several ideas, joined by " · " (used by tests).
    #[cfg(test)]
    pub fn breadcrumbs(&self, ids: &[String]) -> String {
        let all: Vec<String> = ids
            .iter()
            .map(|id| self.breadcrumb(id))
            .filter(|b| !b.is_empty())
            .collect();
        all.join(" · ")
    }
}
