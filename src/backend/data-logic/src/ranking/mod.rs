//! Search ranking for the KRunner-style list (`docs/SEARCH.md` §5).
//!
//! Pure, deterministic logic:
//! - fixed group order Apps → Files → Websites → Web;
//! - match tiers exact → prefix → word-prefix → fuzzy → pinyin-initials;
//! - dedup of curated/indexed by resolved target (curated wins) and of files by
//!   full path;
//! - stable total order (group → tier → source → title length → title).
//!
//! Pinyin support here is **initials only** (v0.1); full pinyin is deliberately
//! not implemented (v0.2 per `docs/SEARCH.md` §5.2 and `DECISIONS.md`). The
//! converter is a trait so production can swap in a fuller implementation
//! without changing ranking.

use std::cmp::Ordering;

/// Fixed result group order (`docs/SEARCH.md` §5.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ResultGroup {
    /// Curated apps + app index.
    Apps,
    /// Files from the active provider.
    Files,
    /// Curated websites.
    Websites,
    /// Raw URL / web search.
    Web,
}

impl ResultGroup {
    /// All groups in display order.
    pub const ALL: [ResultGroup; 4] = [
        ResultGroup::Apps,
        ResultGroup::Files,
        ResultGroup::Websites,
        ResultGroup::Web,
    ];
}

/// Where a result came from (`docs/SEARCH.md` §3.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ResultSource {
    /// User-curated item; wins dedup against indexed results.
    Curated,
    /// App index entry.
    Indexed,
    /// Filesystem provider result.
    File,
    /// Web search / URL result.
    Web,
}

/// Match quality, best first (`docs/SEARCH.md` §5.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum MatchTier {
    /// Whole title/keyword equals the query (case-insensitive).
    Exact,
    /// Title/keyword starts with the query.
    Prefix,
    /// A word inside the title/keyword starts with the query.
    WordPrefix,
    /// Query characters appear in order inside the title/keyword.
    Fuzzy,
    /// Query matches the pinyin initials of the title/keyword (lowest tier).
    PinyinInitials,
}

/// One searchable candidate. The ranking layer never resolves targets itself;
/// it only orders and dedups what providers hand it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchResult {
    /// Display title.
    pub title: String,
    /// Fixed display group.
    pub group: ResultGroup,
    /// Provenance used for dedup precedence and ordering.
    pub source: ResultSource,
    /// Resolved target: path, URL, or AUMID. Used as the dedup key.
    pub target: String,
    /// Alternate names / Chinese aliases matched at the same tiers as the title.
    pub keywords: Vec<String>,
}

impl SearchResult {
    /// Build a candidate.
    pub fn new(
        title: impl Into<String>,
        group: ResultGroup,
        source: ResultSource,
        target: impl Into<String>,
    ) -> Self {
        Self {
            title: title.into(),
            group,
            source,
            target: target.into(),
            keywords: Vec::new(),
        }
    }

    /// Add alternate names matched along with the title.
    pub fn with_keywords(mut self, keywords: &[&str]) -> Self {
        self.keywords = keywords
            .iter()
            .map(|keyword| (*keyword).to_string())
            .collect();
        self
    }
}

/// A candidate that matched, with its best tier.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RankedResult {
    /// The original candidate.
    pub result: SearchResult,
    /// Best tier achieved by the title or any keyword.
    pub tier: MatchTier,
}

/// Converts text to pinyin initials for the lowest match tier.
///
/// v0.1 only needs initials; [`BasicPinyin`] covers a small common-character
/// table. Production can substitute a complete converter behind this trait.
pub trait PinyinConverter {
    /// Returns pinyin initials for Han characters and the original character
    /// for everything else. Case is not significant to callers.
    fn initials(&self, text: &str) -> String;
}

/// Small built-in initials table for common Chinese UI words.
///
/// The backend uses initials only. Unknown Han characters map to themselves
/// and match through the original-character tiers.
#[derive(Debug, Clone, Copy, Default)]
pub struct BasicPinyin;

impl BasicPinyin {
    /// Create the built-in converter.
    pub const fn new() -> Self {
        Self
    }
}

