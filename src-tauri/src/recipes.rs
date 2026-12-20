//! Recipes: a library of saved prompts.
//!
//! A Recipe is a name plus a prompt. Clicking one starts a new conversation
//! with the composer pre-filled; the user completes the «placeholders»,
//! picks a Shelf if the ask needs those files, and sends. Retrieval, the
//! gate, and citations are ordinary Chat.
//!
//! A new library starts with the defaults, and packs add the shipped Recipes
//! for one line of work. Restore and packs only add what is missing; any
//! shipped Recipe can be reset on its own. Custom Recipes and edits persist
//! in `recipes.json`.

use anyhow::{anyhow, Result};
use serde::{Deserialize, Serialize};

use crate::paths::Paths;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Recipe {
    pub id: String,
    pub name: String,
    pub prompt: String,
    /// Shipped with Rebost (still deletable; restorable in one click).
    #[serde(default)]
    pub builtin: bool,
    /// This Recipe is meant to run with a Shelf. Missing on older files.
    #[serde(default)]
    pub needs_shelf: bool,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct RecipesFile {
    #[serde(default)]
    version: u8,
    recipes: Vec<Recipe>,
}

/// Every Recipe Rebost ships: id and whether the prompt is meant for a Shelf.
/// The name and prompt are `defaults.recipes.<id>` in the catalogs.
pub(crate) const SHIPPED: &[(&str, bool)] = &[
    ("reply-to-client", false),
    ("one-page-brief", true),
    ("compare-documents", true),
    ("document-key-terms", true),
    ("minutes-actions", false),
    ("translate", false),
    ("policy-qa", true),
    ("campaign-ideas", false),
    ("tidy-shelf", true),
    ("contract-checklist", true),
    ("timeline", true),
    ("clause-finder", true),
    ("deadlines", true),
    ("missing-documents", true),
    ("explain-letter", true),
    ("owners-meeting-minutes", false),
    ("open-repairs", true),
    ("session-note", false),
    ("explain-to-patient", true),
    ("patient-history", true),
    ("collective-agreement", true),
    ("staff-note", true),
    ("onboarding-plan", true),
    ("whos-who", true),
    ("claim-check", true),
    ("resident-reply", true),
    ("family-note", true),
    ("case-summary", true),
    ("control-evidence", true),
    ("policy-register", true),
    ("policy-gaps", true),
    ("announcement", true),
    ("faq", true),
];

/// The shipped Recipes a new library starts with.
const DEFAULTS: &[&str] = &[
    "reply-to-client",
    "one-page-brief",
    "compare-documents",
    "document-key-terms",
    "minutes-actions",
    "translate",
    "policy-qa",
    "tidy-shelf",
];

/// Shipped Recipes for one line of work. A Recipe can be in several packs.
/// The name and description are `recipes.packs.<id>` in the catalogs.
#[derive(Debug, Serialize)]
pub struct Pack {
    pub id: &'static str,
    pub recipes: &'static [&'static str],
}

pub const PACKS: &[Pack] = &[
    Pack {
        id: "law",
        recipes: &["contract-checklist", "timeline", "clause-finder"],
    },
    Pack {
        id: "advisory",
        recipes: &["deadlines", "missing-documents", "explain-letter"],
    },
    Pack {
        id: "property",
        recipes: &["owners-meeting-minutes", "open-repairs", "deadlines"],
    },
    Pack {
        id: "health",
        recipes: &["session-note", "explain-to-patient", "patient-history"],
    },
    Pack {
        id: "hr",
        recipes: &["collective-agreement", "staff-note", "onboarding-plan"],
    },
    Pack {
        id: "research",
        recipes: &["whos-who", "claim-check", "timeline"],
    },
    Pack {
        id: "public",
        recipes: &["resident-reply", "family-note", "case-summary"],
    },
    Pack {
        id: "compliance",
        recipes: &["control-evidence", "policy-register", "policy-gaps"],
    },
    Pack {
        id: "communication",
        recipes: &["campaign-ideas", "announcement", "faq"],
    },
];

/// The shipped Recipe `id`, worded in `locale`.
fn shipped(id: &str, locale: &str) -> Option<Recipe> {
    let &(id, needs_shelf) = SHIPPED.iter().find(|(shipped, _)| *shipped == id)?;
    let name_key = format!("defaults.recipes.{id}.name");
    let prompt_key = format!("defaults.recipes.{id}.prompt");
    Some(Recipe {
        id: id.to_string(),
        name: rust_i18n::t!(&name_key, locale = locale).to_string(),
        prompt: rust_i18n::t!(&prompt_key, locale = locale).to_string(),
        builtin: true,
        needs_shelf,
    })
}

