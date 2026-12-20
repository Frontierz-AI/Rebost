//! Privacy Lens detection layer, built on `pii-vault`.
//!
//! Rebost records categories and counts, never the sensitive values:
//! email, phone, iban, nif, nie, credit_card, ip_address, ssn, name.
//! An anonymized copy reads the values only to replace them.

use pii_vault::{
    recognizer::{PatternDef, RecognizerDef, RegexRecognizer},
    Analyzer, EntityType, Recognizer, RecognizerResult,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use tantivy::tokenizer::{
    AsciiFoldingFilter, LowerCaser, SimpleTokenizer, TextAnalyzer, TokenStream,
};

/// Rebost-facing PII summary stored on Cards.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct PiiSummary {
    pub total: u32,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub categories: BTreeMap<String, u32>,
}

const SCORE_THRESHOLD: f64 = 0.5;

/// Map a pii-vault entity type to the Rebost category key.
fn category_of(entity: &str) -> Option<&'static str> {
    match entity {
        "EMAIL_ADDRESS" => Some("email"),
        "PHONE_NUMBER" => Some("phone"),
        "IBAN_CODE" => Some("iban"),
        "ES_NIF" => Some("nif"),
        "ES_NIE" => Some("nie"),
        "CREDIT_CARD" => Some("credit_card"),
        "IP_ADDRESS" => Some("ip_address"),
        "US_SSN" => Some("ssn"),
        "PERSON_NAME" => Some("name"),
        _ => None,
    }
}

/// Placeholder used by "Copy without personal information".
fn placeholder_of(category: &str) -> &'static str {
    match category {
        "email" => "[EMAIL_ADDRESS]",
        "phone" => "[PHONE]",
        "iban" => "[IBAN]",
        "nif" => "[NIF]",
        "nie" => "[NIE]",
        "credit_card" => "[CREDIT_CARD]",
        "ip_address" => "[IP_ADDRESS]",
        "ssn" => "[SSN]",
        "name" => "[NAME]",
        _ => "[PERSONAL_INFORMATION]",
    }
}

/// Mentions are the same value when they differ only in case, accents or
/// spacing. Numbers also ignore their separators.
fn same_value(category: &str, value: &str) -> String {
    match category {
        "name" => {
            let mut analyzer = TextAnalyzer::builder(SimpleTokenizer::default())
                .filter(LowerCaser)
                .filter(AsciiFoldingFilter)
                .build();
            let mut stream = analyzer.token_stream(value);
            let mut words = Vec::new();
            while let Some(token) = stream.next() {
                words.push(token.text.clone());
            }
            words.join(" ")
        }
        "email" | "ip_address" => value.to_lowercase(),
        _ => value
            .chars()
            .filter(|c| c.is_alphanumeric())
            .flat_map(char::to_lowercase)
            .collect(),
    }
}

/// `form` with any spacing, never as part of a longer word.
fn whole_words(form: &str) -> String {
    let edge = |c: Option<char>| match c {
        Some(c) if c.is_alphanumeric() => r"\b",
        _ => "",
    };
    let words: Vec<String> = form.split_whitespace().map(regex::escape).collect();
    format!(
        "{}{}{}",
        edge(form.chars().next()),
        words.join(r"\s+"),
        edge(form.chars().last())
    )
}

/// Values per search pass, which keeps each pattern small.
const VALUES_PER_PASS: usize = 256;

/// A recognized value: its category and byte range in the text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PiiSpan {
    pub category: &'static str,
    pub start: usize,
    pub end: usize,
}

/// One personal value in a document and the placeholder that stands in for it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Replacement {
    pub category: &'static str,
    /// As it first appears.
    pub value: String,
    pub placeholder: String,
    /// How many places it appears in.
    pub count: usize,
}

/// A run of the document's text. `item` marks one place a value appears, by
/// its index in [`Anonymized::items`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Piece {
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub item: Option<usize>,
}

/// A document cut at every place a personal value appears.
#[derive(Debug, Clone, Serialize)]
pub struct Anonymized {
    pub items: Vec<Replacement>,
    pub pieces: Vec<Piece>,
}

impl Anonymized {
    /// The copy: each value replaced by its placeholder, except the items in
    /// `off`, which keep their original text.
    pub fn text(&self, off: &[usize]) -> String {
        self.pieces
            .iter()
            .map(|piece| match piece.item {
                Some(item) if !off.contains(&item) => self.items[item].placeholder.as_str(),
                _ => piece.text.as_str(),
            })
            .collect()
    }
}