impl PinyinConverter for BasicPinyin {
    fn initials(&self, text: &str) -> String {
        text.chars().map(initial_for).collect()
    }
}

fn initial_for(ch: char) -> char {
    match ch {
        '微' => 'w',
        '信' => 'x',
        '网' => 'w',
        '易' => 'y',
        '云' => 'y',
        '音' => 'y',
        '乐' => 'y',
        '文' => 'w',
        '件' => 'j',
        '夹' => 'j',
        '计' => 'j',
        '算' => 's',
        '机' => 'j',
        '浏' => 'l',
        '览' => 'l',
        '器' => 'q',
        '设' => 's',
        '置' => 'z',
        '视' => 's',
        '频' => 'p',
        '图' => 't',
        '片' => 'p',
        '档' => 'd',
        '下' => 'x',
        '载' => 'z',
        '工' => 'g',
        '具' => 'j',
        '终' => 'z',
        '端' => 'd',
        '命' => 'm',
        '令' => 'l',
        '搜' => 's',
        '索' => 's',
        '应' => 'y',
        '用' => 'y',
        '游' => 'y',
        '戏' => 'x',
        '开' => 'k',
        '发' => 'f',
        '项' => 'x',
        '目' => 'm',
        '桌' => 'z',
        '面' => 'm',
        '回' => 'h',
        '收' => 's',
        '站' => 'z',
        '主' => 'z',
        '页' => 'y',
        '谷' => 'g',
        '歌' => 'g',
        '百' => 'b',
        '度' => 'd',
        '必' => 'b',
        '地' => 'd',
        '邮' => 'y',
        '箱' => 'x',
        '日' => 'r',
        '历' => 'l',
        '记' => 'j',
        '事' => 's',
        '本' => 'b',
        '聊' => 'l',
        '天' => 't',
        '窗' => 'c',
        '口' => 'k',
        '任' => 'r',
        '务' => 'w',
        '管' => 'g',
        '理' => 'l',
        '控' => 'k',
        '制' => 'z',
        '台' => 't',
        '显' => 'x',
        '示' => 's',
        '络' => 'l',
        '连' => 'l',
        '接' => 'j',
        '蓝' => 'l',
        '牙' => 'y',
        '量' => 'l',
        '电' => 'd',
        '源' => 'y',
        '睡' => 's',
        '眠' => 'm',
        '关' => 'g',
        '闭' => 'b',
        '重' => 'c',
        '启' => 'q',
        '行' => 'x',
        '提' => 't',
        '符' => 'f',
        '库' => 'k',
        '效' => 'x',
        '题' => 't',
        '亮' => 'l',
        '暗' => 'a',
        '中' => 'z',
        '英' => 'y',
        '语' => 'y',
        '言' => 'y',
        '更' => 'g',
        '新' => 'x',
        other => other,
    }
}

/// Classify how a title/keywords match a query; `None` when they do not match.
///
/// Tier precedence is deterministic: exact > prefix > word-prefix > fuzzy >
/// pinyin-initials. Title and keywords are both considered; the best tier wins.
pub fn classify(
    title: &str,
    keywords: &[String],
    query: &str,
    pinyin: &dyn PinyinConverter,
) -> Option<MatchTier> {
    let query = query.trim().to_lowercase();
    if query.is_empty() {
        return None;
    }

    let mut best: Option<MatchTier> = tier_for(title, &query, pinyin);
    for keyword in keywords {
        if let Some(tier) = tier_for(keyword, &query, pinyin) {
            best = Some(match best {
                Some(current) if current <= tier => current,
                _ => tier,
            });
        }
    }
    best
}

fn tier_for(text: &str, query_lower: &str, pinyin: &dyn PinyinConverter) -> Option<MatchTier> {
    let lower = text.to_lowercase();
    if lower == query_lower {
        return Some(MatchTier::Exact);
    }
    if lower.starts_with(query_lower) {
        return Some(MatchTier::Prefix);
    }
    if has_word_prefix(&lower, query_lower) {
        return Some(MatchTier::WordPrefix);
    }
    if !query_lower.chars().any(char::is_alphanumeric) {
        return None;
    }
    if is_subsequence(query_lower, &lower) {
        return Some(MatchTier::Fuzzy);
    }
    let initials = pinyin.initials(text).to_lowercase();
    if initials.is_empty() {
        return None;
    }
    if initials == query_lower
        || initials.starts_with(query_lower)
        || is_subsequence(query_lower, &initials)
    {
        return Some(MatchTier::PinyinInitials);
    }
    None
}