fn migrate(recipes: &mut [Recipe]) {
    let originals: Vec<_> = rust_i18n::available_locales!()
        .iter()
        .flat_map(|locale| {
            SHIPPED
                .iter()
                .filter_map(move |(id, _)| shipped(id, locale))
        })
        .collect();
    for recipe in recipes.iter_mut().filter(|r| r.builtin) {
        if recipe.id == "contract-key-terms" {
            recipe.id = "document-key-terms".into();
        }
        if let Some(original) = originals
            .iter()
            .find(|r| r.id == recipe.id && r.prompt.replace("«@ ", "«") == recipe.prompt)
        {
            recipe.prompt.clone_from(&original.prompt);
            recipe.needs_shelf = original.needs_shelf;
        }
    }
}

fn write(paths: &Paths, recipes: &[Recipe]) -> Result<()> {
    let file = RecipesFile {
        version: 1,
        recipes: recipes.to_vec(),
    };
    crate::paths::write_json(&paths.recipes_path(), &file)
}

/// All recipes; seeds the defaults on first use. Edits stay until Restore.
pub fn list(paths: &Paths) -> Vec<Recipe> {
    let transaction = crate::paths::metadata_lock(&paths.recipes_path());
    let _write = crate::core::mutex_lock(&transaction);
    list_unlocked(paths)
}

fn list_unlocked(paths: &Paths) -> Vec<Recipe> {
    match crate::paths::read_json::<RecipesFile>(&paths.recipes_path()) {
        Some(mut file) => {
            if file.version == 0 {
                migrate(&mut file.recipes);
                if let Err(error) = write(paths, &file.recipes) {
                    log::error!("saving recipes: {error:#}");
                }
            }
            file.recipes
        }
        None => {
            let locale = rust_i18n::locale();
            let defaults: Vec<_> = DEFAULTS
                .iter()
                .filter_map(|id| shipped(id, &locale))
                .collect();
            if let Err(error) = write(paths, &defaults) {
                log::error!("saving default recipes: {error:#}");
            }
            defaults
        }
    }
}

fn validated_recipe_fields(name: &str, prompt: &str) -> Result<(String, String)> {
    let name = name.trim();
    let prompt = prompt.trim();
    if name.is_empty() {
        return Err(anyhow!("errors.recipeNeedsName"));
    }
    if prompt.is_empty() {
        return Err(anyhow!("errors.recipeNeedsPrompt"));
    }
    if prompt.chars().count() > crate::limits::PROMPT_MAX_CHARS {
        return Err(anyhow!("errors.recipeTooLong"));
    }
    Ok((name.to_string(), prompt.to_string()))
}

pub fn create(paths: &Paths, name: &str, prompt: &str, needs_shelf: bool) -> Result<Recipe> {
    let transaction = crate::paths::metadata_lock(&paths.recipes_path());
    let _write = crate::core::mutex_lock(&transaction);
    let (name, prompt) = validated_recipe_fields(name, prompt)?;
    let mut recipes = list_unlocked(paths);
    let recipe = Recipe {
        id: format!("r_{}", uuid::Uuid::new_v4().simple()),
        name,
        prompt,
        builtin: false,
        needs_shelf,
    };
    recipes.push(recipe.clone());
    write(paths, &recipes)?;
    Ok(recipe)
}

pub fn update(
    paths: &Paths,
    id: &str,
    name: &str,
    prompt: &str,
    needs_shelf: bool,
) -> Result<Recipe> {
    let transaction = crate::paths::metadata_lock(&paths.recipes_path());
    let _write = crate::core::mutex_lock(&transaction);
    let (name, prompt) = validated_recipe_fields(name, prompt)?;
    let mut recipes = list_unlocked(paths);
    let recipe = recipes
        .iter_mut()
        .find(|r| r.id == id)
        .ok_or_else(|| anyhow!("Recipe not found"))?;
    recipe.name = name;
    recipe.prompt = prompt;
    recipe.needs_shelf = needs_shelf;
    let saved = recipe.clone();
    write(paths, &recipes)?;
    Ok(saved)
}

