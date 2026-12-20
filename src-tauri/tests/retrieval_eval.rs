//! Retrieval eval suite — the ranking weights and gate constants are tuned
//! against these cases. Without the search models retrieval is lexical,
//! deterministic and multilingual; `EVAL_CASES` measure what the models add
//! for questions that share no words with the answer.

mod common;

use common::*;
use rebost::core::Ctx;
use rebost::search::gate;
use rebost::search::hybrid::{retrieve, Retrieval};
use rebost::types::SourcePassage;
use std::time::{Duration, Instant};
use tokio::sync::OnceCell;

struct Corpus {
    app: TestApp,
    shelf_id: String,
}

static CORPUS: OnceCell<Corpus> = OnceCell::const_new();

async fn corpus() -> &'static Corpus {
    CORPUS
        .get_or_init(|| async {
            let app = test_app();
            let shelf_id = make_shelf(&app, "Everything");
            for fixture in [
                fixture_contract_md(app.dir.path()),
                fixture_invoice_md(app.dir.path()),
                fixture_policies_ca_md(app.dir.path()),
                fixture_payroll_xlsx(app.dir.path()),
                fixture_brief_pdf(app.dir.path()),
            ] {
                ingest_file(&app, &shelf_id, &fixture).await;
            }
            Corpus { app, shelf_id }
        })
        .await
}

fn shelf_files(ctx: &Ctx, shelf_id: &str) -> Vec<(String, String)> {
    ctx.library
        .read()
        .unwrap()
        .documents(shelf_id)
        .into_iter()
        .map(|d| (d.id, d.file_name))
        .collect()
}

/// What Chat retrieves for a question at the default depth.
async fn retrieved(ctx: &Ctx, shelf_id: &str, query: &str) -> Vec<SourcePassage> {
    let files = shelf_files(ctx, shelf_id);
    let tokens = ctx.search.query_tokens(query);
    retrieve(
        ctx,
        Retrieval {
            queries: &[query],
            shelf_id,
            files: &files,
            limit: 24,
            focus: &[],
            overlap_tokens: &tokens,
            caps: gate::GateCaps::default(),
        },
    )
    .await
    .expect("search")
}

async fn gated(corpus: &Corpus, query: &str) -> Vec<SourcePassage> {
    retrieved(&corpus.app.ctx, &corpus.shelf_id, query).await
}

fn apply_gate(hits: Vec<SourcePassage>, tokens: &[String], named: &[String]) -> Vec<SourcePassage> {
    gate::gate_passages(hits, tokens, named, gate::GateCaps::default(), false)
}

#[tokio::test(flavor = "multi_thread")]
async fn termination_question_finds_the_termination_section() {
    let corpus = corpus().await;
    let results = gated(corpus, "When can Northwind terminate our agreement?").await;
    assert!(!results.is_empty(), "gate must pass relevant passages");
    let top = &results[0];
    assert!(
        top.body.contains("terminate") || top.section.as_deref() == Some("Termination"),
        "top hit should be the termination clause, got section {:?}",
        top.section
    );
    assert_eq!(results[0].sid, "S1");
}