/// A one-pattern pii-vault recognizer. It never gets context words: pii-vault
/// cuts its context window at byte offsets and panics inside multibyte text,
/// so recognizers that need context check it with [`near_any`].
fn regex_recognizer(
    name: &str,
    entity: &str,
    regex: &str,
    score: f64,
    validators: &[&str],
) -> RegexRecognizer {
    let def = RecognizerDef {
        name: name.to_string(),
        entity_type: entity.to_string(),
        version: "1".to_string(),
        patterns: vec![PatternDef {
            name: name.to_string(),
            regex: regex.to_string(),
            score,
        }],
        context_words: Vec::new(),
        context_score_boost: 0.0,
        deny_list: Vec::new(),
        validators: validators.iter().map(|v| v.to_string()).collect(),
        supported_languages: None,
    };
    RegexRecognizer::from_def(def).expect("built-in recognizer regex must compile")
}

/// Whether one of `words` appears within `radius` bytes of a match, widened
/// to whole characters.
fn near_any(text: &str, start: usize, end: usize, radius: usize, words: &[&str]) -> bool {
    let lo = text.floor_char_boundary(start.saturating_sub(radius));
    let hi = text.ceil_char_boundary(end + radius);
    let window = text[lo..hi].to_lowercase();
    words.iter().any(|word| window.contains(word))
}

/// Spanish NIF (DNI + control letter), NIE and CIF with real checksum
/// validation — pii-vault has no built-in Spanish validators, so this is a
/// custom `Recognizer`.
struct SpanishIdRecognizer {
    entities: Vec<EntityType>,
    nif_re: regex::Regex,
    nie_re: regex::Regex,
    cif_re: regex::Regex,
}

const DNI_LETTERS: &[u8] = b"TRWAGMYFPDXBNJZSQVHLCKE";

fn nif_valid(candidate: &str) -> bool {
    let (digits, letter) = candidate.split_at(8);
    let Ok(number) = digits.parse::<u64>() else {
        return false;
    };
    let expected = DNI_LETTERS[(number % 23) as usize] as char;
    letter.starts_with(expected)
}

fn nie_valid(candidate: &str) -> bool {
    let mut chars = candidate.chars();
    let prefix = match chars.next() {
        Some('X') => '0',
        Some('Y') => '1',
        Some('Z') => '2',
        _ => return false,
    };
    let rest: String = chars.collect();
    let (digits, letter) = rest.split_at(7);
    let Ok(number) = format!("{prefix}{digits}").parse::<u64>() else {
        return false;
    };
    let expected = DNI_LETTERS[(number % 23) as usize] as char;
    letter.starts_with(expected)
}

fn cif_valid(candidate: &str) -> bool {
    let bytes = candidate.as_bytes();
    if bytes.len() != 9 {
        return false;
    }
    let org = bytes[0] as char;
    let digits = &candidate[1..8];
    let control = bytes[8] as char;
    let Ok(_) = digits.parse::<u32>() else {
        return false;
    };
    let mut even_sum = 0u32;
    let mut odd_sum = 0u32;
    for (i, c) in digits.chars().enumerate() {
        let d = c.to_digit(10).unwrap();
        if i % 2 == 0 {
            // 1st, 3rd, 5th, 7th digit: double and add digits
            let dd = d * 2;
            odd_sum += dd / 10 + dd % 10;
        } else {
            even_sum += d;
        }
    }
    let total = even_sum + odd_sum;
    let control_digit = (10 - (total % 10)) % 10;
    let control_letter = b"JABCDEFGHI"[control_digit as usize] as char;
    match org {
        // Organisations whose control must be a letter
        'K' | 'P' | 'Q' | 'S' | 'N' | 'W' | 'R' => control == control_letter,
        // Organisations whose control must be a digit
        'A' | 'B' | 'E' | 'H' => control
            .to_digit(10)
            .map(|d| d == control_digit)
            .unwrap_or(false),
        // Everything else accepts both forms
        _ => {
            control
                .to_digit(10)
                .map(|d| d == control_digit)
                .unwrap_or(false)
                || control == control_letter
        }
    }
}

impl SpanishIdRecognizer {
    fn new() -> Self {
        Self {
            entities: vec![EntityType::new("ES_NIF"), EntityType::new("ES_NIE")],
            nif_re: regex::Regex::new(r"\b[0-9]{8}[A-HJ-NP-TV-Z]\b").unwrap(),
            nie_re: regex::Regex::new(r"\b[XYZ][0-9]{7}[A-HJ-NP-TV-Z]\b").unwrap(),
            cif_re: regex::Regex::new(r"\b[ABCDEFGHJKLMNPQRSUVW][0-9]{7}[0-9A-J]\b").unwrap(),
        }
    }
}

impl Recognizer for SpanishIdRecognizer {
    fn name(&self) -> &str {
        "spanish_id"
    }

    fn supported_entities(&self) -> &[EntityType] {
        &self.entities
    }

