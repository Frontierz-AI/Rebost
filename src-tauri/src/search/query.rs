//! Ranking queries over the passage and conversation-memory indexes.

use anyhow::Result;
use std::collections::{BTreeSet, HashMap, HashSet};
use tantivy::collector::{Count, TopDocs};
use tantivy::query::{
    BooleanQuery, BoostQuery, FuzzyTermQuery, Occur, PhraseQuery, Query, TermQuery, TermSetQuery,
};
use tantivy::schema::{Field, IndexRecordOption, Value};
use tantivy::tokenizer::TokenStream;
use tantivy::{TantivyDocument, Term};

use super::schema::{weights, STEM_LANGS};
use super::{compact_hyphens, searchable_filename, SearchIndex};
use crate::types::{MemorySnippet, SourcePassage};

/// Shortest unfinished word searched as the start of longer words.
pub(super) const MIN_PREFIX_CHARS: usize = 3;
/// Most words one unfinished word expands to, per segment and in total. The
/// body field also holds Shelf passages, so this leaves room for their words.
const MAX_PREFIX_TERMS: usize = 128;

/// Closed-class words dropped from search queries. Folded (unaccented) forms
/// only — the exact analyzer already ascii-folds. Keep `any` out: Catalan year.
pub(super) fn is_search_stopword(token: &str) -> bool {
    matches!(
        token,
        "a" | "an"
            | "the"
            | "and"
            | "or"
            | "of"
            | "to"
            | "is"
            | "are"
            | "was"
            | "were"
            | "be"
            | "been"
            | "being"
            | "do"
            | "does"
            | "did"
            | "have"
            | "has"
            | "had"
            | "which"
            | "what"
            | "who"
            | "whom"
            | "this"
            | "that"
            | "these"
            | "those"
            | "if"
            | "as"
            | "in"
            | "on"
            | "at"
            | "for"
            | "with"
            | "from"
            | "by"
            | "it"
            | "its"
            | "i"
            | "me"
            | "my"
            | "we"
            | "our"
            | "you"
            | "your"
            | "when"
            | "can"
            | "how"
            | "el"
            | "la"
            | "los"
            | "las"
            | "del"
            | "un"
            | "una"
            | "unos"
            | "unas"
            | "y"
            | "o"
            | "que"
            | "es"
            | "son"
            | "en"
            | "por"
            | "para"
            | "con"
            | "se"
            | "su"
            | "sus"
            | "al"
            | "lo"
            | "le"
            | "els"
            | "les"
            | "amb"
            | "per"
    )
}

fn is_filename_noise(token: &str) -> bool {
    matches!(
        token,
        "pdf" | "docx" | "doc" | "md" | "txt" | "xlsx" | "pptx" | "odt" | "rtf"
    )
}

/// "non-compete" → "noncompete" so a typed hyphen still hits unhyphenated text.
fn hyphen_join_variants(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for word in text.split_whitespace() {
        if !word
            .chars()
            .any(|c| matches!(c, '-' | '_' | '\u{2010}' | '\u{2013}'))
        {
            continue;
        }
        let joined = compact_hyphens(word);
        if joined.chars().count() < 5 {
            continue;
        }
        if seen.insert(joined.clone()) {
            out.push(joined);
        }
    }
    out
}

pub(super) fn hit_key(hit: &SourcePassage) -> (&str, Option<u32>, Option<&str>, &str) {
    (
        &hit.document_id,
        hit.page_start,
        hit.section.as_deref(),
        &hit.body,
    )
}

/// Each distinct excerpt can vote once per query, even when boilerplate
/// occurs on dozens of pages. Different endings can carry different terms.
pub(super) fn fuse_passage_lists(lists: &[Vec<SourcePassage>]) -> Vec<SourcePassage> {
    const K: f32 = 60.0;
    let mut scores = HashMap::new();
    for list in lists {
        let mut seen = HashSet::new();
        let unique = list.iter().filter(|hit| seen.insert(hit_key(hit)));
        for (rank, hit) in unique.enumerate() {
            let (rrf, best) = scores.entry(hit_key(hit)).or_insert((0_f32, hit));
            *rrf += 1.0 / (K + rank as f32 + 1.0);
            if hit.score > best.score {
                *best = hit;
            }
        }
    }
    let mut fused: Vec<_> = scores.into_values().collect();
    fused.sort_by(|a, b| {
        b.0.total_cmp(&a.0)
            .then_with(|| b.1.score.total_cmp(&a.1.score))
            .then_with(|| hit_key(a.1).cmp(&hit_key(b.1)))
    });
    fused.into_iter().map(|(_, hit)| hit.clone()).collect()
}

impl SearchIndex {
    /// Tokens of `text` under the exact analyzer (lowercased, folded).
    pub(super) fn exact_tokens(&self, text: &str) -> Vec<String> {
        let mut analyzer = self
            .index
            .tokenizers()
            .get("rebost_exact")
            .expect("rebost_exact registered");
        let mut tokens = Vec::new();
        let mut stream = analyzer.token_stream(text);
        while let Some(token) = stream.next() {
            tokens.push(token.text.clone());
            if tokens.len() >= 48 {
                break;
            }
        }
        tokens
    }

    /// Query tokens with function words removed so "which / the / have"
    /// cannot dominate ranking.
    pub(super) fn content_tokens(&self, text: &str) -> Vec<String> {
        let mut out = Vec::new();
        for token in self.exact_tokens(text) {
            if is_search_stopword(&token) {
                continue;
            }
            out.push(token);
            if out.len() >= 24 {
                break;
            }
        }
        out
    }

    fn filename_tokens(&self, file_name: &str) -> Vec<String> {
        self.exact_tokens(&searchable_filename(file_name))
            .into_iter()
            .filter(|t| t.chars().count() >= 3 && !is_filename_noise(t))
            .collect()
    }

