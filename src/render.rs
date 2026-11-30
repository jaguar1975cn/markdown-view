//! Markdown -> HTML rendering.

use pulldown_cmark::{CowStr, Event, HeadingLevel, Options, Parser, Tag, TagEnd, html};
use std::collections::HashMap;
use std::path::Path;

pub fn options() -> Options {
    Options::ENABLE_TABLES
        | Options::ENABLE_FOOTNOTES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_HEADING_ATTRIBUTES
        | Options::ENABLE_GFM
        | Options::ENABLE_DEFINITION_LIST
}

/// GitHub-style heading slug.
fn slugify(text: &str) -> String {
    let mut s = String::new();
    for c in text.trim().chars() {
        if c.is_alphanumeric() || c == '_' || c == '-' {
            s.extend(c.to_lowercase());
        } else if c == ' ' {
            s.push('-');
        }
    }
    s
}

/// Rewrite an image URL so that local files are served via the `/__abs/` route.
fn rewrite_image_url(url: &str, base_dir: Option<&Path>) -> Option<String> {
    let lower = url.to_ascii_lowercase();
    if lower.starts_with("http:")
        || lower.starts_with("https:")
        || lower.starts_with("data:")
        || lower.starts_with("blob:")
        || url.starts_with('#')
        || url.starts_with("//")
    {
        return None;
    }
    let (raw, _) = crate::split_fragment(url);
    let path = crate::resolve_local(raw, base_dir)?;
    Some(crate::abs_url(&path))
}

pub fn render(markdown: &str, base_dir: Option<&Path>) -> String {
    let parser = Parser::new_ext(markdown, options());
    let mut events: Vec<Event> = parser.collect();

    // Assign ids to headings (GitHub-style, deduplicated).
    let mut used: HashMap<String, usize> = HashMap::new();
    let mut i = 0;
    while i < events.len() {
        if let Event::Start(Tag::Heading { id: None, .. }) = &events[i] {
            let mut text = String::new();
            let mut j = i + 1;
            while j < events.len() {
                match &events[j] {
                    Event::End(TagEnd::Heading(_)) => break,
                    Event::Text(t) | Event::Code(t) => text.push_str(t),
                    _ => {}
                }
                j += 1;
            }
            let base = slugify(&text);
            let n = used.entry(base.clone()).or_insert(0);
            let slug = if *n == 0 {
                base.clone()
            } else {
                format!("{base}-{n}")
            };
            *n += 1;
            if let Event::Start(Tag::Heading {
                level,
                classes,
                attrs,
                ..
            }) = std::mem::replace(&mut events[i], Event::SoftBreak)
            {
                let level: HeadingLevel = level;
                events[i] = Event::Start(Tag::Heading {
                    level,
                    id: Some(CowStr::from(slug)),
                    classes,
                    attrs,
                });
            }
        }
        i += 1;
    }

    // Rewrite local image paths.
    for ev in events.iter_mut() {
        if let Event::Start(Tag::Image { dest_url, .. }) = ev
            && let Some(new) = rewrite_image_url(dest_url, base_dir)
        {
            *dest_url = CowStr::from(new);
        }
    }

    let mut out = String::with_capacity(markdown.len() * 2);
    html::push_html(&mut out, events.into_iter());
    out
}
