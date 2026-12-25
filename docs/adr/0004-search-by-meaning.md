# ADR 0004: Search by meaning with local embeddings and a reranker

- Status: accepted
- Date: 2026-12

Word search with stems (ADR 0003) misses a question that shares no words with its answer: "Can I work from home on Fridays?" against a policy that says "telework", or a question in Catalan about a German guideline. ADR 0003 chose stemming instead of an embedding model. This ADR adds one, as an option, beside the word search rather than instead of it.

**Models.** Settings → Answers → Search by meaning downloads two pinned files (commit, size and SHA-256 in `semantic/mod.rs`) into the models folder, about 1 GB together: EmbeddingGemma 300M in ggml-org's quantization-aware Q8_0 conversion (768 dimensions, trained on over 100 languages, Gemma Terms of Use) and Qwen3 Reranker 0.6B Q8_0 (Apache-2.0). Both are small enough to run next to the chat AI, multilingual, and supported by the llama.cpp build Rebost already pins. Chat never needs them.

**Engine.** Each model runs in its own `llama-server` from the build Chat runs on (ADR 0001), on loopback with a per-launch API key, through the same spawn, readiness and pid-file code as Chat's engine. A server starts on first use and stops after five idle minutes. No second inference library is linked into Rebost: whisper.cpp already carries one copy of ggml, and a second would need to match it.

**Index.** After ingest publishes a file, a background pass embeds its passages with EmbeddingGemma's document prompt and writes one file per document under `search/tantivy/vectors/<shelf>/`: int8 vectors with a scale each (780 bytes per passage), keyed by a hash of section, page and text, with a header naming the format and the document's content hash. The same pass fills existing Shelves after install, and embeds a file again when its content or the format changes. Vectors are deleted with their document or Shelf and wiped with the index on a schema bump, so they never outlive the passages they point to. A Shelf's vectors load into memory on its first search and unload when the embedder stops; nearest passages are found by brute force, which takes milliseconds at Shelf sizes and needs no vector database.

**Query.** Each query (the question and, for Light and Deep, its related searches) also fetches its nearest passages. Word and vector lists are fused with reciprocal rank fusion (k = 60). The reranker scores the top 20 against the question, and a passage stays when its score is at least 0.01 or when it clears the word checks of the gate, best score first. Word matches past those 20 follow, so the answer never has less to go on than with words alone. The per-file caps and the prompt budget apply as before. Questions unrelated to a Shelf score under 0.001 on every passage, so the gate still lets Chat say the Shelf does not answer.

**Fallback.** Without both files, or when a search server fails to start or answer, retrieval is the word search unchanged.

Consequences: an optional 1 GB download; while both search servers run, about 1.7 GB more memory (embedder 0.5 GB, reranker 1.25 GB); a Shelf question waits for one query embedding and one rerank; background embedding competes with Chat for the GPU while a large Shelf fills in. Replacing the embedder, its prompts or the passage cutting means bumping `FORMAT` in `search/vectors.rs`, which embeds every file again.

`src-tauri/tests/retrieval_eval.rs` asks 27 questions of a ten-file Shelf in five languages: 5 share words with the answer, 6 paraphrase it, and 16 ask in another language than the answer's, covering the 15 UI languages. Five more questions have no answer on the Shelf. On an Apple M5 Max:

| | Shared words | Paraphrase | Other language | No answer, no excerpts |
| --- | --- | --- | --- | --- |
| Words alone | 5/5, MRR 1.00 | 0/6, MRR 0.00 | 1/16, MRR 0.06 | 5/5 |
| With the search models | 5/5, MRR 1.00 | 5/6, MRR 0.83 | 15/16, MRR 0.86 | 5/5 |

Retrieval in the test's debug build took a median of 45 ms per question by words alone and 1.0 s with the search models (slowest 1.7 s): embedding the question and finding its nearest passages takes about 20 ms, and reranking 20 passages of 1,000 characters about 2 s. Embedding runs at about 4 s per 100 passages of 1,200 characters. These timings were taken while other builds kept the machine busy, so they are an upper bound for that machine. CPU-only machines were not measured.