fn has_word_prefix(text_lower: &str, query_lower: &str) -> bool {
    text_lower
        .split(|ch: char| {
            ch.is_whitespace()
                || matches!(
                    ch,
                    '-' | '_' | '.' | '/' | '\\' | '(' | ')' | '[' | ']' | ':' | ',' | '+' | '&'
                )
        })
        .any(|word| !word.is_empty() && word.starts_with(query_lower))
}

fn is_subsequence(needle: &str, haystack: &str) -> bool {
    let mut haystack = haystack.chars();
    needle
        .chars()
        .all(|needle_char| haystack.any(|haystack_char| haystack_char == needle_char))
}

fn dedup_key(result: &SearchResult) -> (ResultGroup, String) {
    let target = result.target.trim().replace('\\', "/").to_lowercase();
    let target = target.trim_end_matches('/');
    let key = if target.is_empty() {
        format!("title:{}", result.title.trim().to_lowercase())
    } else {
        target.to_string()
    };
    (result.group, key)
}

/// Remove duplicate targets, preferring curated over indexed results.
///
/// Files dedupe by full path; curated/indexed results dedupe by resolved
/// target/AUMID. The first occurrence wins unless a curated result replaces an
/// indexed one, keeping the provider's return order otherwise.
pub fn dedup(candidates: Vec<SearchResult>) -> Vec<SearchResult> {
    let mut kept: Vec<SearchResult> = Vec::with_capacity(candidates.len());
    'candidate: for result in candidates {
        let key = dedup_key(&result);
        for existing in &mut kept {
            if dedup_key(existing) == key {
                if source_rank(result.source) < source_rank(existing.source) {
                    *existing = result;
                }
                continue 'candidate;
            }
        }
        kept.push(result);
    }
    kept
}

fn source_rank(source: ResultSource) -> u8 {
    match source {
        ResultSource::Curated => 0,
        ResultSource::Indexed => 1,
        ResultSource::File => 2,
        ResultSource::Web => 3,
    }
}

/// Rank candidates for a query.
///
/// Returns an empty list for a blank query. Candidates that do not match are
/// filtered out. Results are deduped first, then filtered and ordered by the
/// documented total order.
pub fn rank(
    query: &str,
    candidates: Vec<SearchResult>,
    pinyin: &dyn PinyinConverter,
) -> Vec<RankedResult> {
    let query = query.trim();
    if query.is_empty() {
        return Vec::new();
    }
    let mut ranked: Vec<RankedResult> = dedup(candidates)
        .into_iter()
        .filter_map(|result| {
            classify(&result.title, &result.keywords, query, pinyin)
                .map(|tier| RankedResult { result, tier })
        })
        .collect();
    ranked.sort_by(compare_ranked);
    ranked
}

fn compare_ranked(left: &RankedResult, right: &RankedResult) -> Ordering {
    left.result
        .group
        .cmp(&right.result.group)
        .then_with(|| left.tier.cmp(&right.tier))
        .then_with(|| source_rank(left.result.source).cmp(&source_rank(right.result.source)))
        .then_with(|| title_len(&left.result.title).cmp(&title_len(&right.result.title)))
        .then_with(|| left.result.title.cmp(&right.result.title))
}

