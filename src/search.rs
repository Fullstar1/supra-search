use anyhow::{Context, Result};
use fastembed::{EmbeddingModel, TextEmbedding, TextInitOptions};
use serde::{Deserialize, Serialize};
use std::{fs, path::PathBuf};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Note {
    pub title: String,
    pub body: String,
    pub tags: Vec<String>,
    pub source: String,
    pub created: String,
}

pub struct IndexedNote {
    pub note: Note,
    pub vector: Vec<f32>,
}

pub struct Hit {
    pub title: String,
    pub snippet: String,
    pub meta: String,
}

pub fn make_model() -> Result<TextEmbedding> {
    TextEmbedding::try_new(
        TextInitOptions::new(EmbeddingModel::MultilingualE5Small)
            .with_show_download_progress(true),
    )
    .context("Не удалось загрузить embedding-модель")
}

pub fn storage_path() -> PathBuf {
    dirs::data_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("sled")
        .join("notes.json")
}

pub fn load_notes() -> Vec<Note> {
    fs::read_to_string(storage_path())
        .ok()
        .and_then(|raw| serde_json::from_str::<Vec<Note>>(&raw).ok())
        .filter(|notes| !notes.is_empty())
        .unwrap_or_else(seed_notes)
}

pub fn save_notes(indexed: &[IndexedNote]) -> Result<()> {
    let path = storage_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let plain: Vec<&Note> = indexed.iter().map(|entry| &entry.note).collect();
    fs::write(path, serde_json::to_string_pretty(&plain)?)?;
    Ok(())
}

pub fn index_note(model: &mut TextEmbedding, note: Note) -> Result<IndexedNote> {
    let passage = format!("passage: {} {}", note.title, note.body);
    let mut vectors = model.embed(vec![passage], None)?;
    let vector = vectors.pop().context("Модель вернула пустой вектор")?;
    Ok(IndexedNote { note, vector })
}

pub fn new_note(title: &str, body: &str, source: &str) -> Note {
    Note {
        title: title.to_string(),
        body: body.to_string(),
        tags: Vec::new(),
        source: source.to_string(),
        created: "сегодня".to_string(),
    }
}

pub fn search(
    indexed: &[IndexedNote],
    model: &mut TextEmbedding,
    query: &str,
    semantic: bool,
) -> Vec<Hit> {
    let query = query.trim();
    if query.is_empty() {
        return indexed
            .iter()
            .take(40)
            .map(|entry| to_hit(entry, "документ из локальной библиотеки"))
            .collect();
    }

    if semantic {
        if let Ok(mut vector) = model.embed(vec![format!("query: {query}")], None) {
            if let Some(query_vector) = vector.pop() {
                let mut scored: Vec<(f32, &IndexedNote)> = indexed
                    .iter()
                    .map(|entry| (cosine(&query_vector, &entry.vector), entry))
                    .filter(|(score, _)| *score > 0.18)
                    .collect();
                scored.sort_by(|a, b| b.0.total_cmp(&a.0));
                if !scored.is_empty() {
                    return scored
                        .into_iter()
                        .take(30)
                        .map(|(score, entry)| {
                            to_hit(entry, &format!("смысловая близость {score:.2}"))
                        })
                        .collect();
                }
            }
        }
    }

    keyword_search(indexed, query)
}

fn keyword_search(indexed: &[IndexedNote], query: &str) -> Vec<Hit> {
    let tokens: Vec<String> = query
        .to_lowercase()
        .split_whitespace()
        .map(|token| token.trim_matches(|c: char| !c.is_alphanumeric()).to_string())
        .filter(|token| token.len() > 1)
        .collect();

    let mut scored: Vec<(usize, &IndexedNote)> = indexed
        .iter()
        .filter_map(|entry| {
            let haystack = format!(
                "{} {} {}",
                entry.note.title,
                entry.note.body,
                entry.note.tags.join(" ")
            )
            .to_lowercase();
            let hits = tokens.iter().filter(|token| haystack.contains(token.as_str())).count();
            (hits > 0).then_some((hits, entry))
        })
        .collect();

    scored.sort_by(|a, b| b.0.cmp(&a.0));
    scored
        .into_iter()
        .take(30)
        .map(|(hits, entry)| to_hit(entry, &format!("{hits} точных совпадений")))
        .collect()
}

fn to_hit(entry: &IndexedNote, meta: &str) -> Hit {
    Hit {
        title: entry.note.title.clone(),
        snippet: snippet(&entry.note.body),
        meta: meta.to_string(),
    }
}

fn snippet(body: &str) -> String {
    let flat = body.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() > 185 {
        format!("{}…", flat.chars().take(185).collect::<String>())
    } else {
        flat
    }
}

fn cosine(a: &[f32], b: &[f32]) -> f32 {
    if a.len() != b.len() || a.is_empty() {
        return 0.0;
    }
    let dot: f32 = a.iter().zip(b).map(|(x, y)| x * y).sum();
    let aa: f32 = a.iter().map(|x| x * x).sum::<f32>().sqrt();
    let bb: f32 = b.iter().map(|y| y * y).sum::<f32>().sqrt();
    if aa == 0.0 || bb == 0.0 { 0.0 } else { dot / (aa * bb) }
}

fn seed_notes() -> Vec<Note> {
    vec![
        Note {
            title: "Добро пожаловать в sled".to_string(),
            body: "Этот файл создаётся при первом запуске. Добавьте заметку в поле ниже или загрузите готовый .txt. Всё хранится в папке данных приложения и никуда не отправляется.".to_string(),
            tags: vec!["старт".to_string()],
            source: "Заметка".to_string(),
            created: "сегодня".to_string(),
        },
        Note {
            title: "Как работает локальный поиск".to_string(),
            body: "Ключевой режим ищет точные слова по заголовку, тексту и тегам. Семантический режим считает эмбеддинги через multilingual-e5-small и сравнивает их по косинусной близости. Модель загружается один раз при первом запуске.".to_string(),
            tags: vec!["Rust".to_string(), "поиск".to_string()],
            source: "Заметка".to_string(),
            created: "сегодня".to_string(),
        },
        Note {
            title: "Приватность по умолчанию".to_string(),
            body: "В приложении нет аккаунтов, телеметрии и облачной синхронизации. Заметки, индекс и модель остаются на вашем диске. Отключите интернет после первой загрузки модели — поиск продолжит работать.".to_string(),
            tags: vec!["приватность".to_string()],
            source: "Заметка".to_string(),
            created: "сегодня".to_string(),
        },
    ]
}
