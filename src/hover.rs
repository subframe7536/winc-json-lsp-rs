/// Schema-driven hover provider.
///
/// Shows schema description, type, default, enum values, and JSON path
/// when hovering over a key or value.
use std::sync::Arc;

use crate::document::Document;
use crate::schema::types::*;
use crate::tree::{self, kinds};
use lsp_types::*;

/// Produce hover information at a byte offset.
pub fn hover(doc: &Document, offset: usize, schema: Option<&Arc<JsonSchema>>) -> Option<Hover> {
    let node = tree::node_at_offset(&doc.tree, offset)?;

    let mut sections: Vec<String> = Vec::new();

    // Compute path segments once, reuse for display and schema resolution.
    let path_segments = tree::json_path(node, doc.source());

    // JSON path.
    if !path_segments.is_empty() {
        // Single allocation: `/<seg>/<seg>` wrapped in backticks.
        let cap = 2 + path_segments.iter().map(|s| 1 + s.len()).sum::<usize>();
        let mut pointer = String::with_capacity(cap);
        pointer.push('`');
        for seg in &path_segments {
            pointer.push('/');
            pointer.push_str(seg);
        }
        pointer.push('`');
        sections.push(pointer);
    }

    // Schema info.
    if let Some(root_schema) = schema
        && let candidates = resolve_schemas_with_path(&path_segments, root_schema)
        && !candidates.is_empty()
    {
        // Metadata may live on a `$ref` target or another allOf member; take the
        // first schema, in order, that defines each field.
        let chain: Vec<Arc<JsonSchema>> = candidates.iter().flat_map(|c| c.ref_chain()).collect();
        let first = |f: &dyn Fn(&JsonSchema) -> bool| chain.iter().find(|s| f(s)).cloned();

        if let Some(s) = first(&|s| s.markdown_description.is_some() || s.description.is_some()) {
            let desc = s.markdown_description.as_deref().or(s.description.as_deref());
            sections.push(desc.unwrap_or_default().to_string());
        }

        if let Some(s) = first(&|s| !s.types.is_empty()) {
            let types: Vec<&str> = s.types.iter().map(|t| t.as_str()).collect();
            sections.push(format!("Type: `{}`", types.join(" | ")));
        }

        if let Some(def) = first(&|s| s.default.is_some()).and_then(|s| s.default.clone()) {
            sections.push(format!("Default: `{def}`"));
        }

        if let Some(s) = first(&|s| !s.enum_values.is_empty())
            && s.enum_values.len() <= 20
        {
            let vals: Vec<String> = s.enum_values.iter().map(|v| format!("`{v}`")).collect();
            sections.push(format!("Allowed values: {}", vals.join(", ")));
        }

        if let Some(s) = first(&|s| s.deprecated) {
            let msg = s.deprecation_message.as_deref().unwrap_or("Deprecated");
            sections.push(format!("**Deprecated:** {msg}"));
        }
    }

    // Current value.
    match node.kind() {
        kinds::STRING => {
            if let Some(s) = tree::string_value(node, doc.source())
                && s.len() < 200
            {
                sections.push(format!("Value: `\"{s}\"`"));
            }
        }
        kinds::NUMBER | kinds::TRUE | kinds::FALSE | kinds::NULL => {
            if let Ok(text) = node.utf8_text(doc.source()) {
                sections.push(format!("Value: `{text}`"));
            }
        }
        _ => {}
    }

    if sections.is_empty() {
        return None;
    }

    let range = doc.range_of(node.start_byte(), node.end_byte());

    Some(Hover {
        contents: HoverContents::Markup(MarkupContent {
            kind: MarkupKind::Markdown,
            value: sections.join("\n\n"),
        }),
        range: Some(range),
    })
}

/// All schemas that apply at `path`, following every matching branch.
fn resolve_schemas_with_path(path: &[String], root_schema: &Arc<JsonSchema>) -> Vec<Arc<JsonSchema>> {
    let mut current = vec![root_schema.clone()];
    for seg in path {
        let mut next = Vec::new();
        for schema in &current {
            schema.collect_path_segment(seg, &mut next);
        }
        // Drop duplicates and keep the list small for wide schemas.
        let mut unique: Vec<Arc<JsonSchema>> = Vec::new();
        for s in next {
            if !unique.iter().any(|u| Arc::ptr_eq(u, &s)) && unique.len() < 64 {
                unique.push(s);
            }
        }
        if unique.is_empty() {
            return unique;
        }
        current = unique;
    }
    current
}