fn title_len(title: &str) -> usize {
    title.trim().chars().count()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn result(title: &str, group: ResultGroup, source: ResultSource, target: &str) -> SearchResult {
        SearchResult::new(title, group, source, target)
    }

    fn titles(ranked: &[RankedResult]) -> Vec<&str> {
        ranked
            .iter()
            .map(|ranked| ranked.result.title.as_str())
            .collect()
    }

    fn tiers(ranked: &[RankedResult]) -> Vec<MatchTier> {
        ranked.iter().map(|ranked| ranked.tier).collect()
    }

    #[test]
    fn blank_query_returns_nothing() {
        let candidates = vec![result(
            "anything",
            ResultGroup::Apps,
            ResultSource::Curated,
            "x",
        )];
        assert!(rank("", candidates.clone(), &BasicPinyin).is_empty());
        assert!(rank("   ", candidates, &BasicPinyin).is_empty());
    }

    #[test]
    fn empty_candidates_return_nothing() {
        assert!(rank("query", Vec::new(), &BasicPinyin).is_empty());
    }

    #[test]
    fn match_tiers_follow_the_documented_order() {
        assert_eq!(
            classify("微信", &[], "微信", &BasicPinyin),
            Some(MatchTier::Exact)
        );
        assert_eq!(
            classify("微信", &[], "微", &BasicPinyin),
            Some(MatchTier::Prefix)
        );
        assert_eq!(
            classify("Visual Studio Code", &[], "studio", &BasicPinyin),
            Some(MatchTier::WordPrefix)
        );
        assert_eq!(
            classify("Visual Studio Code", &[], "vsc", &BasicPinyin),
            Some(MatchTier::Fuzzy)
        );
    }

    #[test]
    fn word_prefix_handles_separators() {
        for (title, query) in [
            ("Orbit-Hub", "hub"),
            ("Orbit_Hub", "hub"),
            ("orbit.hub", "hub"),
            ("Orbit/Hub", "hub"),
            ("Orbit Hub", "hub"),
            ("(Orbit) Hub", "hub"),
        ] {
            assert_eq!(
                classify(title, &[], query, &BasicPinyin),
                Some(MatchTier::WordPrefix),
                "{title} / {query}"
            );
        }
    }

    #[test]
    fn fuzzy_requires_in_order_characters() {
        assert_eq!(
            classify("aXbXc", &[], "abc", &BasicPinyin),
            Some(MatchTier::Fuzzy)
        );
        assert_eq!(classify("abc", &[], "acb", &BasicPinyin), None);
        assert_eq!(classify("abc", &[], "abcd", &BasicPinyin), None);
    }

    #[test]
    fn pinyin_initials_match_at_the_lowest_tier() {
        assert_eq!(
            classify("微信", &[], "wx", &BasicPinyin),
            Some(MatchTier::PinyinInitials)
        );
        assert_eq!(
            classify("网易云音乐", &[], "wyy", &BasicPinyin),
            Some(MatchTier::PinyinInitials)
        );
        // Subsequence of initials is still the lowest tier.
        assert_eq!(
            classify("微信", &[], "x", &BasicPinyin),
            Some(MatchTier::PinyinInitials)
        );
        assert_eq!(classify("微信", &[], "qq", &BasicPinyin), None);
    }

    #[test]
    fn chinese_characters_match_by_original_characters() {
        assert_eq!(
            classify("微信", &[], "信", &BasicPinyin),
            Some(MatchTier::Fuzzy)
        );
        assert_eq!(
            classify("微信", &[], "wx", &BasicPinyin),
            Some(MatchTier::PinyinInitials)
        );
    }

    #[test]
    fn keywords_are_matched_with_the_same_tiers() {
        let keywords = vec!["Chrome".to_string(), "谷歌浏览器".to_string()];
        assert_eq!(
            classify("浏览器", &keywords, "chr", &BasicPinyin),
            Some(MatchTier::Prefix)
        );
        assert_eq!(
            classify("浏览器", &keywords, "gl", &BasicPinyin),
            Some(MatchTier::PinyinInitials)
        );
        assert_eq!(classify("浏览器", &keywords, "zzz", &BasicPinyin), None);
    }

    #[test]
    fn best_tier_wins_between_title_and_keywords() {
        let keywords = vec!["Exact Name".to_string()];
        assert_eq!(
            classify("something else", &keywords, "exact name", &BasicPinyin),
            Some(MatchTier::Exact)
        );
    }

    #[test]
    fn matching_is_case_insensitive() {
        assert_eq!(
            classify("Google Chrome", &[], "GOOGLE", &BasicPinyin),
            Some(MatchTier::Prefix)
        );
        assert_eq!(
            classify("Google Chrome", &[], "chrome", &BasicPinyin),
            Some(MatchTier::WordPrefix)
        );
    }

    #[test]
    fn results_are_ordered_by_group_then_tier() {
        let candidates = vec![
            result("web", ResultGroup::Web, ResultSource::Web, "https://web"),
            result("file", ResultGroup::Files, ResultSource::File, "D:/file"),
            result(
                "site",
                ResultGroup::Websites,
                ResultSource::Curated,
                "https://site",
            ),
            result(
                "app",
                ResultGroup::Apps,
                ResultSource::Curated,
                "D:/app.exe",
            ),
            result(
                "web exact",
                ResultGroup::Web,
                ResultSource::Web,
                "https://exact",
            ),
        ];
        let ranked = rank("web", candidates, &BasicPinyin);
        assert_eq!(
            ranked[0].result.group,
            ResultGroup::Web,
            "only matching group entries are returned, ordered by group"
        );
        // Ranked list is globally sorted: group order is the primary key.
        let groups: Vec<ResultGroup> = ranked.iter().map(|ranked| ranked.result.group).collect();
        let mut sorted = groups.clone();
        sorted.sort();
        assert_eq!(groups, sorted);
    }

    #[test]
    fn tier_breaks_ties_within_a_group() {
        let candidates = vec![
            result(
                "Chrome Beta",
                ResultGroup::Apps,
                ResultSource::Curated,
                "a1",
            ),
            result("Chrome", ResultGroup::Apps, ResultSource::Curated, "a2"),
            result(
                "Google Chrome",
                ResultGroup::Apps,
                ResultSource::Curated,
                "a3",
            ),
        ];
        let ranked = rank("chrome", candidates, &BasicPinyin);
        assert_eq!(
            titles(&ranked),
            vec!["Chrome", "Chrome Beta", "Google Chrome"]
        );
        assert_eq!(
            tiers(&ranked),
            vec![MatchTier::Exact, MatchTier::Prefix, MatchTier::WordPrefix]
        );
    }

    #[test]
    fn curated_beats_indexed_at_the_same_tier() {
        let candidates = vec![
            result(
                "Notepad",
                ResultGroup::Apps,
                ResultSource::Indexed,
                "C:/notepad.exe",
            ),
            result(
                "Notepad",
                ResultGroup::Apps,
                ResultSource::Curated,
                "C:/notepad.exe",
            ),
        ];
        let ranked = rank("notepad", candidates, &BasicPinyin);
        assert_eq!(ranked.len(), 1, "same resolved target dedupes");
        assert_eq!(ranked[0].result.source, ResultSource::Curated);
    }

    #[test]
    fn curated_replaces_indexed_regardless_of_input_order() {
        let candidates = vec![
            result(
                "Editor",
                ResultGroup::Apps,
                ResultSource::Indexed,
                "C:/editor.exe",
            ),
            result(
                "Editor",
                ResultGroup::Apps,
                ResultSource::Curated,
                "c:\\editor.exe",
            ),
        ];
        let ranked = rank("editor", candidates, &BasicPinyin);
        assert_eq!(ranked.len(), 1);
        assert_eq!(ranked[0].result.source, ResultSource::Curated);
    }

    #[test]
    fn files_dedupe_by_normalized_full_path() {
        let candidates = vec![
            result(
                "report",
                ResultGroup::Files,
                ResultSource::File,
                "C:\\Docs\\Report.txt",
            ),
            result(
                "report",
                ResultGroup::Files,
                ResultSource::File,
                "c:/docs/report.txt",
            ),
        ];
        let ranked = rank("report", candidates, &BasicPinyin);
        assert_eq!(ranked.len(), 1);
    }

    #[test]
    fn same_target_in_different_groups_is_not_deduped() {
        let candidates = vec![
            result(
                "hub",
                ResultGroup::Apps,
                ResultSource::Curated,
                "C:/hub.exe",
            ),
            result("hub", ResultGroup::Files, ResultSource::File, "C:/hub.exe"),
        ];
        let ranked = rank("hub", candidates, &BasicPinyin);
        assert_eq!(ranked.len(), 2);
    }

    #[test]
    fn title_length_is_the_last_meaningful_key() {
        let candidates = vec![
            result(
                "Chrome Extra",
                ResultGroup::Apps,
                ResultSource::Curated,
                "a1",
            ),
            result("Chrome Pro", ResultGroup::Apps, ResultSource::Curated, "a2"),
            result("Chrome", ResultGroup::Apps, ResultSource::Curated, "a3"),
        ];
        let ranked = rank("chr", candidates, &BasicPinyin);
        assert_eq!(
            titles(&ranked),
            vec!["Chrome", "Chrome Pro", "Chrome Extra"]
        );
    }

    #[test]
    fn non_matching_candidates_are_filtered_out() {
        let candidates = vec![
            result("Chrome", ResultGroup::Apps, ResultSource::Curated, "a1"),
            result("Firefox", ResultGroup::Apps, ResultSource::Curated, "a2"),
        ];
        let ranked = rank("chr", candidates, &BasicPinyin);
        assert_eq!(titles(&ranked), vec!["Chrome"]);
    }

    #[test]
    fn duplicate_search_results_are_reported_once_with_best_tier() {
        let candidates = vec![
            result("Orbit", ResultGroup::Apps, ResultSource::Curated, "a"),
            result("Edit Orbit", ResultGroup::Apps, ResultSource::Curated, "b"),
            result("orbit", ResultGroup::Files, ResultSource::File, "c"),
        ];
        let ranked = rank("orbit", candidates, &BasicPinyin);
        assert_eq!(ranked.len(), 3);
        assert_eq!(ranked[0].tier, MatchTier::Exact);
    }

    #[test]
    fn dedup_keeps_first_non_curated_duplicate() {
        let candidates = vec![
            result("A", ResultGroup::Apps, ResultSource::Indexed, "same"),
            result("B", ResultGroup::Apps, ResultSource::Indexed, "same"),
        ];
        let kept = dedup(candidates);
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0].title, "A");
    }

    #[test]
    fn blank_targets_do_not_collapse_everything() {
        let candidates = vec![
            result("One", ResultGroup::Web, ResultSource::Web, ""),
            result("Two", ResultGroup::Web, ResultSource::Web, "  "),
        ];
        let kept = dedup(candidates);
        assert_eq!(kept.len(), 2);
    }

    #[test]
    fn trailing_slashes_are_ignored_for_dedup() {
        let candidates = vec![
            result(
                "dir",
                ResultGroup::Files,
                ResultSource::File,
                "D:/Projects/",
            ),
            result("dir", ResultGroup::Files, ResultSource::File, "D:/Projects"),
        ];
        assert_eq!(dedup(candidates).len(), 1);
    }

    #[test]
    fn pinyin_initials_cover_common_words() {
        let initials = BasicPinyin.initials("微信");
        assert_eq!(initials, "wx");
        assert_eq!(BasicPinyin.initials("网易云音乐"), "wyyyy");
        // Non-Han characters are preserved (case-insensitively compared later).
        assert_eq!(BasicPinyin.initials("A微信"), "Awx");
    }

    #[test]
    fn sort_is_deterministic_for_equal_keys() {
        let candidates = vec![
            result(
                "Same",
                ResultGroup::Websites,
                ResultSource::Curated,
                "https://b",
            ),
            result(
                "Same",
                ResultGroup::Websites,
                ResultSource::Curated,
                "https://a",
            ),
        ];
        let ranked = rank("same", candidates.clone(), &BasicPinyin);
        assert_eq!(rank("same", candidates, &BasicPinyin), ranked);
        assert_eq!(ranked.len(), 2, "different targets stay distinct");
    }

    #[test]
    fn result_group_order_is_fixed() {
        assert!(ResultGroup::Apps < ResultGroup::Files);
        assert!(ResultGroup::Files < ResultGroup::Websites);
        assert!(ResultGroup::Websites < ResultGroup::Web);
        assert_eq!(ResultGroup::ALL.len(), 4);
    }
}
