//! Built-in function reference and discovery. Keep example expressions and
//! canonical names stable; the messages live in a separate language catalogue.

use std::fmt::Write;

const FUNCTIONS: &str = include_str!("help/functions.en.tsv");
const CATEGORIES: &str = include_str!("help/categories.en.tsv");

struct Category {
    id: &'static str,
    title: &'static str,
    keywords: &'static str,
    summary: &'static str,
    example: &'static str,
}

pub(crate) struct Entry {
    category: &'static str,
    pub(crate) name: &'static str,
    aliases: &'static str,
    signature: &'static str,
    keywords: &'static str,
    description: &'static str,
    example: &'static str,
}

impl Entry {
    fn names(&self) -> impl Iterator<Item = &'static str> {
        std::iter::once(self.name).chain(self.aliases.split(',').filter(|alias| !alias.is_empty()))
    }
}

fn rows(catalogue: &'static str, columns: usize) -> impl Iterator<Item = Vec<&'static str>> {
    catalogue
        .lines()
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(move |line| {
            let fields: Vec<_> = line.split('|').collect();
            assert_eq!(
                fields.len(),
                columns,
                "Invalid help catalogue row: {}",
                line
            );
            fields
        })
}

lazy_static::lazy_static! {
    static ref CATEGORY_LIST: Vec<Category> = rows(CATEGORIES, 5).map(|row| Category {
        id: row[0],
        title: row[1],
        keywords: row[2],
        summary: row[3],
        example: row[4],
    }).collect();
    static ref ENTRIES: Vec<Entry> = rows(FUNCTIONS, 7).map(|row| Entry {
        category: row[0],
        name: row[1],
        aliases: row[2],
        signature: row[3],
        keywords: row[4],
        description: row[5],
        example: row[6],
    }).collect();
}

fn normalized(input: &str) -> String {
    input.trim().to_lowercase()
}

fn words(input: &str) -> impl Iterator<Item = &str> {
    input
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
}

fn display_query(input: &str) -> String {
    input
        .chars()
        .filter_map(|c| {
            if c.is_whitespace() {
                Some(' ')
            } else if c.is_control() {
                None
            } else {
                Some(c)
            }
        })
        .take(100)
        .collect()
}

fn category_match(query: &str) -> Option<&'static Category> {
    CATEGORY_LIST.iter().find(|category| {
        let title = normalized(category.title);
        query == category.id
            || query == title
            || (query.len() >= 4
                && (title
                    .strip_prefix(query)
                    .is_some_and(|tail| tail.starts_with(' '))
                    || title
                        .strip_suffix(query)
                        .is_some_and(|head| head.ends_with(' '))))
    })
}

fn entry_match(query: &str) -> Option<&'static Entry> {
    ENTRIES
        .iter()
        .find(|entry| entry.names().any(|name| normalized(name) == query))
}

fn entry_text(entry: &Entry) -> String {
    let mut result = format!("{}\n{}", entry.signature, entry.description);
    if !entry.aliases.is_empty() {
        let _ = write!(result, "\nAliases: {}", entry.aliases.replace(',', ", "));
    }
    let _ = write!(result, "\nExample: {}", entry.example);
    result
}

fn category_text(category: &Category) -> String {
    let mut result = format!(
        "{}\n{}\nExample: {}",
        category.title, category.summary, category.example
    );
    if category.id == "syntax" {
        let _ = write!(result, "\n\n{}", include_str!("help/syntax.en.txt").trim());
    }
    for entry in ENTRIES.iter().filter(|entry| entry.category == category.id) {
        let _ = write!(result, "\n  {:<39} {}", entry.signature, entry.description);
    }
    result
}

fn overview() -> String {
    let mut result = format!(
        "Kalker help ({} built-in functions)\n\nUse help <function>, help <category>, or help search <keywords>.\nExamples: help zeta, help matrices, help search gaussian elimination.\nUse help all for the function index or help commands for REPL commands.\n\nCategories:",
        ENTRIES.len()
    );
    for category in CATEGORY_LIST.iter() {
        let _ = write!(result, "\n  {:<12} {}", category.id, category.title);
    }
    result
}