    fn analyze(&self, text: &str, entities: &[EntityType]) -> Vec<RecognizerResult> {
        let want_nif = entities.is_empty() || entities.iter().any(|e| e.as_str() == "ES_NIF");
        let want_nie = entities.is_empty() || entities.iter().any(|e| e.as_str() == "ES_NIE");
        let mut out = Vec::new();
        if want_nif {
            for m in self.nif_re.find_iter(text) {
                if nif_valid(m.as_str()) {
                    out.push(RecognizerResult {
                        entity_type: EntityType::new("ES_NIF"),
                        start: m.start(),
                        end: m.end(),
                        score: 0.95,
                        recognizer_name: Some("es_nif".into()),
                    });
                }
            }
            // Company NIF (formerly CIF) counts under the nif category.
            for m in self.cif_re.find_iter(text) {
                if cif_valid(m.as_str()) {
                    out.push(RecognizerResult {
                        entity_type: EntityType::new("ES_NIF"),
                        start: m.start(),
                        end: m.end(),
                        score: 0.85,
                        recognizer_name: Some("es_cif".into()),
                    });
                }
            }
        }
        if want_nie {
            for m in self.nie_re.find_iter(text) {
                if nie_valid(m.as_str()) {
                    out.push(RecognizerResult {
                        entity_type: EntityType::new("ES_NIE"),
                        start: m.start(),
                        end: m.end(),
                        score: 0.95,
                        recognizer_name: Some("es_nie".into()),
                    });
                }
            }
        }
        out
    }
}

/// Phone numbers. International and North American forms count on their own;
/// a Spanish nine-digit number only beside a phone word.
struct PhoneRecognizer {
    entities: Vec<EntityType>,
    patterns: [(regex::Regex, f64); 3],
}

const PHONE_CONTEXT: &[&str] = &[
    "tel",
    "tél",
    "phone",
    "teléfono",
    "telefono",
    "telèfon",
    "mòbil",
    "móvil",
    "movil",
    "mobile",
    "fax",
    "whatsapp",
    "llamar",
    "trucar",
    "call",
    "contact",
    "contacto",
    "contacte",
];

impl PhoneRecognizer {
    fn new() -> Self {
        let pattern = |re: &str| regex::Regex::new(re).unwrap();
        Self {
            entities: vec![EntityType::new("PHONE_NUMBER")],
            patterns: [
                (
                    pattern(
                        r"(?:\+|00)[1-9][0-9]{0,2}[ .\-]?\(?[0-9]{1,4}\)?(?:[ .\-]?[0-9]{2,4}){2,4}",
                    ),
                    0.85,
                ),
                (
                    pattern(r"\b[6789][0-9]{2}[ .\-]?[0-9]{3}[ .\-]?[0-9]{3}\b"),
                    0.35,
                ),
                (
                    pattern(
                        r"\b(?:\+?1[\s.\-]?)?(?:\(?[0-9]{3}\)?[\s.\-])[0-9]{3}[\s.\-][0-9]{4}\b",
                    ),
                    0.8,
                ),
            ],
        }
    }
}

impl Recognizer for PhoneRecognizer {
    fn name(&self) -> &str {
        "phone"
    }

    fn supported_entities(&self) -> &[EntityType] {
        &self.entities
    }

    fn analyze(&self, text: &str, entities: &[EntityType]) -> Vec<RecognizerResult> {
        let want = entities.is_empty() || entities.iter().any(|e| e.as_str() == "PHONE_NUMBER");
        if !want {
            return Vec::new();
        }
        let mut out = Vec::new();
        for (re, base) in &self.patterns {
            for m in re.find_iter(text) {
                let context = near_any(text, m.start(), m.end(), 100, PHONE_CONTEXT);
                out.push(RecognizerResult {
                    entity_type: EntityType::new("PHONE_NUMBER"),
                    start: m.start(),
                    end: m.end(),
                    score: if context {
                        (base + 0.35).min(1.0)
                    } else {
                        *base
                    },
                    recognizer_name: Some("phone".into()),
                });
            }
        }
        out
    }
}

/// US Social Security numbers and ITINs (`AAA-GG-SSSS`). Dashed or spaced
/// forms count on their own; nine digits only with nearby context.
struct UsSsnRecognizer {
    entities: Vec<EntityType>,
    dashed: regex::Regex,
    compact: regex::Regex,
}

const SSN_CONTEXT: &[&str] = &["ssn", "ss#", "social security", "itin", "taxpayer id"];

fn ssn_parts_valid(area: u16, group: u16, serial: u16) -> bool {
    if group == 0 || serial == 0 {
        return false;
    }
    if area == 0 || area == 666 {
        return false;
    }
    if (900..1000).contains(&area) {
        return (70..=88).contains(&group)
            || (90..=92).contains(&group)
            || (94..=99).contains(&group);
    }
    area < 900
}

