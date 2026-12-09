slint::include_modules!();

mod search;

use anyhow::Result;
use fastembed::TextEmbedding;
use search::{Hit, IndexedNote};
use slint::{ModelRc, VecModel};
use std::{cell::RefCell, fs, rc::Rc};

fn rows(hits: Vec<Hit>) -> ModelRc<NoteRow> {
    let rows = hits
        .into_iter()
        .map(|hit| NoteRow {
            title: hit.title.into(),
            snippet: hit.snippet.into(),
            meta: hit.meta.into(),
        })
        .collect::<Vec<_>>();
    ModelRc::new(VecModel::from(rows))
}

fn refresh(
    ui: &AppWindow,
    index: &Rc<RefCell<Vec<IndexedNote>>>,
    model: &Rc<RefCell<TextEmbedding>>,
) {
    let query = ui.get_query().to_string();
    let semantic = ui.get_semantic_mode();
    let hits = search::search(&index.borrow(), &mut model.borrow_mut(), &query, semantic);
    ui.set_results(rows(hits));
    let mode = if semantic { "по смыслу" } else { "по ключам" };
    ui.set_status(format!("Режим: {mode}. Всё остаётся на этом устройстве.").into());
}

fn main() -> Result<()> {
    let mut model = search::make_model()?;
    let saved = search::load_notes();
    let mut indexed = Vec::with_capacity(saved.len());

    for note in saved {
        match search::index_note(&mut model, note) {
            Ok(entry) => indexed.push(entry),
            Err(error) => eprintln!("Пропущена заметка: {error:?}"),
        }
    }

    let index = Rc::new(RefCell::new(indexed));
    let model = Rc::new(RefCell::new(model));
    let app = AppWindow::new()?;
    let weak = app.as_weak();

    refresh(&app, &index, &model);

    {
        let index = index.clone();
        let model = model.clone();
        let weak = weak.clone();
        app.on_search(move |_query| {
            if let Some(ui) = weak.upgrade() {
                refresh(&ui, &index, &model);
            }
        });
    }

    {
        let index = index.clone();
        let model = model.clone();
        let weak = weak.clone();
        app.on_set_mode(move |semantic| {
            if let Some(ui) = weak.upgrade() {
                ui.set_semantic_mode(semantic);
                refresh(&ui, &index, &model);
            }
        });
    }

    {
        let index = index.clone();
        let model = model.clone();
        let weak = weak.clone();
        app.on_add_note(move || {
            let Some(ui) = weak.upgrade() else { return };
            let title = ui.get_draft_title().to_string();
            let body = ui.get_draft_body().to_string();

            if body.trim().is_empty() {
                ui.set_status("Добавьте хотя бы одну мысль в новую заметку.".into());
                return;
            }

            let title = if title.trim().is_empty() {
                "Без названия"
            } else {
                title.trim()
            };
            let note = search::new_note(title, body.trim(), "Заметка");

            let indexed_note = search::index_note(&mut model.borrow_mut(), note);
            if let Ok(entry) = indexed_note {
                index.borrow_mut().insert(0, entry);
                let _ = search::save_notes(&index.borrow());
                ui.set_draft_title("".into());
                ui.set_draft_body("".into());
                ui.set_status("Заметка добавлена. Индекс обновлён локально.".into());
                refresh(&ui, &index, &model);
            }
        });
    }

    {
        let index = index.clone();
        let model = model.clone();
        let weak = weak.clone();
        app.on_import_files(move || {
            let Some(ui) = weak.upgrade() else { return };
            let Some(paths) = rfd::FileDialog::new()
                .add_filter("Текст", &["txt", "md"])
                .pick_files()
            else {
                return;
            };

            let mut added = 0usize;
            for path in paths {
                let Ok(body) = fs::read_to_string(&path) else {
                    continue;
                };
                if body.trim().is_empty() {
                    continue;
                }
                let title = path
                    .file_stem()
                    .and_then(|name| name.to_str())
                    .unwrap_or("Импорт")
                    .to_string();
                let extension = path
                    .extension()
                    .and_then(|ext| ext.to_str())
                    .unwrap_or("txt")
                    .to_uppercase();
                let note = search::new_note(&title, &body, &format!(".{extension}"));

                let indexed_note = search::index_note(&mut model.borrow_mut(), note);
                if let Ok(entry) = indexed_note {
                    index.borrow_mut().insert(0, entry);
                    added += 1;
                }
            }

            if added > 0 {
                let _ = search::save_notes(&index.borrow());
                refresh(&ui, &index, &model);
                ui.set_status(format!("Импортировано файлов: {added}. Всё локально.").into());
            }
        });
    }

    app.run()?;
    Ok(())
}