fn all_names() -> String {
    let mut result = String::from("Built-in function index");
    for category in CATEGORY_LIST.iter() {
        let names = ENTRIES
            .iter()
            .filter(|entry| entry.category == category.id)
            .map(|entry| entry.name)
            .collect::<Vec<_>>();
        if !names.is_empty() {
            let _ = write!(result, "\n{}: {}", category.title, names.join(", "));
        }
    }
    result
}

/// Search by calculator names, aliases, descriptions, categories and
/// mathematical concepts that may not be present in the function name.
pub(crate) fn search(query: &str) -> Vec<&'static Entry> {
    let input = normalized(query);
    let query_words: Vec<_> = words(&input)
        .filter(|word| !matches!(*word, "the" | "a" | "an" | "to" | "for" | "of" | "how"))
        .take(16)
        .collect();
    if query_words.is_empty() {
        return entry_match(&input).into_iter().collect();
    }

    fn match_score(field: &str, query: &str) -> usize {
        if words(field).any(|word| word == query) {
            2
        } else if query.chars().count() >= 3 && words(field).any(|word| word.starts_with(query)) {
            1
        } else {
            0
        }
    }

    let mut scored: Vec<_> = ENTRIES
        .iter()
        .filter_map(|entry| {
            let names = normalized(&entry.names().collect::<Vec<_>>().join(" "));
            let keywords = normalized(entry.keywords);
            let description = normalized(entry.description);
            let category = CATEGORY_LIST
                .iter()
                .find(|item| item.id == entry.category)?;
            let category_terms = normalized(&format!(
                "{} {} {}",
                category.id, category.title, category.keywords
            ));
            let (matches, score) = query_words.iter().fold((0, 0), |(matches, score), word| {
                let found = (match_score(&names, word) * 12)
                    .max(match_score(&keywords, word) * 7)
                    .max(match_score(&description, word) * 4)
                    .max(match_score(&category_terms, word));
                (matches + usize::from(found > 0), score + found)
            });
            if score == 0 || matches * 2 < query_words.len() {
                return None;
            }
            let exact = usize::from(entry.names().any(|name| normalized(name) == input));
            Some((exact, matches, score, entry))
        })
        .collect();
    scored.sort_by(|a, b| {
        (b.0, b.1, b.2)
            .cmp(&(a.0, a.1, a.2))
            .then_with(|| a.3.name.cmp(b.3.name))
    });
    scored.into_iter().map(|(_, _, _, entry)| entry).collect()
}

/// Return built-in calculator identifiers without category/command topics.
pub fn function_candidates(prefix: &str) -> Vec<&'static str> {
    let prefix = normalized(prefix);
    sorted_candidates(ENTRIES.iter().flat_map(Entry::names), &prefix)
}

/// Candidates for completion after the REPL's help command.
pub fn completion_candidates(prefix: &str) -> Vec<&'static str> {
    let prefix = normalized(prefix);
    let entries = function_candidates(&prefix);
    sorted_candidates(
        entries
            .into_iter()
            .chain(CATEGORY_LIST.iter().map(|category| category.id))
            .chain(
                ["all", "commands", "search", "plot", "plotc"]
                    .iter()
                    .copied(),
            ),
        &prefix,
    )
}

fn sorted_candidates(
    candidates: impl Iterator<Item = &'static str>,
    prefix: &str,
) -> Vec<&'static str> {
    let mut matches: Vec<_> = candidates
        .filter(|name| normalized(name).starts_with(prefix))
        .collect();
    matches.sort_unstable_by_key(|name| normalized(name));
    matches.dedup();
    matches
}

fn edit_distance(input: &[char], candidate: &[char]) -> usize {
    let mut previous: Vec<usize> = (0..=candidate.len()).collect();
    let mut before_previous = previous.clone();
    let mut current = previous.clone();
    for (i, &left) in input.iter().enumerate() {
        current[0] = i + 1;
        for (j, &right) in candidate.iter().enumerate() {
            current[j + 1] = (previous[j + 1] + 1)
                .min(current[j] + 1)
                .min(previous[j] + usize::from(left != right));
            if i > 0 && j > 0 && left == candidate[j - 1] && input[i - 1] == right {
                current[j + 1] = current[j + 1].min(before_previous[j - 1] + 1);
            }
        }
        std::mem::swap(&mut previous, &mut before_previous);
        std::mem::swap(&mut previous, &mut current);
    }
    previous[candidate.len()]
}