fn parse_ssn_digits(digits: &str) -> Option<(u16, u16, u16)> {
    if digits.len() != 9 || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let area = digits[0..3].parse().ok()?;
    let group = digits[3..5].parse().ok()?;
    let serial = digits[5..9].parse().ok()?;
    Some((area, group, serial))
}

fn ssn_candidate_valid(raw: &str) -> bool {
    let digits: String = raw.chars().filter(|c| c.is_ascii_digit()).collect();
    parse_ssn_digits(&digits).is_some_and(|(a, g, s)| ssn_parts_valid(a, g, s))
}

impl UsSsnRecognizer {
    fn new() -> Self {
        Self {
            entities: vec![EntityType::new("US_SSN")],
            dashed: regex::Regex::new(r"\b([0-9]{3})[- ]([0-9]{2})[- ]([0-9]{4})\b").unwrap(),
            compact: regex::Regex::new(r"\b[0-9]{9}\b").unwrap(),
        }
    }
}

impl Recognizer for UsSsnRecognizer {
    fn name(&self) -> &str {
        "us_ssn"
    }

    fn supported_entities(&self) -> &[EntityType] {
        &self.entities
    }

    fn analyze(&self, text: &str, entities: &[EntityType]) -> Vec<RecognizerResult> {
        let want = entities.is_empty() || entities.iter().any(|e| e.as_str() == "US_SSN");
        if !want {
            return Vec::new();
        }
        let mut out = Vec::new();
        for m in self.dashed.find_iter(text) {
            if ssn_candidate_valid(m.as_str()) {
                out.push(RecognizerResult {
                    entity_type: EntityType::new("US_SSN"),
                    start: m.start(),
                    end: m.end(),
                    score: 0.95,
                    recognizer_name: Some("us_ssn".into()),
                });
            }
        }
        for m in self.compact.find_iter(text) {
            if !ssn_candidate_valid(m.as_str()) {
                continue;
            }
            if !near_any(text, m.start(), m.end(), 48, SSN_CONTEXT) {
                continue;
            }
            // Skip nine digits that are already covered by a dashed/spaced hit.
            let overlaps = out
                .iter()
                .any(|hit| hit.start < m.end() && m.start() < hit.end);
            if overlaps {
                continue;
            }
            out.push(RecognizerResult {
                entity_type: EntityType::new("US_SSN"),
                start: m.start(),
                end: m.end(),
                score: 0.85,
                recognizer_name: Some("us_ssn_compact".into()),
            });
        }
        out
    }
}

/// Labeled or honorific person names, plus a name sitting next to an SSN.
/// Title-case headings ("Staff Handbook") are not counted.
struct PersonNameRecognizer {
    entities: Vec<EntityType>,
    honorific: regex::Regex,
    labeled: regex::Regex,
    before_ssn: regex::Regex,
    after_ssn: regex::Regex,
}

/// The words of a name share a line: the next line ("Director") is not a surname.
const PERSON_NAME: &str =
    r"\p{Lu}[\p{L}'’\-]{1,23}(?:[^\S\r\n]+\p{Lu}\.)?(?:[^\S\r\n]+\p{Lu}[\p{L}'’\-]{1,23}){1,2}";

const NAME_STOP: &[&str] = &[
    "united",
    "states",
    "social",
    "security",
    "internal",
    "revenue",
    "federal",
    "staff",
    "handbook",
    "privacy",
    "policy",
    "northwind",
    "office",
    "kitchen",
    "page",
    "form",
    "schedule",
    "exhibit",
    "attachment",
    "appendix",
    "chapter",
    "section",
    "table",
    "figure",
    "roster",
    "document",
    "application",
    "agreement",
    "contract",
    "corporation",
    "international",
    "national",
    "american",
    "european",
];

fn name_blocked(name: &str) -> bool {
    let lower = name.to_lowercase();
    if matches!(
        lower.as_str(),
        "social security" | "united states" | "internal revenue" | "los angeles" | "new york"
    ) {
        return true;
    }
    lower
        .split(|c: char| !c.is_alphabetic())
        .any(|word| !word.is_empty() && NAME_STOP.contains(&word))
}

/// A last word followed by a colon is the next field's label ("Email:"), not a
/// surname.
fn push_name(out: &mut Vec<(usize, usize, f64)>, text: &str, start: usize, end: usize, score: f64) {
    let end = if text[end..].trim_start_matches([' ', '\t']).starts_with(':') {
        text[start..end]
            .rfind(char::is_whitespace)
            .map_or(end, |cut| start + cut)
    } else {
        end
    };
    if name_blocked(&text[start..end])
        || out
            .iter()
            .any(|&(existing_start, existing_end, _)| existing_start < end && start < existing_end)
    {
        return;
    }
    out.push((start, end, score));
}