    pub(super) fn stem_tokens(&self, lang: &str, text: &str) -> Vec<String> {
        let Some(mut analyzer) = self.index.tokenizers().get(&format!("rebost_stem_{lang}")) else {
            return Vec::new();
        };
        let mut tokens = Vec::new();
        let mut stream = analyzer.token_stream(text);
        while let Some(token) = stream.next() {
            tokens.push(token.text.clone());
            if tokens.len() >= 24 {
                break;
            }
        }
        tokens
    }

    /// Build the passage query: exact terms across weighted fields, stemmed
    /// terms across every language field (documents fill exactly one),
    /// a phrase bonus, and cautious fuzzy matching for typos — never on
    /// numeric or short tokens, so business identifiers stay precise.
    fn passage_query(
        &self,
        message: &str,
        shelf_id: &str,
        document_id: Option<&str>,
    ) -> Box<dyn Query> {
        let tokens = self.content_tokens(message);
        let mut should: Vec<(Occur, Box<dyn Query>)> = Vec::new();

        let weighted_fields: [(Field, f32); 6] = [
            (self.fields.title, weights::TITLE),
            (self.fields.filename, weights::FILENAME),
            (self.fields.keywords, weights::KEYWORDS),
            (self.fields.section, weights::SECTION),
            (self.fields.body, weights::BODY),
            (self.fields.summary, weights::SUMMARY),
        ];

        for token in &tokens {
            for (field, weight) in weighted_fields {
                let term = Term::from_field_text(field, token);
                let tq: Box<dyn Query> =
                    Box::new(TermQuery::new(term, IndexRecordOption::WithFreqs));
                should.push((Occur::Should, Box::new(BoostQuery::new(tq, weight))));
            }
            // Fuzzy for reasonable typos on alphabetic tokens only.
            let alphabetic = token.chars().all(|c| c.is_alphabetic());
            if alphabetic && token.chars().count() >= 5 {
                let distance = if token.chars().count() >= 9 { 2 } else { 1 };
                for field in [self.fields.body, self.fields.title, self.fields.filename] {
                    let term = Term::from_field_text(field, token);
                    let fq: Box<dyn Query> = Box::new(FuzzyTermQuery::new(term, distance, true));
                    should.push((Occur::Should, Box::new(BoostQuery::new(fq, weights::FUZZY))));
                }
            }
        }

        for variant in hyphen_join_variants(message) {
            for token in self.exact_tokens(&variant) {
                if is_search_stopword(&token) || tokens.iter().any(|t| t == &token) {
                    continue;
                }
                for (field, weight) in weighted_fields {
                    let term = Term::from_field_text(field, &token);
                    let tq: Box<dyn Query> =
                        Box::new(TermQuery::new(term, IndexRecordOption::WithFreqs));
                    should.push((Occur::Should, Box::new(BoostQuery::new(tq, weight))));
                }
            }
        }

        // Stemmed terms — one field per language; a document only carries its
        // own language field, so cross-language noise stays out.
        let stem_text = tokens.join(" ");
        for lang in STEM_LANGS {
            let stem_field = self.fields.stems[*lang];
            for token in self.stem_tokens(lang, &stem_text) {
                if is_search_stopword(&token) {
                    continue;
                }
                let term = Term::from_field_text(stem_field, &token);
                let tq: Box<dyn Query> =
                    Box::new(TermQuery::new(term, IndexRecordOption::WithFreqs));
                should.push((
                    Occur::Should,
                    Box::new(BoostQuery::new(tq, weights::STEMMED)),
                ));
            }
        }

        // Phrase bonus keeps multi-word references precise.
        if tokens.len() >= 2 && tokens.len() <= 12 {
            let body_terms: Vec<Term> = tokens
                .iter()
                .map(|t| Term::from_field_text(self.fields.body, t))
                .collect();
            let pq: Box<dyn Query> = Box::new(PhraseQuery::new(body_terms));
            should.push((
                Occur::Should,
                Box::new(BoostQuery::new(pq, weights::PHRASE)),
            ));
            let name_terms: Vec<Term> = tokens
                .iter()
                .map(|t| Term::from_field_text(self.fields.filename, t))
                .collect();
            let npq: Box<dyn Query> = Box::new(PhraseQuery::new(name_terms));
            should.push((
                Occur::Should,
                Box::new(BoostQuery::new(npq, weights::PHRASE)),
            ));
        }

        let relevance: Box<dyn Query> = Box::new(BooleanQuery::new(should));
        let mut clauses: Vec<(Occur, Box<dyn Query>)> = vec![
            (
                Occur::Must,
                Box::new(TermQuery::new(
                    Term::from_field_text(self.fields.record_type, "passage"),
                    IndexRecordOption::Basic,
                )),
            ),
            (Occur::Must, relevance),
        ];
        clauses.push((
            Occur::Must,
            Box::new(TermQuery::new(
                Term::from_field_text(self.fields.shelf_id, shelf_id),
                IndexRecordOption::Basic,
            )),
        ));
        if let Some(doc_id) = document_id {
            clauses.push((
                Occur::Must,
                Box::new(TermQuery::new(
                    Term::from_field_text(self.fields.document_id, doc_id),
                    IndexRecordOption::Basic,
                )),
            ));
        }
        Box::new(BooleanQuery::new(clauses))
    }

    /// Search Shelf passages for the user message, unchanged.
    pub fn search_passages(
        &self,
        message: &str,
        shelf_id: &str,
        limit: usize,
    ) -> Result<Vec<SourcePassage>> {
        self.search_passages_in(message, shelf_id, None, limit)
    }

    fn search_passages_in(
        &self,
        message: &str,
        shelf_id: &str,
        document_id: Option<&str>,
        limit: usize,
    ) -> Result<Vec<SourcePassage>> {
        if self.content_tokens(message).is_empty() {
            return Ok(Vec::new());
        }
        let searcher = self.reader.searcher();
        let query = self.passage_query(message, shelf_id, document_id);
        self.read_passages(&searcher, query.as_ref(), limit)
    }

