//! Select prompt rows from the P25 pool. Document frequency includes active rows
//! below the cutoff, so changing the injection budget cannot change rarity.
use super::lexical::{content_words, tokens};
use super::tiered::{TieredEntry, TieredHit};
use std::collections::{HashMap, HashSet};

pub(super) fn select<'a>(
    query: &str,
    corpus: impl Iterator<Item = &'a TieredEntry>,
    candidates: Vec<TieredHit>,
    limit: usize,
) -> Vec<TieredHit> {
    let words = content_words(query);
    let query_set: HashSet<_> = words.iter().map(String::as_str).collect();
    let mut df: HashMap<String, usize> = HashMap::new();
    let mut count = 0usize;
    for entry in corpus {
        count += 1;
        for word in content_words(&entry.text) {
            *df.entry(word).or_default() += 1;
        }
    }
    let query_tokens = tokens(query);
    let pairs: HashSet<_> = query_tokens
        .windows(2)
        .filter(|p| {
            p.iter()
                .all(|w| w.is_ascii() && query_set.contains(w.as_str()))
        })
        .collect();
    let mut scored = Vec::new();
    for hit in candidates {
        let mut score = 0.0;
        let mut rare = false;
        let mut rare_fragment = false;
        let context: HashSet<_> = content_words(&hit.entry.text)
            .into_iter()
            .filter(|w| {
                !query_set.contains(w.as_str())
                    && w.chars().count() > 1
                    && df[w].saturating_mul(df[w]) <= count
            })
            .collect();
        for w in content_words(&hit.entry.text) {
            if !query_set.contains(w.as_str()) {
                continue;
            }
            let Some(&freq) = df.get(w.as_str()) else {
                continue;
            };
            // A shared Han character alone is weaker than a contiguous bigram.
            let whole = w.chars().count() > 1;
            rare |= whole && freq.saturating_mul(freq) <= count;
            rare_fragment |= !whole && freq.saturating_mul(freq) <= count;
            let idf = ((count + 1) as f64 / (freq as f64 + 0.5)).ln();
            score += if whole { idf } else { idf / 2.0 };
        }
        let adjacent = tokens(&hit.entry.text)
            .windows(2)
            .any(|p| pairs.contains(p));
        let corroborated = hit.keyword_overlap > 1;
        scored.push((
            hit,
            rare || adjacent || corroborated,
            score,
            adjacent,
            context,
            rare_fragment,
        ));
    }
    scored.sort_by(|a, b| b.1.cmp(&a.1).then(b.3.cmp(&a.3)).then(b.2.total_cmp(&a.2)));
    // Related rows can corroborate a weak query match via a second rare term.
    let anchors: HashSet<_> = scored
        .iter()
        .take_while(|s| s.2 == scored[0].2 && s.3 == scored[0].3)
        .flat_map(|s| s.4.iter().cloned())
        .collect();
    let best = scored[0].2;
    let fragment_only = !scored.iter().any(|s| s.1);
    scored.retain(|s| s.1 || s.2 >= best || (fragment_only && s.5) || !s.4.is_disjoint(&anchors));
    scored.into_iter().take(limit).map(|s| s.0).collect()
}

#[cfg(test)]
mod tests {
    use crate::memory::tiered::{MemoryTierVariant::LongTerm, TieredMemory};

    #[test]
    fn phrase_and_rare_single_survive_common_word_noise() {
        let mut memory = TieredMemory::new();
        for detail in ["amber", "paper", "ink", "velvet", "cloth", "stone"] {
            memory.insert(LongTerm, format!("ledger {detail}"), "");
        }
        let phrase = memory.insert(LongTerm, "lunar ledger", "");
        let rare = memory.insert(LongTerm, "feldspar", "");
        let query = "lunar ledger feldspar";
        assert_eq!(memory.progressive_retrieve(query, 12).len(), 8);
        let ids: Vec<_> = memory
            .injection_hits(query, 12)
            .into_iter()
            .map(|h| h.entry.id)
            .collect();
        assert_eq!(ids, [phrase, rare]);
    }

    #[test]
    fn rare_character_is_evidence_when_there_is_no_matching_word() {
        let mut memory = TieredMemory::new();
        memory.insert(LongTerm, "星图", "");
        let rare = memory.insert(LongTerm, "锆石", "");
        memory.insert(LongTerm, "星空", "");
        memory.insert(LongTerm, "树木", "");
        let hits = memory.injection_hits("锆星", 5);
        assert!(hits.iter().any(|hit| hit.entry.id == rare));
    }
}