impl PersonNameRecognizer {
    fn new() -> Self {
        let person = PERSON_NAME;
        Self {
            entities: vec![EntityType::new("PERSON_NAME")],
            honorific: regex::Regex::new(&format!(
                r"\b(?:Mr|Mrs|Ms|Miss|Dr|Prof|Sr|Sra|Srta|Mx)\.?\s+({person})\b"
            ))
            .unwrap(),
            labeled: regex::Regex::new(&format!(
                r"(?i)\b(?:full\s+name|employee(?:\s+name)?|patient(?:\s+name)?|applicant(?:\s+name)?|signed\s+by|prepared\s+by|nombre(?:\s+completo|\s+y\s+apellidos)?|nom|name)\s*[:\-]\s*(?-i:({person}))\b"
            ))
            .unwrap(),
            before_ssn: regex::Regex::new(&format!(
                r"({person})\s+[0-9]{{3}}[- ][0-9]{{2}}[- ][0-9]{{4}}\b"
            ))
            .unwrap(),
            after_ssn: regex::Regex::new(&format!(
                r"\b[0-9]{{3}}[- ][0-9]{{2}}[- ][0-9]{{4}}\s+({person})\b"
            ))
            .unwrap(),
        }
    }
}

impl Recognizer for PersonNameRecognizer {
    fn name(&self) -> &str {
        "person_name"
    }

    fn supported_entities(&self) -> &[EntityType] {
        &self.entities
    }

    fn analyze(&self, text: &str, entities: &[EntityType]) -> Vec<RecognizerResult> {
        let want = entities.is_empty() || entities.iter().any(|e| e.as_str() == "PERSON_NAME");
        if !want {
            return Vec::new();
        }
        let mut spans: Vec<(usize, usize, f64)> = Vec::new();
        for caps in self.honorific.captures_iter(text) {
            let Some(name) = caps.get(1) else { continue };
            push_name(&mut spans, text, name.start(), name.end(), 0.9);
        }
        for caps in self.labeled.captures_iter(text) {
            let Some(name) = caps.get(1) else { continue };
            push_name(&mut spans, text, name.start(), name.end(), 0.85);
        }
        for caps in self.before_ssn.captures_iter(text) {
            let Some(name) = caps.get(1) else { continue };
            let full = caps.get(0).unwrap();
            let ssn = &text[name.end()..full.end()];
            if !ssn_candidate_valid(ssn.trim()) {
                continue;
            }
            push_name(&mut spans, text, name.start(), name.end(), 0.8);
        }
        for caps in self.after_ssn.captures_iter(text) {
            let Some(name) = caps.get(1) else { continue };
            let full = caps.get(0).unwrap();
            let ssn = &text[full.start()..name.start()];
            if !ssn_candidate_valid(ssn.trim()) {
                continue;
            }
            push_name(&mut spans, text, name.start(), name.end(), 0.8);
        }
        spans
            .into_iter()
            .map(|(start, end, score)| RecognizerResult {
                entity_type: EntityType::new("PERSON_NAME"),
                start,
                end,
                score,
                recognizer_name: Some("person_name".into()),
            })
            .collect()
    }
}

/// The Rebost PII scanner. Cheap to construct; hold one per app.
pub struct PiiScanner {
    analyzer: Analyzer,
}

impl Default for PiiScanner {
    fn default() -> Self {
        Self::new()
    }
}

impl PiiScanner {
    pub fn new() -> Self {
        let recognizers: Vec<Box<dyn Recognizer>> = vec![
            Box::new(regex_recognizer(
                "email",
                "EMAIL_ADDRESS",
                r"\b[A-Za-z0-9._%+\-]+@[A-Za-z0-9.\-]+\.[A-Za-z]{2,}\b",
                0.9,
                &[],
            )),
            Box::new(PhoneRecognizer::new()),
            Box::new(regex_recognizer(
                "iban",
                "IBAN_CODE",
                r"\b[A-Z]{2}[0-9]{2}(?:[ ]?[A-Z0-9]){10,30}\b",
                0.9,
                &["iban"],
            )),
            Box::new(regex_recognizer(
                "credit_card",
                "CREDIT_CARD",
                r"\b(?:[0-9][ \-]?){12,18}[0-9]\b",
                0.75,
                &["luhn"],
            )),
            Box::new(regex_recognizer(
                "ip",
                "IP_ADDRESS",
                r"\b(?:(?:25[0-5]|2[0-4][0-9]|1[0-9][0-9]|[1-9]?[0-9])\.){3}(?:25[0-5]|2[0-4][0-9]|1[0-9][0-9]|[1-9]?[0-9])\b",
                0.6,
                &[],
            )),
            Box::new(SpanishIdRecognizer::new()),
            Box::new(UsSsnRecognizer::new()),
            Box::new(PersonNameRecognizer::new()),
        ];
        Self {
            analyzer: Analyzer::new(recognizers),
        }
    }