    /// The Shelf search field matches the body, even if a title or a summary
    /// elsewhere would rank higher for chat retrieval.
    pub(super) fn find_passages(
        &self,
        shelf_id: &str,
        words: &[String],
        quoted: bool,
        documents: Option<&[String]>,
        limit: usize,
    ) -> Result<Vec<SourcePassage>> {
        let tokens: Vec<_> = words
            .iter()
            .filter(|w| quoted || !is_search_stopword(w))
            .collect();
        if tokens.is_empty() || documents.is_some_and(<[String]>::is_empty) {
            return Ok(Vec::new());
        }
        let searcher = self.reader.searcher();
        let term = |field, token: &str| Term::from_field_text(field, token);
        let required = |field, token: &str| {
            (
                Occur::Must,
                Box::new(TermQuery::new(term(field, token), IndexRecordOption::Basic))
                    as Box<dyn Query>,
            )
        };
        let mut clauses = vec![
            required(self.fields.record_type, "passage"),
            required(self.fields.shelf_id, shelf_id),
        ];
        if let Some(ids) = documents {
            let terms = ids.iter().map(|id| term(self.fields.document_id, id));
            clauses.push((Occur::Must, Box::new(TermSetQuery::new(terms))));
        }
        let body = self.fields.body;
        let phrase: Vec<_> = words.iter().map(|word| term(body, word)).collect();
        if phrase.len() > 1 {
            let occur = if quoted { Occur::Must } else { Occur::Should };
            clauses.push((
                occur,
                Box::new(BoostQuery::new(
                    Box::new(PhraseQuery::new(phrase)),
                    weights::PHRASE,
                )),
            ));
        }
        for (i, token) in tokens.iter().enumerate() {
            if !quoted && i + 1 == tokens.len() && token.chars().count() >= MIN_PREFIX_CHARS {
                let mut terms = vec![term(body, token)];
                terms.extend(
                    self.prefix_terms(&searcher, token)?
                        .iter()
                        .map(|s| term(body, s)),
                );
                clauses.push((Occur::Must, Box::new(TermSetQuery::new(terms))));
            } else {
                clauses.push(required(body, token));
            }
        }
        self.read_passages(&searcher, &BooleanQuery::new(clauses), limit)
    }

    fn read_passages(
        &self,
        searcher: &tantivy::Searcher,
        query: &dyn Query,
        limit: usize,
    ) -> Result<Vec<SourcePassage>> {
        let top = searcher.search(query, &TopDocs::with_limit(limit).order_by_score())?;
        let mut hits = Vec::new();
        for (score, address) in top {
            let doc: TantivyDocument = searcher.doc(address)?;
            let get_str = |f: Field| -> String {
                doc.get_first(f)
                    .and_then(|v| v.as_str())
                    .unwrap_or_default()
                    .to_string()
            };
            let get_u64 = |f: Field| -> Option<u32> {
                doc.get_first(f).and_then(|v| v.as_u64()).map(|v| v as u32)
            };
            hits.push(SourcePassage {
                anchor: None,
                written_by_rebost: false,
                sid: String::new(),
                document_id: get_str(self.fields.document_id),
                shelf_id: get_str(self.fields.shelf_id),
                title: get_str(self.fields.title),
                section: {
                    let s = get_str(self.fields.section);
                    if s.is_empty() {
                        None
                    } else {
                        Some(s)
                    }
                },
                page_start: get_u64(self.fields.page_start),
                page_end: get_u64(self.fields.page_end),
                body: get_str(self.fields.body),
                path: get_str(self.fields.path),
                score,
            });
        }
        Ok(hits)
    }

    /// Files whose names overlap the question — used to pull extra passages
    /// from those documents and to raise their per-file cap.
    pub fn named_document_ids(&self, message: &str, files: &[(String, String)]) -> Vec<String> {
        let query: HashSet<String> = self.content_tokens(message).into_iter().collect();
        if query.is_empty() || files.is_empty() {
            return Vec::new();
        }
        let file_tokens: Vec<(&str, Vec<String>)> = files
            .iter()
            .map(|(id, name)| (id.as_str(), self.filename_tokens(name)))
            .collect();

        let mut df: HashMap<&str, usize> = HashMap::new();
        for (_, toks) in &file_tokens {
            let unique: HashSet<&str> = toks.iter().map(String::as_str).collect();
            for t in unique {
                *df.entry(t).or_insert(0) += 1;
            }
        }

        let mut scored: Vec<(f32, String)> = Vec::new();
        for (id, toks) in &file_tokens {
            let mut hits = 0u32;
            let mut score = 0.0f32;
            let mut distinctive = false;
            let unique: HashSet<&str> = toks.iter().map(String::as_str).collect();
            for t in unique {
                if !query.contains(t) {
                    continue;
                }
                hits += 1;
                let n = *df.get(t).unwrap_or(&1) as f32;
                score += 1.0 / n;
                if n <= 1.0 && t.chars().count() >= 4 {
                    distinctive = true;
                }
            }
            if hits >= 2 || distinctive {
                scored.push((score, (*id).to_string()));
            }
        }
        scored.sort_by(|a, b| b.0.total_cmp(&a.0));
        scored.truncate(3);
        scored.into_iter().map(|(_, id)| id).collect()
    }

    /// One hit list per query, each with extra passages from files the query
    /// names, and the files named.
    pub fn search_lists(
        &self,
        queries: &[&str],
        shelf_id: &str,
        files: &[(String, String)],
        limit: usize,
    ) -> Result<(Vec<Vec<SourcePassage>>, Vec<String>)> {
        let mut lists = Vec::new();
        let mut named = Vec::new();
        for query in queries {
            let mut hits = self.search_passages(query, shelf_id, limit)?;
            for id in self.named_document_ids(query, files) {
                hits.extend(self.search_passages_in(query, shelf_id, Some(&id), 12)?);
                if !named.contains(&id) {
                    named.push(id);
                }
            }
            lists.push(hits);
        }
        Ok((lists, named))
    }

