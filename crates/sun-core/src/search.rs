use crate::apps::AppEntry;
use crate::match_rank::{self, Match, Tier};
use serde::Serialize;
use std::borrow::Cow;

#[derive(Debug, Clone, Serialize)]
pub struct Ranked<T> {
    pub item: T,
    pub score: i64,
}

pub fn rank(query: &str, items: &[AppEntry]) -> Vec<Ranked<AppEntry>> {
    rank_with_usage(query, items, &|_| 0)
}

pub fn rank_with_usage(
    query: &str,
    items: &[AppEntry],
    usage: &dyn Fn(&str) -> i64,
) -> Vec<Ranked<AppEntry>> {
    let needle = searchable(query);
    let query_len = needle.chars().count() as i64;
    let mut hits: Vec<(bool, Ranked<AppEntry>)> = items
        .iter()
        .filter_map(|item| {
            let (matched_by_name, hit) = best_app_match(item, &needle, query_len)?;
            Some((
                matched_by_name,
                Ranked {
                    item: item.clone(),
                    score: hit.rank(),
                },
            ))
        })
        .collect();
    hits.sort_unstable_by(|(a_name, a), (b_name, b)| {
        b_name
            .cmp(a_name)
            .then_with(|| b.score.cmp(&a.score))
            .then_with(|| usage(&b.item.path).cmp(&usage(&a.item.path)))
            .then_with(|| a.item.name.to_lowercase().cmp(&b.item.name.to_lowercase()))
            .then_with(|| a.item.path.cmp(&b.item.path))
    });
    hits.into_iter().map(|(_, hit)| hit).collect()
}

fn best_app_match(item: &AppEntry, needle: &str, query_len: i64) -> Option<(bool, Match)> {
    let name_match = match_rank::score(&searchable(&item.name), needle);
    if name_match.admits(Tier::High, query_len) {
        return Some((true, name_match));
    }
    item.keywords
        .iter()
        .map(|keyword| match_rank::score(&searchable(keyword), needle))
        .filter(|candidate| candidate.admits(Tier::High, query_len))
        .max_by_key(|candidate| candidate.rank())
        .map(|matched| (false, matched))
}

pub(crate) fn write_searchable(text: &str, buffer: &mut String) {
    buffer.clear();
    buffer.extend(
        text.chars()
            .map(|ch| if ch.is_ascii() && ch != '\\' { ch } else { '/' }),
    );
}

pub(crate) fn searchable(text: &str) -> Cow<'_, str> {
    if text.is_ascii() && !text.contains('\\') {
        return Cow::Borrowed(text);
    }
    let mut folded = String::with_capacity(text.len());
    write_searchable(text, &mut folded);
    Cow::Owned(folded)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(name: &str, path: &str, keywords: &[&str]) -> AppEntry {
        AppEntry {
            name: name.into(),
            path: path.into(),
            source: "start-menu",
            category: "Other",
            icon: None,
            keywords: keywords.iter().map(|word| (*word).to_string()).collect(),
        }
    }

    #[test]
    fn a_keyword_alias_finds_an_app_whose_name_does_not_match() {
        let items = [
            app("Visual Studio Code", "code.lnk", &["vsc", "code"]),
            app("Notepad", "notepad.lnk", &[]),
        ];
        let hits = rank_with_usage("vsc", &items, &|_| 0);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].item.name, "Visual Studio Code");
    }

    #[test]
    fn a_name_match_beats_a_keyword_match_of_the_same_quality() {
        let items = [
            app("Code Editor", "a.lnk", &[]),
            app("Text Tool", "b.lnk", &["editor"]),
        ];
        let hits = rank_with_usage("editor", &items, &|_| 0);
        assert_eq!(hits[0].item.name, "Code Editor");
        assert!(
            hits[1].score > hits[0].score,
            "the alias alone scores higher"
        );
    }

    #[test]
    fn weak_matches_are_dropped_instead_of_ranked_last() {
        let items = [
            app("Settings", "settings.lnk", &[]),
            app("Terminal", "t.lnk", &[]),
        ];
        assert!(rank_with_usage("tti", &items, &|_| 0).is_empty());

        assert!(rank_with_usage("cfg", &items, &|_| 0).is_empty());
    }

    #[test]
    fn usage_breaks_ties_without_ever_beating_a_better_match() {
        let items = [
            app("Codec", "codec.lnk", &[]),
            app("Codes", "codes.lnk", &[]),
        ];
        let plain = rank_with_usage("code", &items, &|_| 0);
        assert_eq!(plain[0].item.name, "Codec");
        assert_eq!(plain[0].score, plain[1].score, "a genuine score tie");
        let used = rank_with_usage("code", &items, &|path| {
            if path == "codes.lnk" {
                4
            } else {
                0
            }
        });
        assert_eq!(used[0].item.name, "Codes", "a habit wins an exact tie");

        let items = [
            app("Code", "code.lnk", &[]),
            app("Colour Decoder", "decoder.lnk", &[]),
        ];
        let exact = rank_with_usage("code", &items, &|path| {
            if path == "decoder.lnk" {
                50
            } else {
                0
            }
        });
        assert_eq!(exact[0].item.name, "Code", "score outranks usage");
    }

    #[test]
    fn equal_scores_are_ordered_deterministically() {
        let items = [app("Photos", "p.lnk", &[]), app("Phones", "h.lnk", &[])];
        let first = rank_with_usage("pho", &items, &|_| 0);
        let second = rank_with_usage("pho", &items, &|_| 0);
        let names = |hits: &[Ranked<AppEntry>]| {
            hits.iter()
                .map(|hit| hit.item.name.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(first[0].score, first[1].score, "a genuine score tie");
        assert_eq!(names(&first), vec!["Phones", "Photos"]);
        assert_eq!(names(&first), names(&second));
    }

    #[test]
    fn a_non_ascii_name_stays_findable() {
        let items = [app("Café", "cafe.lnk", &[]), app("Notes", "notes.lnk", &[])];
        assert_eq!(rank_with_usage("café", &items, &|_| 0)[0].item.name, "Café");
        assert_eq!(rank_with_usage("caf", &items, &|_| 0)[0].item.name, "Café");
    }

    #[test]
    fn an_empty_query_admits_nothing() {
        let items = [app("Notepad", "notepad.lnk", &[])];
        assert!(rank_with_usage("", &items, &|_| 0).is_empty());
    }

    #[test]
    fn a_weak_alias_does_not_admit_the_app() {
        let items = [app("Text Tool", "b.lnk", &["Settings"])];
        assert!(rank_with_usage("tti", &items, &|_| 0).is_empty());
    }
}