fn ranked_typos(
    query: &str,
    candidates: impl IntoIterator<Item = &'static str>,
) -> Vec<&'static str> {
    let input: Vec<_> = query.chars().take(33).collect();
    if !(3..=32).contains(&input.len()) || query.contains(char::is_whitespace) {
        return Vec::new();
    }
    let max_edits = if input.len() < 5 { 1 } else { 2 };
    let mut matches: Vec<_> = candidates
        .into_iter()
        .map(|name| {
            let key: Vec<_> = normalized(name).chars().collect();
            (edit_distance(&input, &key), name)
        })
        .filter(|(distance, _)| *distance <= max_edits)
        .collect();
    matches.sort_unstable();
    matches.into_iter().map(|(_, name)| name).collect()
}

fn typo_suggestions(query: &str) -> Vec<&'static str> {
    ranked_typos(query, completion_candidates(""))
        .into_iter()
        .take(3)
        .collect()
}

/// Return the likely built-in name, never a calculator help category or command.
pub fn suggest(name: &str) -> Option<&'static str> {
    let name = normalized(name);
    if entry_match(&name).is_some() {
        return None;
    }
    ranked_typos(&name, function_candidates(""))
        .iter()
        .find_map(|candidate| entry_match(&normalized(candidate)).map(|entry| entry.name))
}