    /// Every passage of one document.
    pub(crate) fn document_passages(&self, document_id: &str) -> Result<Vec<SourcePassage>> {
        let searcher = self.reader.searcher();
        let query = TermQuery::new(
            Term::from_field_text(self.fields.document_id, document_id),
            IndexRecordOption::Basic,
        );
        let count = searcher.search(&query, &Count)?;
        self.read_passages(&searcher, &query, count.max(1))
    }

    /// The passages whose vectors are closest to `query`, best first, scored
    /// by cosine. Passages re-cut since they were embedded are left out
    /// until their document is embedded again.
    pub fn vector_hits(
        &self,
        shelf_id: &str,
        query: &[f32],
        limit: usize,
    ) -> Result<Vec<SourcePassage>> {
        let nearest = self.vectors.nearest(shelf_id, query, limit);
        let mut passages: HashMap<&str, HashMap<u64, SourcePassage>> = HashMap::new();
        let mut hits = Vec::new();
        for (document_id, key, score) in &nearest {
            if !passages.contains_key(document_id.as_str()) {
                let by_key = self
                    .document_passages(document_id)?
                    .into_iter()
                    .map(|passage| {
                        let key = super::vectors::passage_key(
                            passage.section.as_deref(),
                            passage.page_start,
                            &passage.body,
                        );
                        (key, passage)
                    })
                    .collect();
                passages.insert(document_id, by_key);
            }
            if let Some(passage) = passages[document_id.as_str()].get(key) {
                hits.push(SourcePassage {
                    score: *score,
                    ..passage.clone()
                });
            }
        }
        Ok(hits)
    }

    /// True when at least one passage for this document is in the index.
    pub fn has_document(&self, document_id: &str) -> bool {
        let searcher = self.reader.searcher();
        let query = TermQuery::new(
            Term::from_field_text(self.fields.document_id, document_id),
            IndexRecordOption::Basic,
        );
        searcher.search(&query, &Count).unwrap_or(0) > 0
    }

    /// Body of a stored passage, used to find that spot in the extracted file.
    pub fn passage_needle(
        &self,
        document_id: &str,
        page: Option<u32>,
        section: Option<&str>,
    ) -> Option<String> {
        if document_id.is_empty() || (page.is_none() && section.is_none()) {
            return None;
        }
        let searcher = self.reader.searcher();
        let query = TermQuery::new(
            Term::from_field_text(self.fields.document_id, document_id),
            IndexRecordOption::Basic,
        );
        let top = searcher
            .search(&query, &TopDocs::with_limit(600).order_by_score())
            .ok()?;
        let section = section.map(str::trim).filter(|s| !s.is_empty());
        let mut by_section = None;
        for (_score, address) in top {
            let Ok(doc) = searcher.doc::<TantivyDocument>(address) else {
                continue;
            };
            let body = doc
                .get_first(self.fields.body)
                .and_then(|v| v.as_str())
                .unwrap_or("");
            if body.is_empty() {
                continue;
            }
            let page_start = doc
                .get_first(self.fields.page_start)
                .and_then(|v| v.as_u64())
                .map(|v| v as u32);
            if page.is_some() && page_start == page {
                return Some(body.to_string());
            }
            if by_section.is_none() {
                let have = doc
                    .get_first(self.fields.section)
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                if section.is_some_and(|want| have.eq_ignore_ascii_case(want)) {
                    by_section = Some(body.to_string());
                }
            }
        }
        by_section
    }

    /// Search older conversation memory.
    /// `only_threads` limits hits to those conversations.
    /// `exclude_message_ids` skips turns already in the standing prompt.
    pub fn search_messages(
        &self,
        message: &str,
        exclude_thread: Option<&str>,
        only_threads: Option<&[String]>,
        exclude_message_ids: &[String],
        limit: usize,
    ) -> Result<Vec<MemorySnippet>> {
        self.search_messages_with(
            message,
            exclude_thread,
            only_threads,
            exclude_message_ids,
            limit,
            false,
        )
    }

    /// Message search for a query typed in the conversation list: like
    /// [`search_messages`](Self::search_messages), but the last word may be
    /// unfinished, so it also matches words that start with it ("tomat"
    /// finds "tomato" and "tomates").
    pub fn search_messages_as_typed(
        &self,
        message: &str,
        limit: usize,
    ) -> Result<Vec<MemorySnippet>> {
        self.search_messages_with(message, None, None, &[], limit, true)
    }

    /// The last content word of `query` when it is long enough to search as
    /// the start of a word. Shorter prefixes would expand to too many words.
    pub(super) fn typed_prefix(&self, query: &str) -> Option<String> {
        self.content_tokens(query)
            .pop()
            .filter(|token| token.chars().count() >= MIN_PREFIX_CHARS)
    }

    /// Indexed message words that start with `prefix`, in dictionary order,
    /// at most [`MAX_PREFIX_TERMS`]. Walks only the matching slice of each
    /// segment's term dictionary.
    fn prefix_terms(&self, searcher: &tantivy::Searcher, prefix: &str) -> Result<Vec<String>> {
        let mut found: BTreeSet<String> = BTreeSet::new();
        for segment in searcher.segment_readers() {
            let inverted = segment.inverted_index(self.fields.body)?;
            let mut stream = inverted
                .terms()
                .range()
                .ge(prefix.as_bytes())
                .into_stream()?;
            let mut taken = 0;
            while taken < MAX_PREFIX_TERMS && stream.advance() {
                let key = stream.key();
                if !key.starts_with(prefix.as_bytes()) {
                    break;
                }
                if key.len() > prefix.len() {
                    if let Ok(word) = std::str::from_utf8(key) {
                        found.insert(word.to_string());
                    }
                }
                taken += 1;
            }
        }
        Ok(found.into_iter().take(MAX_PREFIX_TERMS).collect())
    }