pub fn delete(paths: &Paths, id: &str) -> Result<()> {
    let transaction = crate::paths::metadata_lock(&paths.recipes_path());
    let _write = crate::core::mutex_lock(&transaction);
    let mut recipes = list_unlocked(paths);
    let before = recipes.len();
    recipes.retain(|r| r.id != id);
    if recipes.len() == before {
        return Err(anyhow!("Recipe not found"));
    }
    write(paths, &recipes)
}

/// Add missing defaults without changing existing Recipes.
pub fn restore_defaults(paths: &Paths) -> Result<Vec<Recipe>> {
    add_shipped(paths, DEFAULTS, &rust_i18n::locale())
}

/// Add the pack's missing Recipes without changing existing ones.
pub fn add_pack(paths: &Paths, pack: &str) -> Result<Vec<Recipe>> {
    let pack = PACKS
        .iter()
        .find(|candidate| candidate.id == pack)
        .ok_or_else(|| anyhow!("Recipe pack not found"))?;
    add_shipped(paths, pack.recipes, &rust_i18n::locale())
}

/// Add the shipped Recipes in `ids` that the library lacks, worded in
/// `locale`. Recipes already there stay as they are, edited or not.
fn add_shipped(paths: &Paths, ids: &[&str], locale: &str) -> Result<Vec<Recipe>> {
    let transaction = crate::paths::metadata_lock(&paths.recipes_path());
    let _write = crate::core::mutex_lock(&transaction);
    let mut recipes = list_unlocked(paths);
    let missing: Vec<_> = ids
        .iter()
        .filter(|id| !recipes.iter().any(|recipe| recipe.id == **id))
        .filter_map(|id| shipped(id, locale))
        .collect();
    recipes.extend(missing);
    write(paths, &recipes)?;
    Ok(recipes)
}

