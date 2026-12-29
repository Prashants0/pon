//! Local names and labels have an expansion context. Item lookup, field
//! selection and method lookup still use the spelling alone. Interpolated
//! tokens keep their old context, including names inside format strings.
use super::{HashMap, Map, Parser};
use crate::{Item, Sigs};

#[derive(Clone, Copy)]
pub(crate) struct Origin {
    pub start: u32,
    pub end: u32,
    pub context: usize,
    pub definition: u32,
    /// Invisible expression delimiter, with whether it encloses a literal.
    pub fragment: Option<bool>,
}
pub(crate) type Table = HashMap<String, Vec<Origin>>;

impl Sigs {
    pub fn set_origins(&mut self, map: Option<&Map>, items: &[Item]) {
        self.origins = None;
        let Some(map) = map else { return };
        let mut all = Vec::new();
        for e in &map.edits {
            for &o in &e.origins {
                let def = map.definitions[o.context];
                let i = map.edits.partition_point(|e| e.start < def);
                let definition = map.edits.get(i).map_or(0, |e| e.at);
                all.push(Origin {
                    start: o.start + e.at,
                    end: o.end + e.at,
                    definition,
                    ..o
                });
            }
        }
        if all.is_empty() {
            return;
        }
        let mut table = Table::new();
        for item in items {
            let first = all.partition_point(|o| o.start < item.start);
            let end = all.partition_point(|o| o.start < item.end);
            if first >= end {
                continue;
            }
            let origins = all[first..end]
                .iter()
                .map(|o| Origin {
                    start: o.start - item.start,
                    end: o.end - item.start,
                    definition: o.definition.saturating_sub(item.start),
                    ..*o
                })
                .collect();
            table.insert(item.name.clone(), origins);
        }
        self.origins = Some(Box::new(table));
    }
}

impl Parser<'_> {
    pub(crate) fn interpolated(&self, start: u32) -> Option<bool> {
        let origins = self.origins?;
        let i = origins.binary_search_by_key(&start, |o| o.start).ok()?;
        origins[i].fragment
    }
    pub(crate) fn assertion_text(&self, start: u32, end: u32) -> std::borrow::Cow<'_, [u8]> {
        let src = self.src(start, end);
        let Some(origins) = self.origins else {
            return src.into();
        };
        let mut text = src.to_vec();
        for o in origins {
            if o.fragment.is_some() && (start..end).contains(&o.start) {
                text[(o.start - start) as usize] = b' '
            }
        }
        text.into()
    }

    #[inline]
    pub(crate) fn sees(&self, use_at: u32, binding: u32) -> bool {
        let Some(origins) = self.origins else {
            return true;
        };
        visible(origins, use_at, binding)
    }
}
fn visible(origins: &[Origin], use_at: u32, binding: u32) -> bool {
    let at = |pos| {
        origins
            .get(origins.partition_point(|o| o.end <= pos))
            .filter(|o| o.start <= pos)
    };
    match (at(use_at), at(binding)) {
        (None, None) => true,
        (Some(a), Some(b)) => a.context == b.context,
        // A local macro can see names already in scope at its definition.
        (Some(a), None) => binding < a.definition,
        _ => false,
    }
}