    fn search_messages_with(
        &self,
        message: &str,
        exclude_thread: Option<&str>,
        only_threads: Option<&[String]>,
        exclude_message_ids: &[String],
        limit: usize,
        last_word_as_prefix: bool,
    ) -> Result<Vec<MemorySnippet>> {
        let tokens = self.content_tokens(message);
        if tokens.is_empty() {
            return Ok(Vec::new());
        }
        let searcher = self.reader.searcher();
        let mut should: Vec<(Occur, Box<dyn Query>)> = Vec::new();
        for token in &tokens {
            let term = Term::from_field_text(self.fields.body, token);
            should.push((
                Occur::Should,
                Box::new(TermQuery::new(term, IndexRecordOption::WithFreqs)),
            ));
        }
        if last_word_as_prefix {
            if let Some(prefix) = self.typed_prefix(message) {
                for word in self.prefix_terms(&searcher, &prefix)? {
                    let term = Term::from_field_text(self.fields.body, &word);
                    let tq: Box<dyn Query> =
                        Box::new(TermQuery::new(term, IndexRecordOption::WithFreqs));
                    // Below a whole-word match, so finished words rank first.
                    should.push((Occur::Should, Box::new(BoostQuery::new(tq, 0.6))));
                }
            }
        }
        let stem_text = tokens.join(" ");
        for lang in STEM_LANGS {
            let stem_field = self.fields.stems[*lang];
            for token in self.stem_tokens(lang, &stem_text) {
                if is_search_stopword(&token) {
                    continue;
                }
                let term = Term::from_field_text(stem_field, &token);
                let tq: Box<dyn Query> =
                    Box::new(TermQuery::new(term, IndexRecordOption::WithFreqs));
                should.push((Occur::Should, Box::new(BoostQuery::new(tq, 0.9))));
            }
        }
        let relevance: Box<dyn Query> = Box::new(BooleanQuery::new(should));
        let mut clauses: Vec<(Occur, Box<dyn Query>)> = vec![
            (
                Occur::Must,
                Box::new(TermQuery::new(
                    Term::from_field_text(self.fields.record_type, "message"),
                    IndexRecordOption::Basic,
                )),
            ),
            (Occur::Must, relevance),
        ];
        if let Some(thread) = exclude_thread {
            clauses.push((
                Occur::MustNot,
                Box::new(TermQuery::new(
                    Term::from_field_text(self.fields.thread_id, thread),
                    IndexRecordOption::Basic,
                )),
            ));
        }
        for message_id in exclude_message_ids {
            if message_id.is_empty() {
                continue;
            }
            clauses.push((
                Occur::MustNot,
                Box::new(TermQuery::new(
                    Term::from_field_text(self.fields.message_id, message_id),
                    IndexRecordOption::Basic,
                )),
            ));
        }
        match only_threads {
            Some([]) => return Ok(Vec::new()),
            Some(threads) => {
                let any: Vec<(Occur, Box<dyn Query>)> = threads
                    .iter()
                    .map(|id| {
                        (
                            Occur::Should,
                            Box::new(TermQuery::new(
                                Term::from_field_text(self.fields.thread_id, id),
                                IndexRecordOption::Basic,
                            )) as Box<dyn Query>,
                        )
                    })
                    .collect();
                clauses.push((Occur::Must, Box::new(BooleanQuery::new(any))));
            }
            None => {}
        }
        let query = BooleanQuery::new(clauses);
        let top = searcher.search(&query, &TopDocs::with_limit(limit).order_by_score())?;
        let mut hits = Vec::new();
        for (score, address) in top {
            let doc: TantivyDocument = searcher.doc(address)?;
            let get_str = |f: Field| -> String {
                doc.get_first(f)
                    .and_then(|v| v.as_str())
                    .unwrap_or_default()
                    .to_string()
            };
            let created = doc
                .get_first(self.fields.created_at)
                .and_then(|v| v.as_datetime())
                .map(|d| {
                    jiff::Timestamp::from_second(d.into_timestamp_secs())
                        .map(crate::timestamps::format)
                        .unwrap_or_default()
                })
                .unwrap_or_default();
            hits.push(MemorySnippet {
                thread_id: get_str(self.fields.thread_id),
                message_id: get_str(self.fields.message_id),
                role: get_str(self.fields.role),
                body: get_str(self.fields.body),
                created_at: created,
                score,
            });
        }
        Ok(hits)
    }

    /// Total records, for diagnostics.
    pub fn num_docs(&self) -> u64 {
        self.reader.searcher().num_docs()
    }

    /// Query tokens used by the gate's overlap check (stopwords already gone).
    pub fn query_tokens(&self, text: &str) -> Vec<String> {
        self.content_tokens(text)
    }
}

#[cfg(test)]
mod tests {
    use crate::ingest::ProcessJob;
    use crate::search::{searchable_filename, SearchIndex};
    use crate::types::{DocumentMeta, Passage};

    fn index() -> (tempfile::TempDir, SearchIndex) {
        let dir = tempfile::tempdir().unwrap();
        let search = SearchIndex::open(dir.path()).unwrap();
        (dir, search)
    }

    fn meta_named(id: &str, shelf: &str, file_name: &str) -> DocumentMeta {
        ProcessJob::imported(shelf, format!("/{file_name}").into(), file_name.into())
            .metadata(id.into())
    }

    fn meta(id: &str, shelf: &str) -> DocumentMeta {
        meta_named(id, shelf, &format!("{id}.md"))
    }