/// Render one exact topic, the overview, or a ranked help-search result.
#[wasm_bindgen::prelude::wasm_bindgen(js_name = helpText)]
pub fn render(query: &str) -> String {
    let shown = display_query(query);
    let normalized_query = normalized(&shown);
    let (query, forced_search) = normalized_query
        .strip_prefix("search ")
        .map_or((normalized_query.as_str(), false), |rest| {
            (rest.trim(), true)
        });
    let explicit_function = query.ends_with("()");
    let query = query.strip_suffix("()").unwrap_or(query);
    if !forced_search {
        // "matrix" is both a category and a function. With parentheses the
        // user is unambiguously asking for the function's signature.
        if query == "matrix" && !explicit_function {
            if let Some(category) = category_match(query) {
                return category_text(category);
            }
        }
        match query {
            "" => return overview(),
            "all" => return all_names(),
            "commands" => return include_str!("help/commands.en.txt").trim().to_string(),
            "plot" => {
                return "plot(expr, variable, min, max)
Draw a real function in the terminal.
Example: plot(sin(x), x, -pi, pi)"
                    .into()
            }
            "plotc" => {
                return "plotc(expr, parameter, min, max)
Draw a complex-valued path in the terminal.
Example: plotc(exp(i*t), t, 0, 2*pi)"
                    .into()
            }
            "search" => {
                return "Use help search <keywords>, for example help search gaussian elimination."
                    .into()
            }
            _ => {}
        }
        if let Some(entry) = entry_match(query) {
            return entry_text(entry);
        }
        if let Some(category) = category_match(query) {
            return category_text(category);
        }
    }

    let results = search(query);
    if results.is_empty() {
        let suggestions = typo_suggestions(query);
        if suggestions.is_empty() {
            return format!(
                "No help results for \"{}\". Try help or help search <keywords>.",
                shown.trim()
            );
        }
        return format!(
            "No help results for \"{}\". Did you mean {}?",
            shown.trim(),
            suggestions.join(", ")
        );
    }

    let mut result = format!("Help results for \"{}\":", shown.trim());
    for entry in results.iter().take(8) {
        let _ = write!(result, "\n  {:<28} {}", entry.name, entry.description);
    }
    if results.len() > 8 {
        let _ = write!(
            result,
            "\n  … {} more; narrow the search to see them.",
            results.len() - 8
        );
    }
    result.push_str("\nUse help <function> for syntax and a runnable example.");
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    fn evaluate(
        source: &str,
    ) -> Result<Option<crate::calculation_result::CalculationResult>, crate::errors::KalkError>
    {
        crate::parser::eval(
            &mut crate::parser::Context::new(),
            source,
            #[cfg(feature = "rug")]
            80,
        )
    }
    use std::collections::BTreeSet;

    #[test]
    fn exact_aliases_categories_search_and_typos() {
        assert!(render("").contains("Categories:"));
        assert!(render("matrix").contains("linsolve"));
        assert!(render("matrix()").contains("Builds a matrix"));
        assert!(render("matrices").contains("linsolve"));
        assert!(render("number theory").starts_with("Number theory"));
        assert!(render("linear algebra").starts_with("Matrices and linear algebra"));
        assert!(render("Γ").contains("gamma(z)"));
        assert!(render("LAMBERTW()").contains("lambertw(z[,k])"));
        assert!(render("search gaussian elimination").contains("linsolve"));
        assert!(render("search\tgaussian elimination").contains("linsolve"));
        assert_eq!(
            search("squared intermediate matrices")[0].name,
            "rref_steps"
        );
        assert_eq!(search("weighted average")[0].name, "wmean");
        assert!(render("determiant").contains("determinant"));
        assert_eq!(suggest("determiant"), Some("det"));
        assert_eq!(suggest("lantbertw"), Some("lambertw"));
        assert_eq!(suggest("zeta"), None);
        assert!(render("lamsolv").contains("No help results"));
        assert!(render("all").contains("contourint"));
        assert!(completion_candidates("zeta").contains(&"zetazero"));
        assert!(completion_candidates("sta").contains(&"statistics"));
        assert!(!function_candidates("sta").contains(&"statistics"));
    }

    #[test]
    fn every_example_runs_in_the_calculator() {
        let mut names = BTreeSet::new();
        for entry in ENTRIES.iter() {
            assert!(
                CATEGORY_LIST
                    .iter()
                    .any(|category| category.id == entry.category),
                "{}",
                entry.name
            );
            assert!(
                crate::parser::is_builtin_function(entry.name),
                "{} is documented but isn't registered",
                entry.name
            );
            for name in entry.names() {
                assert!(
                    names.insert(normalized(name)),
                    "duplicate help alias {}",
                    name
                );
            }
            let result = evaluate(entry.example)
                .unwrap_or_else(|error| panic!("{}: {}: {}", entry.name, entry.example, error));
            assert!(
                result.is_some(),
                "{}: {} returned no value",
                entry.name,
                entry.example
            );
        }
        for category in CATEGORY_LIST.iter() {
            let result = evaluate(category.example)
                .unwrap_or_else(|error| panic!("{}: {}: {}", category.id, category.example, error));
            assert!(
                result.is_some(),
                "{}: {} returned no value",
                category.id,
                category.example
            );
        }
    }

    #[test]
    fn sample_examples_produce_expected_values() {
        for (name, expected) in [
            ("abs", 5.0),
            ("nCr", 35.0),
            ("powmod", 3.0),
            ("median", 3.0),
            ("norm", 5.0),
            ("sum", 20.0),
            ("gaussquad", 0.2),
        ] {
            let entry = entry_match(&normalized(name)).unwrap();
            let result = evaluate(entry.example).unwrap().unwrap().to_f64();
            assert!((result - expected).abs() < 1e-12, "{}: {}", name, result);
        }
    }

    #[test]
    fn catalogue_tracks_runtime_registries() {
        // A repository-level drift check supplements executing each documented
        // example, and is skipped when testing a standalone published CLI crate.
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/prelude");
        let (Ok(prelude), Ok(everyday)) = (
            std::fs::read_to_string(root.join("mod.rs")),
            std::fs::read_to_string(root.join("everyday.rs")),
        ) else {
            return;
        };
        let (_, registered_functions) = prelude.split_once("static ref UNARY_FUNCS").unwrap();
        let (registries, manually_registered) = registered_functions
            .split_once("pub fn is_prelude_func")
            .unwrap();
        let manually_registered = manually_registered
            .split_once("pub fn is_vector_func")
            .unwrap()
            .0;
        let registration = regex::Regex::new(r#"m\.insert\(\s*"([^"]+)""#).unwrap();
        let quoted = regex::Regex::new(r#""([^"]+)""#).unwrap();
        let direct_case = regex::Regex::new(r#""([^"]+)"\s*=>"#).unwrap();
        let names = registration
            .captures_iter(registries)
            .chain(quoted.captures_iter(manually_registered))
            .chain(direct_case.captures_iter(&everyday))
            .map(|capture| capture.get(1).unwrap().as_str());
        for name in names {
            assert!(
                entry_match(&normalized(name)).is_some(),
                "missing built-in help for {}",
                name
            );
        }
    }
}