    /// Every recognized value in `text`, in order. A value that overlaps the
    /// one before it joins it, so spans never overlap.
    pub fn find(&self, text: &str) -> Vec<PiiSpan> {
        let mut spans: Vec<PiiSpan> = Vec::new();
        for entity in self.analyzer.analyze(text, &[], SCORE_THRESHOLD).entities {
            let Some(category) = category_of(entity.entity_type.as_str()) else {
                continue;
            };
            match spans.last_mut() {
                Some(last) if entity.start < last.end => last.end = last.end.max(entity.end),
                _ => spans.push(PiiSpan {
                    category,
                    start: entity.start,
                    end: entity.end,
                }),
            }
        }
        spans
    }

    /// Category counts for the Privacy Lens. Counts occurrences, and never
    /// keeps the matched values.
    pub fn summarize(&self, text: &str) -> PiiSummary {
        let mut summary = PiiSummary::default();
        for span in self.find(text) {
            *summary
                .categories
                .entry(span.category.to_string())
                .or_insert(0) += 1;
            summary.total += 1;
        }
        summary
    }

    /// "Copy without personal information": replace recognized identifiers
    /// with typed placeholders, locally.
    pub fn redact(&self, text: &str) -> String {
        let mut out = String::with_capacity(text.len());
        let mut at = 0;
        for span in self.find(text) {
            out.push_str(&text[at..span.start]);
            out.push_str(placeholder_of(span.category));
            at = span.end;
        }
        out + &text[at..]
    }

    /// Whether `text` contains any recognized personal information — used to
    /// decide whether to offer "Copy without personal information".
    pub fn contains_pii(&self, text: &str) -> bool {
        !self.find(text).is_empty()
    }