    fn passage(body: &str) -> Passage {
        Passage {
            section: None,
            page_start: None,
            page_end: None,
            body: body.into(),
        }
    }

    fn add(search: &SearchIndex, id: &str, shelf: &str, title: &str, body: &str) {
        search
            .index_document(
                &meta(id, shelf),
                "",
                &[],
                &[passage(body)],
                Some("en"),
                "full",
                title,
            )
            .unwrap();
    }

    fn add_file(
        search: &SearchIndex,
        id: &str,
        shelf: &str,
        title: &str,
        file_name: &str,
        body: &str,
    ) {
        search
            .index_document(
                &meta_named(id, shelf, file_name),
                "",
                &[],
                &[passage(body)],
                Some("en"),
                "full",
                title,
            )
            .unwrap();
    }

    #[test]
    fn empty_or_punctuation_query_returns_nothing() {
        let (_dir, search) = index();
        add(&search, "d1", "s1", "Invoice", "INV-2026-0042 is due");
        assert!(search.search_passages("   ", "s1", 8).unwrap().is_empty());
        assert!(search.search_passages("...", "s1", 8).unwrap().is_empty());
    }

    #[test]
    fn stopwords_alone_return_nothing() {
        let (_dir, search) = index();
        add(&search, "d1", "s1", "Invoice", "INV-2026-0042 is due");
        assert!(search
            .search_passages("which of the", "s1", 8)
            .unwrap()
            .is_empty());
    }

    #[test]
    fn passage_needle_prefers_the_matching_page() {
        let (_dir, search) = index();
        let early = Passage {
            section: Some("Intro".into()),
            page_start: Some(2),
            page_end: Some(2),
            body: "Opening hours stay as written.".into(),
        };
        let cited = Passage {
            section: Some("Indemnity".into()),
            page_start: Some(48),
            page_end: Some(48),
            body: "The indemnity clause lasts ninety days.".into(),
        };
        search
            .index_document(
                &meta("d1", "s1"),
                "",
                &[],
                &[early, cited],
                Some("en"),
                "full",
                "Handbook",
            )
            .unwrap();
        assert_eq!(
            search.passage_needle("d1", Some(48), None).as_deref(),
            Some("The indemnity clause lasts ninety days.")
        );
        assert_eq!(
            search.passage_needle("d1", None, Some("Intro")).as_deref(),
            Some("Opening hours stay as written.")
        );
        assert!(search.passage_needle("d1", None, None).is_none());
    }

    #[test]
    fn stopwords_do_not_hide_content_tokens() {
        let (_dir, search) = index();
        add(
            &search,
            "d1",
            "s1",
            "Agreement",
            "Either party may terminate this agreement with notice.",
        );
        let tokens = search.query_tokens("Which of the termination terms apply?");
        assert!(!tokens
            .iter()
            .any(|t| t == "which" || t == "the" || t == "of"));
        assert!(tokens.iter().any(|t| t.starts_with("terminat")));
        let hits = search
            .search_passages("Which of the termination terms apply?", "s1", 8)
            .unwrap();
        assert!(!hits.is_empty());
    }

    #[test]
    fn exact_identifier_ranks_above_a_fuzzy_neighbour() {
        let (_dir, search) = index();
        add(
            &search,
            "exact",
            "s1",
            "Invoice INV-2026-0042",
            "Pay INV-2026-0042 by Friday.",
        );
        add(
            &search,
            "other",
            "s1",
            "Office move",
            "The painter booked Friday. Nothing about invoices here.",
        );
        let hits = search.search_passages("INV-2026-0042", "s1", 8).unwrap();
        assert!(!hits.is_empty());
        assert!(
            hits[0].title.contains("INV-2026-0042") || hits[0].body.contains("INV-2026-0042"),
            "exact business id should win, got {:?}",
            hits[0].title
        );
    }

    #[test]
    fn shelf_lookup_matches_content_and_filters_before_ranking() {
        let (_dir, search) = index();
        add(
            &search,
            "a",
            "s",
            "Contract",
            "La renovación automática requiere treinta días de preaviso.",
        );
        add(
            &search,
            "b",
            "s",
            "Other",
            "Renovación de la póliza con notificación automática.",
        );
        add(
            &search,
            "c",
            "s",
            "Renovación automática",
            "This title matches but the body does not.",
        );
        add(&search, "d", "other", "Other", "Renovación automática.");
        let words = search.exact_tokens("renovacion automatica");
        let hits = search.find_passages("s", &words, false, None, 10).unwrap();
        assert_eq!(hits.len(), 2);
        assert_eq!(hits[0].document_id, "a");
        let exact = search.find_passages("s", &words, true, None, 10).unwrap();
        assert_eq!(exact.len(), 1);
        assert_eq!(exact[0].document_id, "a");
        let filtered = search
            .find_passages(
                "s",
                &search.exact_tokens("renovacion autom"),
                false,
                Some(&["b".into()]),
                1,
            )
            .unwrap();
        assert_eq!(filtered[0].document_id, "b");
        assert!(search
            .find_passages("s", &words, false, Some(&[]), 5)
            .unwrap()
            .is_empty());
    }

    #[test]
    fn shelf_scoping_excludes_the_other_shelf() {
        let (_dir, search) = index();
        add(
            &search,
            "a",
            "shelf-a",
            "Secret A",
            "unique-alpha-token lives here",
        );
        add(
            &search,
            "b",
            "shelf-b",
            "Secret B",
            "unique-alpha-token lives here",
        );
        let a = search
            .search_passages("unique-alpha-token", "shelf-a", 8)
            .unwrap();
        let b = search
            .search_passages("unique-alpha-token", "shelf-b", 8)
            .unwrap();
        assert_eq!(a.len(), 1);
        assert_eq!(a[0].document_id, "a");
        assert_eq!(b.len(), 1);
        assert_eq!(b[0].document_id, "b");
        assert!(search
            .search_passages("unique-alpha-token", "shelf-missing", 8)
            .unwrap()
            .is_empty());
    }