/// Reset one shipped Recipe, leaving the rest of the collection intact.
pub fn reset_default(paths: &Paths, id: &str) -> Result<Recipe> {
    let transaction = crate::paths::metadata_lock(&paths.recipes_path());
    let _write = crate::core::mutex_lock(&transaction);
    let default = shipped(id, &rust_i18n::locale()).ok_or_else(|| anyhow!("Recipe not found"))?;
    let mut recipes = list_unlocked(paths);
    let recipe = recipes
        .iter_mut()
        .find(|recipe| recipe.id == id)
        .ok_or_else(|| anyhow!("Recipe not found"))?;
    *recipe = default.clone();
    write(paths, &recipes)?;
    Ok(default)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paths() -> (tempfile::TempDir, Paths) {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::new(dir.path());
        paths.ensure().unwrap();
        (dir, paths)
    }

    #[test]
    fn first_use_seeds_the_defaults() {
        let (_dir, paths) = paths();
        let recipes = list(&paths);
        assert_eq!(recipes.len(), DEFAULTS.len());
        assert!(recipes.iter().all(|r| r.builtin));
        assert!(recipes.iter().any(|r| r.name == "Reply to a client"));
        assert!(recipes.iter().any(|r| r.id == "document-key-terms"));
        assert!(!recipes.iter().any(|r| r.id == "campaign-ideas"));
        assert!(recipes
            .iter()
            .find(|r| r.id == "one-page-brief")
            .is_some_and(|r| r.needs_shelf));
        // Persisted.
        assert!(paths.recipes_path().exists());
    }

    #[test]
    fn create_delete_and_restore() {
        let (_dir, paths) = paths();
        let mine = create(
            &paths,
            "Weekly update",
            "Write our weekly team update: «notes»",
            true,
        )
        .unwrap();
        assert!(!mine.builtin);
        assert!(
            list(&paths)
                .iter()
                .find(|r| r.id == mine.id)
                .unwrap()
                .needs_shelf
        );
        assert_eq!(list(&paths).len(), DEFAULTS.len() + 1);

        // Defaults are deletable too.
        delete(&paths, "translate").unwrap();
        delete(&paths, &mine.id).unwrap();
        let after = list(&paths);
        assert_eq!(after.len(), DEFAULTS.len() - 1);
        assert!(!after.iter().any(|r| r.id == "translate"));

        // Restore adds the missing default.
        let restored = restore_defaults(&paths).unwrap();
        assert_eq!(restored.len(), DEFAULTS.len());
        assert!(restored.iter().any(|r| r.id == "translate"));
        assert!(!restored.iter().any(|r| r.id == mine.id));
        assert!(restored.iter().all(|r| r.builtin));
    }

    #[test]
    fn bulk_restore_preserves_edits_and_custom_recipes() {
        let (_dir, paths) = paths();
        let _ = list(&paths);
        let updated = update(
            &paths,
            "translate",
            "Translate for me",
            "Put this into «language».\n\n«paste the text here»",
            false,
        )
        .unwrap();
        assert_eq!(updated.name, "Translate for me");
        assert!(updated.builtin);
        assert_eq!(
            list(&paths)
                .iter()
                .find(|r| r.id == "translate")
                .unwrap()
                .name,
            "Translate for me"
        );

        let mine = create(&paths, "Custom brief", "My prompt", false).unwrap();
        delete(&paths, "one-page-brief").unwrap();
        let restored = restore_defaults(&paths).unwrap();
        assert_eq!(restored.len(), DEFAULTS.len() + 1);
        assert_eq!(
            restored.iter().find(|r| r.id == "translate").unwrap().name,
            "Translate for me"
        );
        assert_eq!(
            restored.iter().find(|r| r.id == mine.id).unwrap().prompt,
            "My prompt"
        );
        assert!(restored.iter().any(|r| r.id == "one-page-brief"));
        assert_eq!(restore_defaults(&paths).unwrap().len(), restored.len());

        let reset = reset_default(&paths, "translate").unwrap();
        assert_eq!(reset.name, "Translate this");
        assert_eq!(
            list(&paths)
                .iter()
                .find(|r| r.id == mine.id)
                .unwrap()
                .prompt,
            "My prompt"
        );
        assert!(reset_default(&paths, &mine.id).is_err());
        assert_eq!(list(&paths).len(), DEFAULTS.len() + 1);
    }

    #[test]
    fn packs_add_only_their_missing_recipes() {
        let (_dir, paths) = paths();
        let research = add_pack(&paths, "research").unwrap();
        assert_eq!(research.len(), DEFAULTS.len() + 3);
        let timeline = research.iter().find(|r| r.id == "timeline").unwrap();
        assert_eq!(timeline.name, "Timeline");
        assert!(timeline.builtin && timeline.needs_shelf);
        update(&paths, "timeline", "Case chronology", "My prompt", true).unwrap();

        // Law shares the timeline: only its other two Recipes are added,
        // in the language they are added in.
        let law = PACKS.iter().find(|pack| pack.id == "law").unwrap();
        let both = add_shipped(&paths, law.recipes, "es").unwrap();
        assert_eq!(both.len(), research.len() + 2);
        let timeline = both.iter().find(|r| r.id == "timeline").unwrap();
        assert_eq!(timeline.name, "Case chronology");
        let checklist = both.iter().find(|r| r.id == "contract-checklist").unwrap();
        assert_eq!(
            checklist.name,
            shipped("contract-checklist", "es").unwrap().name
        );
        assert_ne!(
            checklist.name,
            shipped("contract-checklist", "en").unwrap().name
        );

        assert_eq!(add_pack(&paths, "law").unwrap().len(), both.len());
        assert!(add_pack(&paths, "astrology").is_err());
    }

    #[test]
    fn pack_recipes_reset_like_defaults() {
        let (_dir, paths) = paths();
        add_pack(&paths, "communication").unwrap();
        for id in ["faq", "campaign-ideas"] {
            update(&paths, id, "Mine", "My prompt", false).unwrap();
            let reset = reset_default(&paths, id).unwrap();
            assert_eq!(reset.prompt, shipped(id, "en").unwrap().prompt);
            assert_eq!(
                list(&paths).iter().find(|r| r.id == id).unwrap().name,
                reset.name
            );
        }
        // The campaign ideas left the defaults: Restore keeps a copy and no
        // longer brings one back.
        assert!(restore_defaults(&paths)
            .unwrap()
            .iter()
            .any(|r| r.id == "campaign-ideas"));
        delete(&paths, "campaign-ideas").unwrap();
        assert!(!restore_defaults(&paths)
            .unwrap()
            .iter()
            .any(|r| r.id == "campaign-ideas"));
    }

    #[test]
    fn defaults_and_packs_list_each_shipped_recipe() {
        use std::collections::HashSet;
        let shipped: HashSet<&str> = SHIPPED.iter().map(|(id, _)| *id).collect();
        assert_eq!(shipped.len(), SHIPPED.len());
        let listed: HashSet<&str> = DEFAULTS
            .iter()
            .chain(PACKS.iter().flat_map(|pack| pack.recipes))
            .copied()
            .collect();
        assert_eq!(listed, shipped);
        let packs: HashSet<&str> = PACKS.iter().map(|pack| pack.id).collect();
        assert_eq!(packs.len(), PACKS.len());
    }

    /// The «fields» of a prompt, or None when a « or » has no partner.
    fn fields(prompt: &str) -> Option<Vec<&str>> {
        let mut pieces = prompt.split('«');
        if pieces.next()?.contains('»') {
            return None;
        }
        pieces
            .map(|piece| match piece.split_once('»') {
                Some((field, rest)) if !rest.contains('»') => Some(field),
                _ => None,
            })
            .collect()
    }

    /// Reads the catalog files themselves: rust-i18n would fill a missing
    /// string from English.
    #[test]
    fn every_catalog_words_each_shipped_recipe_and_pack() {
        for locale in rust_i18n::available_locales!() {
            let path = format!("{}/../locales/{locale}.json", env!("CARGO_MANIFEST_DIR"));
            let catalog: serde_json::Value =
                serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
            let text = |pointer: String| {
                let text = catalog.pointer(&pointer).and_then(|text| text.as_str());
                assert!(
                    text.is_some_and(|text| !text.trim().is_empty()),
                    "{locale}: {pointer}"
                );
                text.unwrap_or_default()
            };
            for (id, needs_shelf) in SHIPPED {
                text(format!("/defaults/recipes/{id}/name"));
                let prompt = text(format!("/defaults/recipes/{id}/prompt"));
                let fields = fields(prompt).unwrap_or_else(|| panic!("{locale} {id}: {prompt}"));
                assert!(
                    *needs_shelf || !fields.iter().any(|field| field.starts_with('@')),
                    "{locale} {id} has a file field but no Shelf"
                );
            }
            for pack in PACKS {
                text(format!("/recipes/packs/{}/name", pack.id));
                text(format!("/recipes/packs/{}/description", pack.id));
            }
        }
    }

    #[test]
    fn shipped_copy_follows_locale() {
        let name = |locale| shipped("translate", locale).unwrap().name;
        assert_eq!(name("en"), "Translate this");
        assert_ne!(name("ca"), "Translate this");
        assert_ne!(name("es"), "Translate this");
        assert!(shipped("one-page-brief", "ca").unwrap().needs_shelf);
    }

    #[test]
    fn create_validates_input() {
        let (_dir, paths) = paths();
        assert!(create(&paths, "", "prompt", false).is_err());
        assert!(create(&paths, "name", "  ", false).is_err());
        let too_long = "a".repeat(crate::limits::PROMPT_MAX_CHARS + 1);
        assert!(create(&paths, "Long", &too_long, false).is_err());
        let fits = "a".repeat(crate::limits::PROMPT_MAX_CHARS);
        assert!(create(&paths, "Fits", &fits, false).is_ok());
    }

    #[test]
    fn migration_upgrades_only_recognizable_templates_once() {
        let (_dir, paths) = paths();
        let _ = list(&paths);
        let mut recipes = list(&paths);
        if let Some(recipe) = recipes.iter_mut().find(|r| r.id == "document-key-terms") {
            recipe.id = "contract-key-terms".into();
        }
        let edited = "Mi resumen con «un campo personalizado»";
        recipes
            .iter_mut()
            .find(|r| r.id == "one-page-brief")
            .unwrap()
            .prompt = edited.into();
        let es = shipped("compare-documents", "es").unwrap();
        let old = recipes.iter_mut().find(|r| r.id == es.id).unwrap();
        old.prompt = es.prompt.replace("«@ ", "«");
        old.needs_shelf = false;
        old.name = "Mis ofertas".into();
        crate::paths::write_json(
            &paths.recipes_path(),
            &serde_json::json!({"recipes": recipes}),
        )
        .unwrap();
        let loaded = list(&paths);
        let migrated = loaded.iter().find(|r| r.id == es.id).unwrap();
        assert_eq!(migrated.prompt, es.prompt);
        assert!(migrated.needs_shelf);
        assert_eq!(migrated.name, "Mis ofertas");
        assert_eq!(
            loaded
                .iter()
                .find(|r| r.id == "one-page-brief")
                .unwrap()
                .prompt,
            edited
        );
        update(&paths, &es.id, "Plain", &es.prompt, false).unwrap();
        assert!(
            !list(&paths)
                .iter()
                .find(|r| r.id == es.id)
                .unwrap()
                .needs_shelf
        );
        assert!(loaded.iter().any(|r| r.id == "document-key-terms"));
        assert!(!loaded.iter().any(|r| r.id == "contract-key-terms"));
    }
}