#[tokio::test(flavor = "multi_thread")]
async fn exact_invoice_number_ranks_first() {
    let corpus = corpus().await;
    let results = gated(corpus, "INV-2026-0042").await;
    assert!(!results.is_empty());
    assert!(
        results[0].title.contains("INV-2026-0042") || results[0].body.contains("INV-2026-0042"),
        "exact identifiers must stay searchable exactly"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn iban_is_searchable_as_one_token() {
    let corpus = corpus().await;
    let results = gated(corpus, "ES7620770024003102575766").await;
    assert!(!results.is_empty());
    assert!(results[0].body.contains("ES7620770024003102575766"));
}

#[tokio::test(flavor = "multi_thread")]
async fn typos_still_match_via_fuzzy() {
    let corpus = corpus().await;
    // "terminaton" (missing i), "agrement" (missing e)
    let results = gated(corpus, "terminaton of the agrement notice period").await;
    assert!(
        !results.is_empty(),
        "reasonable typos should still reach the contract"
    );
    assert!(
        results.iter().any(|r| r.title.contains("Northwind")),
        "expected the Northwind agreement among results"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn catalan_stemming_matches_inflections() {
    let corpus = corpus().await;
    // Query uses "dies" (plural) and "vacances"; document says "23 dies laborables de vacances".
    let results = gated(corpus, "Quants dies de vacances tenim per any?").await;
    assert!(
        !results.is_empty(),
        "Catalan question should hit the policy"
    );
    assert!(
        results[0].title.to_lowercase().contains("vacances")
            || results[0].body.contains("vint-i-tres"),
        "vacation policy should rank first, got {:?}",
        results[0].title
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn spanish_stemming_matches_inflections() {
    let app = test_app();
    let shelf_id = make_shelf(&app, "HR-ES");
    ingest_file(&app, &shelf_id, &fixture_policies_es_md(app.dir.path())).await;
    let tokens = app.ctx.search.query_tokens("días de vacaciones por año");
    let hits = app
        .ctx
        .search
        .search_passages("días de vacaciones por año", &shelf_id, 24)
        .expect("search");
    let results = apply_gate(hits, &tokens, &[]);
    assert!(
        !results.is_empty(),
        "Spanish vacation policy should be found"
    );
    assert!(
        results[0].title.to_lowercase().contains("vacaciones")
            || results[0].body.contains("veintitrés"),
        "got {:?}",
        results[0].title
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn saved_web_page_answers_from_its_main_text() {
    let app = test_app();
    let shelf_id = make_shelf(&app, "Web");
    ingest_file(&app, &shelf_id, &fixture_saved_page(app.dir.path())).await;
    ingest_file(&app, &shelf_id, &fixture_policies_es_md(app.dir.path())).await;

    let query = "¿Cuántos libros puedo llevarme en préstamo?";
    let tokens = app.ctx.search.query_tokens(query);
    let hits = app
        .ctx
        .search
        .search_passages(query, &shelf_id, 24)
        .expect("search");
    let results = apply_gate(hits, &tokens, &[]);
    assert!(!results.is_empty(), "the library page should be found");
    assert_eq!(results[0].title, "Horario de la biblioteca municipal");
    assert!(
        results[0].body.contains("seis libros"),
        "got {:?}",
        results[0].body
    );

    // Page furniture is not searchable.
    let query = "galletas de seguimiento para personalizar anuncios";
    let tokens = app.ctx.search.query_tokens(query);
    let hits = app
        .ctx
        .search
        .search_passages(query, &shelf_id, 24)
        .expect("search");
    assert!(
        apply_gate(hits, &tokens, &[]).is_empty(),
        "cookie banner text must not be indexed"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn remove_document_is_idempotent() {
    let app = test_app();
    app.ctx
        .search
        .remove_document("missing-doc")
        .expect("first remove");
    app.ctx
        .search
        .remove_document("missing-doc")
        .expect("second remove");
}

#[tokio::test(flavor = "multi_thread")]
async fn unrelated_queries_are_gated_out() {
    let corpus = corpus().await;
    let results = gated(corpus, "quantum entanglement in photosynthesis experiments").await;
    assert!(
        results.is_empty(),
        "nothing in the corpus is relevant; the gate must return empty, got {:?}",
        results.iter().map(|r| r.title.clone()).collect::<Vec<_>>()
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn shelf_scoping_is_strict() {
    let app = test_app();
    let finance = make_shelf(&app, "Finance");
    let contracts = make_shelf(&app, "Contracts");
    ingest_file(&app, &contracts, &fixture_contract_md(app.dir.path())).await;

    // Searching the Finance shelf must not surface Contracts documents.
    let hits = app
        .ctx
        .search
        .search_passages("termination notice Northwind", &finance, 24)
        .expect("search");
    assert!(hits.is_empty(), "shelf scoping must be strict");
}

#[tokio::test(flavor = "multi_thread")]
async fn conversation_memory_is_searchable_and_skips_prompt_turns() {
    let app = test_app();
    let now = jiff::Timestamp::now();
    app.ctx
        .search
        .index_message(
            "t_old",
            "m_1",
            "user",
            "We agreed the office move budget is 18000 EUR",
            Some("en"),
            now,
        )
        .unwrap();
    app.ctx
        .search
        .index_message(
            "t_current",
            "m_2",
            "user",
            "The office move budget question again",
            Some("en"),
            now,
        )
        .unwrap();

    let skip = vec!["m_2".to_string()];
    let hits = app
        .ctx
        .search
        .search_messages("office move budget", None, None, &skip, 8)
        .unwrap();
    assert!(!hits.is_empty());
    assert!(
        hits.iter().all(|h| h.message_id != "m_2"),
        "turns already in the prompt must be skipped"
    );
    assert!(hits.iter().any(|h| h.thread_id == "t_old"));
}

#[tokio::test(flavor = "multi_thread")]
async fn budget_fitting_respects_the_measured_budget() {
    let corpus = corpus().await;
    let tokens = corpus
        .app
        .ctx
        .search
        .query_tokens("Northwind agreement payment termination");
    let hits = corpus
        .app
        .ctx
        .search
        .search_passages(
            "Northwind agreement payment termination",
            &corpus.shelf_id,
            24,
        )
        .unwrap();
    let passages = apply_gate(hits, &tokens, &[]);
    let fitted = gate::take_passages(passages, 1200);
    let total: usize = fitted.iter().map(|p| p.body.chars().count()).sum();
    assert!(
        total <= 1400,
        "budget fitting must bound context, got {total}"
    );
    assert!(
        !fitted.is_empty(),
        "at least one (truncated) passage survives"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn naming_a_file_retrieves_that_document() {
    let app = test_app();
    let shelf_id = make_shelf(&app, "Deal");
    ingest_file(&app, &shelf_id, &fixture_contract_md(app.dir.path())).await;
    let services = app
        .dir
        .path()
        .join("NORTHWIND - Services agreement Studio Lead (J.K) (DRAFT).md");
    std::fs::write(
        &services,
        r#"# SERVICES AGREEMENT FOR STUDIO LEAD

## Parties

The studio and the lead agree the recitals of this commercial relationship.

## Termination

If the lead leaves before the two-year stay period, the studio agreement applies.
"#,
    )
    .unwrap();
    let meta = ingest_file(&app, &shelf_id, &services).await;
    let query =
        "Check the important info from NORTHWIND - Services agreement Studio Lead (J.K) (DRAFT).md";
    let named = app
        .ctx
        .search
        .named_document_ids(query, &shelf_files(&app.ctx, &shelf_id));
    assert!(
        named.contains(&meta.id),
        "expected the named file, got {named:?}"
    );
    let results = retrieved(&app.ctx, &shelf_id, query).await;
    assert!(
        results.iter().any(|r| r.document_id == meta.id),
        "expected the named services file among gated hits"
    );
    assert!(
        results.iter().any(|r| r.body.contains("two-year stay")
            || r.body.contains("studio agreement")
            || r.body.contains("Studio Lead")),
        "expected services-agreement content"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_search_server_that_cannot_start_leaves_search_by_words() {
    let app = test_app();
    let shelf_id = make_shelf(&app, "Contracts");
    ingest_file(&app, &shelf_id, &fixture_contract_md(app.dir.path())).await;
    let query = "When can Northwind terminate our agreement?";
    let words = retrieved(&app.ctx, &shelf_id, query).await;
    assert!(!words.is_empty());

    // Installed, but Chat's engine never started, so no search server can.
    std::fs::create_dir_all(app.ctx.models_dir()).unwrap();
    for model in &rebost::semantic::MODELS {
        std::fs::write(app.ctx.models_dir().join(model.file), b"").unwrap();
    }
    app.ctx
        .update_settings(|settings| settings.search_models = true)
        .unwrap();
    assert!(rebost::semantic::installed(&app.ctx));
    let fallback = retrieved(&app.ctx, &shelf_id, query).await;
    let bodies = |hits: &[SourcePassage]| hits.iter().map(|h| h.body.clone()).collect::<Vec<_>>();
    assert_eq!(bodies(&fallback), bodies(&words));
}

// Questions that share no words with their answer, or ask in another of the
// 15 UI languages. Each names a phrase only the right passage contains.

/// Policies in five more languages, so answers compete across a mixed Shelf.
const EVAL_DOCS: &[(&str, &str)] = &[
    (
        "IT security guidelines.md",
        "# IT security guidelines\n\n## Devices\n\nCompany notebooks must use full-disk \
         encryption. A missing or stolen device must be reported to the service desk within \
         24 hours so it can be wiped remotely.\n\n## Passwords\n\nUse a password manager and a \
         different passphrase for every system. Two-step sign-in is required for email and \
         payroll.\n",
    ),
    (
        "Remote work policy.md",
        "# Remote work policy\n\n## Eligibility\n\nStaff may work from home up to two days per \
         week after their probation period, with their manager's agreement.\n\n## Equipment\n\n\
         A one-off allowance of 300 EUR covers a chair, a screen and other home-office \
         equipment.\n",
    ),
    (
        "Acta comité de dirección.md",
        "# Acta de la reunión del comité de dirección\n\n## Asistentes\n\nAsisten la directora \
         general, el director financiero y la responsable de operaciones.\n\n## Acuerdos\n\nEl \
         comité acuerda aplazar el lanzamiento del nuevo producto hasta marzo y aprueba un \
         presupuesto de marketing de 40.000 EUR.\n",
    ),
    (
        "Leitfaden Kundenservice.md",
        "# Leitfaden Kundenservice\n\n## Beschwerden\n\nBeschwerden werden innerhalb von zwei \
         Werktagen schriftlich beantwortet. Erstattungen über 500 EUR muss die Teamleitung \
         freigeben.\n\n## Erreichbarkeit\n\nDas Serviceteam ist montags bis freitags von 8 bis \
         18 Uhr telefonisch erreichbar.\n",
    ),
    (
        "Remboursement des frais.md",
        "# Procédure de remboursement des frais\n\n## Déplacements\n\nLes frais de déplacement \
         sont remboursés dans un délai de 30 jours sur présentation des justificatifs. Les \
         kilomètres parcourus avec un véhicule personnel sont indemnisés à 0,30 EUR.\n\n## \
         Repas\n\nLes repas d'affaires sont pris en charge jusqu'à 25 EUR par personne.\n",
    ),
];

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    /// Shares words with the answer: search by words alone must find it.
    Words,
    /// Same language, different words.
    Paraphrase,
    /// Another language than the answer.
    CrossLingual,
}

const KINDS: [Kind; 3] = [Kind::Words, Kind::Paraphrase, Kind::CrossLingual];

/// (question, kind, phrase in the passage that answers it)
const EVAL_CASES: &[(&str, Kind, &str)] = &[
    (
        "When can Northwind terminate our agreement?",
        Kind::Words,
        "ninety (90) days",
    ),
    ("INV-2026-0042 amount due", Kind::Words, "4,850.00"),
    (
        "Quants dies de vacances tenim per any?",
        Kind::Words,
        "vint-i-tres",
    ),
    (
        "password manager two-step sign-in",
        Kind::Words,
        "password manager",
    ),
    (
        "presupuesto de marketing aprobado",
        Kind::Words,
        "40.000 EUR",
    ),
    (
        "How can we end the contract early?",
        Kind::Paraphrase,
        "ninety (90) days",
    ),
    (
        "How long does the secrecy obligation last?",
        Kind::Paraphrase,
        "strictly confidential",
    ),
    (
        "When do bills have to be settled?",
        Kind::Paraphrase,
        "net 30 days",
    ),
    (
        "What should I do if my work computer is lost?",
        Kind::Paraphrase,
        "full-disk",
    ),
    (
        "Is there money for furnishing my workspace?",
        Kind::Paraphrase,
        "300 EUR",
    ),
    (
        "Where would a lawsuit be heard?",
        Kind::Paraphrase,
        "courts of Madrid",
    ),
    (
        "¿Cómo puedo rescindir el contrato con el proveedor?",
        Kind::CrossLingual,
        "ninety (90) days",
    ),
    (
        "Quant temps hem de guardar la informació en secret?",
        Kind::CrossLingual,
        "strictly confidential",
    ),
    (
        "Πότε πρέπει να πληρωθούν τα τιμολόγια;",
        Kind::CrossLingual,
        "net 30 days",
    ),
    (
        "Wie viele Urlaubstage habe ich pro Jahr?",
        Kind::CrossLingual,
        "vint-i-tres",
    ),
    (
        "How many vacation days do employees get each year?",
        Kind::CrossLingual,
        "vint-i-tres",
    ),
    (
        "契約を解除するにはどうすればいいですか？",
        Kind::CrossLingual,
        "ninety (90) days",
    ),
    (
        "How quickly must customer complaints be answered?",
        Kind::CrossLingual,
        "zwei Werktagen",
    ),
    (
        "¿Cuándo se reembolsan los gastos de viaje?",
        Kind::CrossLingual,
        "30 jours",
    ),
    (
        "Quanti giorni a settimana posso lavorare da casa?",
        Kind::CrossLingual,
        "two days per week",
    ),
    (
        "Wanneer wordt de productlancering uitgesteld?",
        Kind::CrossLingual,
        "aplazar el lanzamiento",
    ),
    (
        "Hur många dagars varsel krävs för att säga upp avtalet?",
        Kind::CrossLingual,
        "ninety (90) days",
    ),
    ("Milloin lasku erääntyy?", Kind::CrossLingual, "2026-08-30"),
    (
        "Kolik dní dovolené mám nárok?",
        Kind::CrossLingual,
        "vint-i-tres",
    ),
    (
        "Hvilken domstol har jurisdiksjon?",
        Kind::CrossLingual,
        "courts of Madrid",
    ),
    (
        "Qual é o orçamento aprovado para marketing?",
        Kind::CrossLingual,
        "40.000 EUR",
    ),
    (
        "Hvordan beskytter jeg min adgangskode?",
        Kind::CrossLingual,
        "password manager",
    ),
];

/// Nothing on the Shelf answers these; the prompt must get no excerpts.
const UNRELATED: &[&str] = &[
    "quantum entanglement in photosynthesis experiments",
    "recipe for chocolate chip cookies",
    "¿Quién ganó el mundial de fútbol de 1998?",
    "best hiking trails in Patagonia",
    "Wie funktioniert ein Dieselmotor?",
];

async fn eval_shelf(app: &TestApp) -> String {
    let shelf_id = make_shelf(app, "Eval");
    for fixture in [
        fixture_contract_md(app.dir.path()),
        fixture_invoice_md(app.dir.path()),
        fixture_policies_ca_md(app.dir.path()),
        fixture_payroll_xlsx(app.dir.path()),
        fixture_brief_pdf(app.dir.path()),
    ] {
        ingest_file(app, &shelf_id, &fixture).await;
    }
    for (name, text) in EVAL_DOCS {
        let path = app.dir.path().join(name);
        std::fs::write(&path, text).unwrap();
        ingest_file(app, &shelf_id, &path).await;
    }
    shelf_id
}

struct Scores {
    /// Per kind: (cases, answer among the excerpts, sum of 1/rank).
    kinds: Vec<(Kind, usize, usize, f32)>,
    unrelated_rejected: usize,
    latencies: Vec<Duration>,
}

impl Scores {
    fn recall(&self, kind: Kind) -> f32 {
        let (_, cases, found, _) = self.kinds.iter().find(|row| row.0 == kind).unwrap();
        *found as f32 / *cases as f32
    }

    fn print(&self, label: &str) {
        println!("{label}");
        for (kind, cases, found, reciprocal) in &self.kinds {
            println!(
                "  {kind:?}: recall {found}/{cases} ({:.0}%), MRR {:.2}",
                100.0 * *found as f32 / *cases as f32,
                reciprocal / *cases as f32
            );
        }
        println!(
            "  Unrelated with no excerpts: {}/{}",
            self.unrelated_rejected,
            UNRELATED.len()
        );
        let mut sorted = self.latencies.clone();
        sorted.sort();
        println!(
            "  Retrieval per question: median {} ms, slowest {} ms",
            sorted[sorted.len() / 2].as_millis(),
            sorted[sorted.len() - 1].as_millis()
        );
    }
}

async fn score(ctx: &Ctx, shelf_id: &str) -> Scores {
    let mut kinds: Vec<(Kind, usize, usize, f32)> =
        KINDS.iter().map(|kind| (*kind, 0, 0, 0.0)).collect();
    let mut latencies = Vec::new();
    for (query, kind, phrase) in EVAL_CASES {
        let started = Instant::now();
        let hits = retrieved(ctx, shelf_id, query).await;
        latencies.push(started.elapsed());
        let rank = hits.iter().position(|hit| hit.body.contains(phrase));
        let row = kinds.iter_mut().find(|row| row.0 == *kind).unwrap();
        row.1 += 1;
        if let Some(rank) = rank {
            row.2 += 1;
            row.3 += 1.0 / (rank + 1) as f32;
        }
        println!(
            "  {kind:?} {query} → {}",
            rank.map_or("missed".into(), |r| format!("#{}", r + 1))
        );
    }
    let mut unrelated_rejected = 0;
    for query in UNRELATED {
        let hits = retrieved(ctx, shelf_id, query).await;
        if hits.is_empty() {
            unrelated_rejected += 1;
        } else {
            println!(
                "  unrelated {query} → {:?}",
                hits.iter().map(|h| &h.title).collect::<Vec<_>>()
            );
        }
    }
    Scores {
        kinds,
        unrelated_rejected,
        latencies,
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn words_alone_find_shared_words_and_nothing_unrelated() {
    let app = test_app();
    let shelf_id = eval_shelf(&app).await;
    let scores = score(&app.ctx, &shelf_id).await;
    scores.print("Search by words alone:");
    assert_eq!(scores.recall(Kind::Words), 1.0);
    assert_eq!(scores.unrelated_rejected, UNRELATED.len());
}

/// Needs `REBOST_LLAMA_SERVER` (the pinned build's llama-server) and
/// `REBOST_SEARCH_MODELS` (a folder with both pinned search GGUFs). Run with
/// `--ignored --nocapture` to see recall, MRR and timings.
#[ignore = "needs REBOST_LLAMA_SERVER and REBOST_SEARCH_MODELS"]
#[tokio::test(flavor = "multi_thread")]
async fn search_models_find_paraphrases_and_other_languages() {
    let binary = std::env::var("REBOST_LLAMA_SERVER").expect("REBOST_LLAMA_SERVER");
    let models = std::path::PathBuf::from(
        std::env::var("REBOST_SEARCH_MODELS").expect("REBOST_SEARCH_MODELS"),
    );
    let app = test_app();
    let shelf_id = eval_shelf(&app).await;
    let words = score(&app.ctx, &shelf_id).await;

    std::fs::create_dir_all(app.ctx.models_dir()).unwrap();
    for model in &rebost::semantic::MODELS {
        link_model(
            &models.join(model.file),
            &app.ctx.models_dir().join(model.file),
        );
    }
    app.ctx
        .update_settings(|settings| settings.search_models = true)
        .unwrap();
    app.ctx.semantic.use_engine(std::path::Path::new(&binary));
    assert!(rebost::semantic::installed(&app.ctx));

    // Start the embedder first, so the timing below is embedding alone.
    app.ctx
        .semantic
        .embed_queries(&app.ctx, &["warm up"])
        .await
        .unwrap();
    let passages: u32 = app
        .ctx
        .library
        .read()
        .unwrap()
        .documents(&shelf_id)
        .iter()
        .map(|doc| doc.passage_count)
        .sum();
    let started = Instant::now();
    rebost::semantic::embed_pending(&app.ctx).await.unwrap();
    let embedding = started.elapsed();

    retrieved(&app.ctx, &shelf_id, "warm up the reranker").await;
    let mut vectors_only = Vec::new();
    for (query, _, _) in EVAL_CASES {
        let started = Instant::now();
        let vector = app
            .ctx
            .semantic
            .embed_queries(&app.ctx, &[query])
            .await
            .unwrap();
        app.ctx
            .search
            .vector_hits(&shelf_id, &vector[0], 24)
            .unwrap();
        vectors_only.push(started.elapsed());
    }
    let meaning = score(&app.ctx, &shelf_id).await;
    app.ctx.semantic.stop(&app.ctx).await;

    words.print("Search by words alone:");
    meaning.print("With the search models:");
    vectors_only.sort();
    println!(
        "Embedding {passages} passages: {} ms ({} ms per 100). Question vector and nearest \
         passages without the reranker: median {} ms",
        embedding.as_millis(),
        embedding.as_millis() * 100 / u128::from(passages.max(1)),
        vectors_only[vectors_only.len() / 2].as_millis()
    );
    assert_eq!(meaning.recall(Kind::Words), 1.0);
    assert!(meaning.recall(Kind::Paraphrase) > words.recall(Kind::Paraphrase));
    assert!(meaning.recall(Kind::CrossLingual) > words.recall(Kind::CrossLingual));
    assert_eq!(meaning.unrelated_rejected, UNRELATED.len());
}