    #[test]
    fn short_tokens_do_not_fuzzy_match() {
        let (_dir, search) = index();
        add(&search, "d1", "s1", "Note", "The team meets on Monday.");
        // "term" is 4 letters — below the fuzzy threshold of 5.
        assert!(search.search_passages("term", "s1", 8).unwrap().is_empty());
    }

    #[test]
    fn longer_typos_still_reach_the_body() {
        let (_dir, search) = index();
        add(
            &search,
            "d1",
            "s1",
            "Agreement",
            "Either party may terminate this agreement with notice.",
        );
        let hits = search
            .search_passages("terminaton of the agreement", "s1", 8)
            .unwrap();
        assert!(!hits.is_empty(), "5+ letter typos should fuzzy-match");
    }

    #[test]
    fn searchable_filename_drops_extension_and_punctuation() {
        assert_eq!(
            searchable_filename("NORTHWIND - Services agreement Studio Lead (J.K) (DRAFT).pdf"),
            "NORTHWIND Services agreement Studio Lead (J K) (DRAFT)"
        );
    }

    #[test]
    fn filename_ranks_above_a_generic_title() {
        let (_dir, search) = index();
        add_file(
            &search,
            "services",
            "s1",
            "SERVICES AGREEMENT FOR STUDIO LEAD",
            "NORTHWIND - Services agreement Studio Lead (J.K) (DRAFT).pdf",
            "The parties agree the recitals of this commercial relationship.",
        );
        add_file(
            &search,
            "invest",
            "s1",
            "Investment Agreement",
            "Riverbank.Harbor - Investment Agreement (DRAFT).docx.pdf",
            "The company and the company and the company are parties hereto.",
        );
        let query = "Check the important info from NORTHWIND - Services agreement Studio Lead (J.K) (DRAFT).pdf";
        let files = vec![
            (
                "services".into(),
                "NORTHWIND - Services agreement Studio Lead (J.K) (DRAFT).pdf".into(),
            ),
            (
                "invest".into(),
                "Riverbank.Harbor - Investment Agreement (DRAFT).docx.pdf".into(),
            ),
        ];
        let named = search.named_document_ids(query, &files);
        assert!(
            named.contains(&"services".to_string()),
            "expected the named services file, got {named:?}"
        );
        let (lists, _) = search.search_lists(&[query], "s1", &files, 8).unwrap();
        let hits = super::fuse_passage_lists(&lists);
        assert!(!hits.is_empty());
        assert_eq!(hits[0].document_id, "services");
    }

    #[test]
    fn has_document_tracks_index_contents() {
        let (_dir, search) = index();
        assert!(!search.has_document("d1"));
        add(&search, "d1", "s1", "Note", "hello searchable body");
        assert!(search.has_document("d1"));
    }

    #[test]
    fn a_single_common_filename_token_does_not_pin_every_file() {
        let (_dir, search) = index();
        let files = vec![
            ("a".into(), "Services agreement one.pdf".into()),
            ("b".into(), "Investment agreement two.pdf".into()),
        ];
        let named = search.named_document_ids("agreement", &files);
        assert!(named.is_empty(), "got {named:?}");
    }

    #[test]
    fn hyphen_in_the_query_still_matches_unhyphenated_text() {
        let (_dir, search) = index();
        add(
            &search,
            "d1",
            "s1",
            "Pact",
            "The noncompete clause lasts two years.",
        );
        let hits = search
            .search_passages("non-compete clause", "s1", 8)
            .unwrap();
        assert!(
            hits.iter().any(|h| h.document_id == "d1"),
            "hyphenated query should hit unhyphenated body, got {:?}",
            hits.iter().map(|h| &h.body).collect::<Vec<_>>()
        );
    }

    #[test]
    fn unhyphenated_query_matches_hyphenated_body() {
        let (_dir, search) = index();
        add(
            &search,
            "d1",
            "s1",
            "Pact",
            "The non-compete clause lasts two years.",
        );
        let hits = search.search_passages("noncompete", "s1", 8).unwrap();
        assert!(
            hits.iter().any(|h| h.document_id == "d1"),
            "compact query should hit hyphenated body, got {:?}",
            hits.iter().map(|h| &h.body).collect::<Vec<_>>()
        );
    }

    fn hit(doc: &str, score: f32, body: &str) -> crate::types::SourcePassage {
        crate::types::SourcePassage {
            anchor: None,
            written_by_rebost: false,
            sid: String::new(),
            document_id: doc.into(),
            shelf_id: "s1".into(),
            title: doc.into(),
            section: None,
            page_start: None,
            page_end: None,
            body: body.into(),
            path: format!("/{doc}.md"),
            score,
        }
    }

    #[test]
    fn fusion_counts_one_vote_per_query_and_distinguishes_shared_openings() {
        let clause = "All terms are subject to approval by the signatories. ";
        let hit_a = hit("doc", 6.0, &format!("{clause}Term 4."));
        let hit_b = hit("doc", 4.0, &format!("{clause}Term 9."));
        let repeated = hit("doc", 1.0, "Standard disclaimer");
        let fused = super::fuse_passage_lists(&[
            vec![
                hit_a.clone(),
                repeated.clone(),
                repeated.clone(),
                repeated,
                hit_b,
            ],
            vec![hit_a.clone()],
        ]);
        assert_eq!(fused.len(), 3);
        assert_eq!(fused[0].body, hit_a.body);
    }

    #[test]
    fn fuse_prefers_passages_that_appear_in_several_lists() {
        let shared = hit("d1", 5.0, "shared body of the clause");
        let only_first = hit("d2", 9.0, "only in the first list");
        let fused = super::fuse_passage_lists(&[
            vec![only_first.clone(), shared.clone()],
            vec![shared.clone()],
            vec![shared],
        ]);
        assert_eq!(fused[0].document_id, "d1");
        assert!(fused.iter().any(|p| p.document_id == "d2"));
        assert!(fused[0].score > 4.0);
    }