    /// Every place a personal value appears in `text`, and its placeholder:
    /// `[{label} {n}]`, numbered per category in order of appearance. A value
    /// keeps its placeholder wherever it appears, also where it was not
    /// recognized on its own, as a name after "Name:" and again in prose.
    pub fn anonymize(&self, text: &str, label: impl Fn(&str) -> String) -> Anonymized {
        let mut items: Vec<Replacement> = Vec::new();
        let mut known: HashMap<(&str, String), usize> = HashMap::new();
        let mut numbers: HashMap<&str, usize> = HashMap::new();
        // Start → (end, item), never overlapping.
        let mut spans: BTreeMap<usize, (usize, usize)> = BTreeMap::new();
        for span in self.find(text) {
            let value = &text[span.start..span.end];
            let item = *known
                .entry((span.category, same_value(span.category, value)))
                .or_insert_with(|| {
                    let number = numbers.entry(span.category).or_default();
                    *number += 1;
                    items.push(Replacement {
                        category: span.category,
                        value: value.to_owned(),
                        placeholder: format!("[{} {number}]", label(span.category)),
                        count: 0,
                    });
                    items.len() - 1
                });
            spans.insert(span.start, (span.end, item));
        }

        let forms: HashMap<String, usize> = spans
            .iter()
            .map(|(&start, &(end, item))| (crate::search::fold_ws(&text[start..end]), item))
            .collect();
        let mut longest_first: Vec<&String> = forms.keys().collect();
        longest_first.sort_by(|a, b| b.len().cmp(&a.len()).then(a.cmp(b)));
        for pass in longest_first.chunks(VALUES_PER_PASS) {
            let pattern: Vec<String> = pass.iter().map(|form| whole_words(form)).collect();
            let values = regex::RegexBuilder::new(&pattern.join("|"))
                .case_insensitive(true)
                .build()
                .expect("escaped values of bounded length compile");
            for found in values.find_iter(text) {
                let taken = spans
                    .range(..found.end())
                    .next_back()
                    .is_some_and(|(_, &(end, _))| end > found.start());
                if let (false, Some(&item)) =
                    (taken, forms.get(&crate::search::fold_ws(found.as_str())))
                {
                    spans.insert(found.start(), (found.end(), item));
                }
            }
        }

        let mut pieces = Vec::with_capacity(spans.len() * 2 + 1);
        let mut at = 0;
        for (start, (end, item)) in spans {
            if at < start {
                pieces.push(Piece {
                    text: text[at..start].to_owned(),
                    item: None,
                });
            }
            pieces.push(Piece {
                text: text[start..end].to_owned(),
                item: Some(item),
            });
            items[item].count += 1;
            at = end;
        }
        if at < text.len() {
            pieces.push(Piece {
                text: text[at..].to_owned(),
                item: None,
            });
        }
        Anonymized { items, pieces }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scanner() -> PiiScanner {
        PiiScanner::new()
    }

    #[test]
    fn detects_spec_example() {
        let text = "Please pay ES7620770024003102575766 and email maria@example.com.";
        let summary = scanner().summarize(text);
        assert_eq!(summary.categories.get("iban"), Some(&1));
        assert_eq!(summary.categories.get("email"), Some(&1));
    }

    #[test]
    fn redacts_like_the_spec() {
        let text = "Please pay ES7620770024003102575766 and email maria@example.com.";
        let redacted = scanner().redact(text);
        assert_eq!(redacted, "Please pay [IBAN] and email [EMAIL_ADDRESS].");
    }

    #[test]
    fn validates_nif_checksums() {
        // 12345678Z is the canonical valid example (12345678 % 23 = 14 → 'Z').
        assert!(nif_valid("12345678Z"));
        assert!(!nif_valid("12345678A"));
        let s = scanner();
        let found = s.summarize("Employee NIF: 12345678Z");
        assert_eq!(found.categories.get("nif"), Some(&1));
        let none = s.summarize("Employee NIF: 12345678A");
        assert_eq!(none.categories.get("nif"), None);
    }

    #[test]
    fn validates_nie_checksums() {
        // X1234567L: 01234567 % 23 = 12 → 'L'.
        assert!(nie_valid("X1234567L"));
        assert!(!nie_valid("X1234567T"));
        let found = scanner().summarize("NIE X1234567L");
        assert_eq!(found.categories.get("nie"), Some(&1));
    }

    #[test]
    fn credit_card_needs_luhn() {
        let s = scanner();
        let ok = s.summarize("Card: 4111 1111 1111 1111");
        assert_eq!(ok.categories.get("credit_card"), Some(&1));
        let bad = s.summarize("Card: 4111 1111 1111 1112");
        assert_eq!(bad.categories.get("credit_card"), None);
    }

    #[test]
    fn phones_need_prefix_or_context() {
        let s = scanner();
        // Bare 9 digits that could be an invoice number: not counted.
        let bare = s.summarize("Reference 612345678 approved");
        assert_eq!(bare.categories.get("phone"), None);
        // Same digits next to a phone context word: counted.
        let ctx = s.summarize("Teléfono: 612 345 678");
        assert_eq!(ctx.categories.get("phone"), Some(&1));
        // International prefix alone is enough.
        let intl = s.summarize("Reach us at +34 612 345 678");
        assert_eq!(intl.categories.get("phone"), Some(&1));
    }

    #[test]
    fn no_pii_no_changes() {
        let s = scanner();
        let text =
            "EBITDA stands for earnings before interest, taxes, depreciation and amortization.";
        assert!(!s.contains_pii(text));
        assert_eq!(s.redact(text), text);
    }

    #[test]
    fn detects_us_ssn_and_labeled_names() {
        let s = scanner();
        let text = "\
Employee Roster
Name: John Smith
SSN: 078-05-1120
Name: Jane Doe
SSN: 219-09-9999
Phone: (415) 555-2671
";
        let summary = s.summarize(text);
        assert_eq!(summary.categories.get("ssn"), Some(&2), "{summary:?}");
        assert_eq!(summary.categories.get("name"), Some(&2), "{summary:?}");
        assert_eq!(summary.categories.get("phone"), Some(&1), "{summary:?}");
        let redacted = s.redact(text);
        assert!(!redacted.contains("078-05-1120"));
        assert!(!redacted.contains("John Smith"));
    }

    #[test]
    fn detects_names_beside_ssn_without_labels() {
        let s = scanner();
        let text = "John Smith    078-05-1120\nJane Doe      219-09-9999\n";
        let summary = s.summarize(text);
        assert_eq!(summary.categories.get("ssn"), Some(&2), "{summary:?}");
        assert_eq!(summary.categories.get("name"), Some(&2), "{summary:?}");
    }

    #[test]
    fn compact_ssn_needs_context() {
        let s = scanner();
        let bare = s.summarize("Invoice 078051120 approved");
        assert_eq!(bare.categories.get("ssn"), None, "{bare:?}");
        let labeled = s.summarize("SSN 078051120");
        assert_eq!(labeled.categories.get("ssn"), Some(&1), "{labeled:?}");
        let invalid = s.summarize("SSN 000-00-0000");
        assert_eq!(invalid.categories.get("ssn"), None, "{invalid:?}");
    }

    #[test]
    fn title_case_headings_are_not_names() {
        let s = scanner();
        let text =
            "Staff Handbook\nUnited States\nThe office kitchen is restocked every Tuesday morning.";
        assert!(!s.contains_pii(text));
    }

    #[test]
    fn context_windows_stay_on_character_boundaries() {
        let s = scanner();
        // 100 bytes before the number falls inside an "é".
        let accented = format!("{} 612 345 678", "é".repeat(60));
        assert_eq!(s.summarize(&accented).categories.get("phone"), None);
        let labeled = format!("{} Teléfono 612 345 678", "é".repeat(60));
        assert_eq!(s.summarize(&labeled).categories.get("phone"), Some(&1));
    }

    #[test]
    fn only_ascii_digits_form_identifiers() {
        let s = scanner();
        // Fullwidth digits are three bytes each.
        assert!(!s.contains_pii("１２３４５６７８Z X１２３４５６７L"));
    }

    fn spanish(category: &str) -> String {
        let key = format!("anonymize.labels.{category}");
        rust_i18n::t!(&key, locale = "es").into_owned()
    }

    #[test]
    fn the_same_value_keeps_its_placeholder_and_numbers_count_per_category() {
        let text = "Name: Ana García\nEmail: ana@example.com\nName: ANA GARCIA\n\
Nombre: Joan Puig\nEscribe a ANA@example.com o joan@example.org.";
        let copy = scanner().anonymize(text, spanish);
        assert_eq!(
            copy.text(&[]),
            "Name: [Persona 1]\nEmail: [Correo 1]\nName: [Persona 1]\n\
Nombre: [Persona 2]\nEscribe a [Correo 1] o [Correo 2]."
        );
        let items: Vec<_> = copy
            .items
            .iter()
            .map(|item| {
                (
                    item.category,
                    item.value.as_str(),
                    item.placeholder.as_str(),
                    item.count,
                )
            })
            .collect();
        assert_eq!(
            items,
            [
                ("name", "Ana García", "[Persona 1]", 2),
                ("email", "ana@example.com", "[Correo 1]", 2),
                ("name", "Joan Puig", "[Persona 2]", 1),
                ("email", "joan@example.org", "[Correo 2]", 1),
            ]
        );
    }

    #[test]
    fn a_recognized_value_is_replaced_wherever_it_appears() {
        let text = "Dr. John Smith\n\nJOHN SMITH signed for John\nSmith. John Smithson did not.";
        let copy = scanner().anonymize(text, str::to_owned);
        assert_eq!(
            copy.text(&[]),
            "Dr. [name 1]\n\n[name 1] signed for [name 1]. John Smithson did not."
        );
        assert_eq!(copy.items.len(), 1);
        assert_eq!(copy.items[0].count, 3);
    }

    #[test]
    fn overlapping_values_join_and_adjacent_ones_stay_apart() {
        let s = scanner();
        // The address starts at the phone number's last digits.
        let joined = "+34 612 345 678ana@example.com";
        assert_eq!(
            s.find(joined),
            [PiiSpan {
                category: "phone",
                start: 0,
                end: joined.len()
            }]
        );
        assert_eq!(s.redact(joined), "[PHONE]");
        let copy = s.anonymize("Tel: +34 612 345 678+34 612 345 678.", str::to_owned);
        assert_eq!(copy.text(&[]), "Tel: [phone 1][phone 1].");
        assert_eq!(copy.items[0].count, 2);
    }

    #[test]
    fn multibyte_text_is_cut_only_between_characters() {
        let text =
            "Nom: Àngel Martí 😀\n東京 angel@exemple.cat 🎉 Teléfono: 612 345 678 — àngel martí ✓";
        let copy = scanner().anonymize(text, spanish);
        assert_eq!(
            copy.text(&[]),
            "Nom: [Persona 1] 😀\n東京 [Correo 1] 🎉 Teléfono: [Teléfono 1] — [Persona 1] ✓"
        );
        let every: Vec<usize> = (0..copy.items.len()).collect();
        assert_eq!(copy.text(&every), text);
    }

    #[test]
    fn items_turned_off_keep_their_own_text_everywhere() {
        let text = "Name: Ana García\nANA GARCÍA pays ES7620770024003102575766.";
        let copy = scanner().anonymize(text, str::to_owned);
        assert_eq!(
            copy.text(&[0]),
            "Name: Ana García\nANA GARCÍA pays [iban 1]."
        );
        assert_eq!(
            copy.text(&[1]),
            "Name: [name 1]\n[name 1] pays ES7620770024003102575766."
        );
    }

    #[test]
    fn a_name_stops_before_the_next_line_and_the_next_label() {
        let text = "Signed by: John Smith\nDirector\nName: Ana García Email: ana@example.com";
        let copy = scanner().anonymize(text, str::to_owned);
        assert_eq!(
            copy.text(&[]),
            "Signed by: [name 1]\nDirector\nName: [name 2] Email: [email 1]"
        );
    }
}