    fn axis(i: usize) -> Vec<f32> {
        let mut vector = vec![0.0; crate::search::vectors::DIMS];
        vector[i] = 1.0;
        vector
    }

    fn first_passage_key(search: &SearchIndex, id: &str) -> u64 {
        let passage = &search.document_passages(id).unwrap()[0];
        crate::search::vectors::passage_key(
            passage.section.as_deref(),
            passage.page_start,
            &passage.body,
        )
    }

    #[test]
    fn vector_hits_resolve_to_index_passages_and_go_with_the_document() {
        let (_dir, search) = index();
        add(
            &search,
            "d1",
            "s1",
            "Pact",
            "Either party may end this agreement.",
        );
        add(&search, "d2", "s1", "Menu", "Lunch is served at noon.");
        let key = |id: &str| first_passage_key(&search, id);
        search
            .vectors
            .write(
                "s1",
                "d1",
                "sha256:d1",
                &[(key("d1"), axis(0)), (7, axis(1))],
            )
            .unwrap();
        search
            .vectors
            .write("s1", "d2", "sha256:d2", &[(key("d2"), axis(2))])
            .unwrap();

        let hits = search.vector_hits("s1", &axis(0), 3).unwrap();
        assert_eq!(hits[0].document_id, "d1");
        assert_eq!(hits[0].body, "Either party may end this agreement.");
        assert!((hits[0].score - 1.0).abs() < 0.01);
        // Key 7 names no passage in the index, so only the two real ones come back.
        assert_eq!(hits.len(), 2);

        search.remove_document("d1").unwrap();
        let left: Vec<_> = search
            .vector_hits("s1", &axis(0), 3)
            .unwrap()
            .into_iter()
            .map(|hit| hit.document_id)
            .collect();
        assert_eq!(left, ["d2"]);
        search.remove_shelf("s1").unwrap();
        assert!(search.vector_hits("s1", &axis(2), 3).unwrap().is_empty());
    }

    #[test]
    fn a_file_read_again_is_embedded_again() {
        let (_dir, search) = index();
        add(&search, "d1", "s1", "Scan", "Ths pge was scnned.");
        let key = first_passage_key(&search, "d1");
        search
            .vectors
            .write("s1", "d1", "sha256:d1", &[(key, axis(0))])
            .unwrap();
        assert!(search.vectors.is_current("s1", "d1", "sha256:d1"));
        add(&search, "d1", "s1", "Scan", "This page was scanned.");
        assert!(!search.vectors.is_current("s1", "d1", "sha256:d1"));
    }

    #[test]
    fn passages_found_by_meaning_join_the_word_hits() {
        let (_dir, search) = index();
        add(
            &search,
            "d1",
            "s1",
            "Pact",
            "Either party may terminate this agreement.",
        );
        add(
            &search,
            "d2",
            "s1",
            "Telework",
            "Staff can work from home on Fridays.",
        );
        for (id, vector) in [("d1", axis(0)), ("d2", axis(1))] {
            let key = first_passage_key(&search, id);
            search
                .vectors
                .write("s1", id, "sha256:x", &[(key, vector)])
                .unwrap();
        }
        let (mut lists, _) = search.search_lists(&["terminate"], "s1", &[], 8).unwrap();
        // Closest to d2, then d1.
        let mut question = axis(1);
        question[0] = 0.5;
        lists.push(search.vector_hits("s1", &question, 8).unwrap());
        let fused: Vec<_> = super::fuse_passage_lists(&lists)
            .into_iter()
            .map(|hit| hit.document_id)
            .collect();
        // Found both ways first, then by meaning alone.
        assert_eq!(fused, ["d1", "d2"]);
    }

    #[test]
    fn fused_search_keeps_hits_from_each_query() {
        let (_dir, search) = index();
        add(
            &search,
            "d1",
            "s1",
            "A",
            "The zebra lives in the east wing.",
        );
        add(
            &search,
            "d2",
            "s1",
            "B",
            "Bad leaver clauses apply on termination.",
        );
        let files = vec![("d1".into(), "a.md".into()), ("d2".into(), "b.md".into())];
        let (lists, _) = search
            .search_lists(&["zebra east", "bad leaver termination"], "s1", &files, 8)
            .unwrap();
        let hits = super::fuse_passage_lists(&lists);
        let ids: std::collections::HashSet<_> =
            hits.iter().map(|h| h.document_id.as_str()).collect();
        assert!(ids.contains("d1"), "{ids:?}");
        assert!(ids.contains("d2"), "{ids:?}");
    }

    #[test]
    fn message_search_can_limit_to_listed_threads() {
        let (_dir, search) = index();
        let now = jiff::Timestamp::now();
        search
            .index_message(
                "t_kitchen",
                "m1",
                "user",
                "The office move budget is twelve thousand euros.",
                Some("en"),
                now,
            )
            .unwrap();
        search
            .index_message(
                "t_office",
                "m2",
                "user",
                "The office move budget is ninety thousand euros.",
                Some("en"),
                now,
            )
            .unwrap();
        let kitchen = vec!["t_kitchen".to_string()];
        let hits = search
            .search_messages("office move budget", Some("t_now"), Some(&kitchen), &[], 8)
            .unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].thread_id, "t_kitchen");
        assert!(search
            .search_messages("office move budget", Some("t_now"), Some(&[]), &[], 8)
            .unwrap()
            .is_empty());
        let skip = vec!["m1".to_string()];
        assert!(search
            .search_messages("office move budget", None, Some(&kitchen), &skip, 8)
            .unwrap()
            .is_empty());
    }
}
