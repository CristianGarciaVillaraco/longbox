// Calcula (sin tocar disco ni base de datos) cómo quedaría cada id/ruta
// que hoy cuelga de una carpeta raíz si esa carpeta pasara a vivir en otra
// ubicación — para cuando el usuario mueve/renombra su carpeta de cómics
// en disco y quiere que la biblioteca (progreso, portadas, exclusiones)
// la siga sin perder nada. `commands::remap_root` valida el plan
// resultante (archivos presentes en la ruta nueva, sin colisiones) antes
// de pasarlo a `SqliteRepo::apply_root_remap`.
//
// Importante: `series.id` solo es una ruta de carpeta mientras el escaneo
// está siendo propuesto (ver `fs_scanner.rs`) — en cuanto el usuario
// confirma en "Añadir biblioteca", `AddLibraryPage.confirmAndSave` guarda
// el id de la serie como el NOMBRE que confirmó, no la ruta
// (`series_dtos_to_pairs`/`SeriesDto.id` en `commands.rs`). Así que para
// cualquier serie ya guardada, `plan.series` suele quedar vacío — es lo
// esperado, no un fallo — y lo único que de verdad se mueve es el tomo
// (su id/file_path, que sí siguen siendo rutas reales siempre).
use crate::ports::{LibraryContents, RootRemapPlan, SeriesRemap, TitleRemap};
use std::collections::HashSet;
use std::path::Path;

/// `None` si `id` no cuelga de `old_root` (ni es exactamente igual a
/// ella) — se deja intacto. Compara por componentes de ruta
/// (`Path::strip_prefix`), no por subcadena: una raíz hermana de nombre
/// parecido (`D:\comics2` contra `D:\comics`) nunca da falso positivo,
/// a diferencia de un `starts_with` de cadena.
fn rewrite_under_root(id: &str, old_root: &Path, new_root: &Path) -> Option<String> {
    let path = Path::new(id);
    if path == old_root {
        return Some(new_root.to_string_lossy().to_string());
    }
    let relative = path.strip_prefix(old_root).ok()?;
    Some(new_root.join(relative).to_string_lossy().to_string())
}

/// La portada de una serie puede ser: sin portada, una URL remota, una
/// ruta local dentro de la raíz que se está moviendo, o una ruta local
/// fuera de ella (el usuario la eligió aparte) — solo el tercer caso se
/// reescribe.
fn rewrite_cover(cover: &str, old_root: &Path, new_root: &Path) -> Option<String> {
    if cover.starts_with("http://") || cover.starts_with("https://") {
        return None;
    }
    rewrite_under_root(cover, old_root, new_root)
}

pub fn compute_root_remap_plan(
    old_root: &str,
    new_root: &str,
    library: &LibraryContents,
    excluded: &[String],
) -> RootRemapPlan {
    let old_root_path = Path::new(old_root);
    let new_root_path = Path::new(new_root);
    let mut series = Vec::new();
    let mut titles = Vec::new();

    for (s, title_rows) in library {
        let new_series_id = rewrite_under_root(&s.id, old_root_path, new_root_path);
        let new_cover = s
            .cover
            .as_ref()
            .and_then(|c| rewrite_cover(c, old_root_path, new_root_path));
        if let Some(new_id) = &new_series_id {
            series.push(SeriesRemap {
                old_id: s.id.clone(),
                new_id: new_id.clone(),
                new_cover,
            });
        }

        for (title, _progress) in title_rows {
            // Cada campo se reescribe por separado, sin asumir que
            // comparten el mismo prefijo (hoy siempre lo hacen, pero no
            // dejar nunca una fila a medias si algún día no fuera así).
            let new_id = rewrite_under_root(&title.id, old_root_path, new_root_path);
            let new_file_path = rewrite_under_root(&title.file_path, old_root_path, new_root_path);
            let new_title_series_id =
                rewrite_under_root(&title.series_id, old_root_path, new_root_path);

            if new_id.is_none() && new_file_path.is_none() && new_title_series_id.is_none() {
                continue;
            }
            titles.push(TitleRemap {
                old_id: title.id.clone(),
                new_id: new_id.unwrap_or_else(|| title.id.clone()),
                new_series_id: new_title_series_id.unwrap_or_else(|| title.series_id.clone()),
                new_file_path: new_file_path.unwrap_or_else(|| title.file_path.clone()),
            });
        }
    }

    let excluded_ids = excluded
        .iter()
        .filter_map(|id| {
            rewrite_under_root(id, old_root_path, new_root_path).map(|new_id| (id.clone(), new_id))
        })
        .collect();

    RootRemapPlan {
        old_root: old_root.to_string(),
        new_root: new_root.to_string(),
        series,
        titles,
        excluded_ids,
    }
}

/// Rutas nuevas que NO existen ya como archivo real en disco — validación
/// todo-o-nada: si esto no está vacío, el remap se aborta sin tocar la
/// base de datos.
pub fn missing_files(plan: &RootRemapPlan) -> Vec<String> {
    plan.titles
        .iter()
        .filter(|t| !Path::new(&t.new_file_path).is_file())
        .map(|t| t.new_file_path.clone())
        .collect()
}

/// Ids que el plan va a crear y que YA pertenecen, en la biblioteca
/// actual, a una fila que el plan NO va a tocar — indicio de que la
/// nueva ubicación se solapa con contenido ya catalogado de otra raíz.
pub fn colliding_ids(plan: &RootRemapPlan, library: &LibraryContents) -> Vec<String> {
    let moved_series_old: HashSet<&str> = plan.series.iter().map(|s| s.old_id.as_str()).collect();
    let moved_titles_old: HashSet<&str> = plan.titles.iter().map(|t| t.old_id.as_str()).collect();
    let existing_series_ids: HashSet<&str> = library.iter().map(|(s, _)| s.id.as_str()).collect();
    let existing_title_ids: HashSet<&str> = library
        .iter()
        .flat_map(|(_, ts)| ts.iter().map(|(t, _)| t.id.as_str()))
        .collect();

    let mut collisions = Vec::new();
    for s in &plan.series {
        if existing_series_ids.contains(s.new_id.as_str())
            && !moved_series_old.contains(s.new_id.as_str())
        {
            collisions.push(s.new_id.clone());
        }
    }
    for t in &plan.titles {
        if existing_title_ids.contains(t.new_id.as_str())
            && !moved_titles_old.contains(t.new_id.as_str())
        {
            collisions.push(t.new_id.clone());
        }
    }
    collisions
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::progress::Progress;
    use crate::domain::series::Series;
    use crate::domain::title::{FileFormat, ReadingDirection, Title};

    fn sample_title(id: &str, series_id: &str) -> Title {
        Title {
            id: id.to_string(),
            series_id: series_id.to_string(),
            file_path: id.to_string(),
            file_format: FileFormat::Pdf,
            original_filename: "tomo.pdf".to_string(),
            display_title: "tomo".to_string(),
            volume_number: None,
            reading_direction: ReadingDirection::LeftToRight,
            position: 0,
        }
    }

    fn sample_series(id: &str, cover: Option<&str>) -> Series {
        Series {
            id: id.to_string(),
            name: "Vagabond".to_string(),
            display_order: 0,
            cover: cover.map(|c| c.to_string()),
        }
    }

    #[test]
    fn rewrites_series_and_title_ids_file_paths_progress_and_excluded_under_the_old_root() {
        let series = sample_series(r"D:\comics\Vagabond", None);
        let title = sample_title(r"D:\comics\Vagabond\Tomo 1.pdf", r"D:\comics\Vagabond");
        let library = vec![(series, vec![(title, None::<Progress>)])];
        let excluded = vec![r"D:\comics\Vagabond\Tomo descartado.pdf".to_string()];

        let plan = compute_root_remap_plan(r"D:\comics", r"E:\biblioteca", &library, &excluded);

        assert_eq!(plan.series.len(), 1);
        assert_eq!(plan.series[0].new_id, r"E:\biblioteca\Vagabond");
        assert_eq!(plan.titles.len(), 1);
        assert_eq!(plan.titles[0].new_id, r"E:\biblioteca\Vagabond\Tomo 1.pdf");
        assert_eq!(
            plan.titles[0].new_file_path,
            r"E:\biblioteca\Vagabond\Tomo 1.pdf"
        );
        assert_eq!(plan.titles[0].new_series_id, r"E:\biblioteca\Vagabond");
        assert_eq!(
            plan.excluded_ids,
            vec![(
                r"D:\comics\Vagabond\Tomo descartado.pdf".to_string(),
                r"E:\biblioteca\Vagabond\Tomo descartado.pdf".to_string(),
            )]
        );
    }

    /// El id de una serie YA guardada (tras confirmar en la UI) es el
    /// nombre que eligió el usuario, no una ruta — solo los tomos siguen
    /// siendo rutas reales. El plan debe seguir reescribiendo esos tomos
    /// aunque la serie en sí no coincida con ningún prefijo de ruta.
    #[test]
    fn rewrites_titles_even_when_the_saved_series_id_is_a_name_not_a_path() {
        let series = sample_series("Vagabond", None);
        let title = sample_title(r"D:\comics\Vagabond\Tomo 1.pdf", "Vagabond");
        let library = vec![(series, vec![(title, None::<Progress>)])];

        let plan = compute_root_remap_plan(r"D:\comics", r"E:\biblioteca", &library, &[]);

        assert!(
            plan.series.is_empty(),
            "el id de la serie no es una ruta, no debía coincidir"
        );
        assert_eq!(plan.titles.len(), 1);
        assert_eq!(plan.titles[0].new_id, r"E:\biblioteca\Vagabond\Tomo 1.pdf");
        assert_eq!(
            plan.titles[0].new_file_path,
            r"E:\biblioteca\Vagabond\Tomo 1.pdf"
        );
        assert_eq!(
            plan.titles[0].new_series_id, "Vagabond",
            "el series_id debía quedarse igual, no es una ruta"
        );
    }

    #[test]
    fn leaves_a_sibling_root_with_a_similar_name_untouched() {
        let series = sample_series(r"D:\comics2\Vagabond", None);
        let title = sample_title(r"D:\comics2\Vagabond\Tomo 1.pdf", r"D:\comics2\Vagabond");
        let library = vec![(series, vec![(title, None::<Progress>)])];

        let plan = compute_root_remap_plan(r"D:\comics", r"E:\biblioteca", &library, &[]);

        assert!(plan.series.is_empty());
        assert!(plan.titles.is_empty());
    }

    #[test]
    fn leaves_cover_untouched_when_it_is_a_remote_url() {
        let series = sample_series(r"D:\comics\Vagabond", Some("https://example.com/cover.jpg"));
        let library = vec![(series, vec![])];

        let plan = compute_root_remap_plan(r"D:\comics", r"E:\biblioteca", &library, &[]);

        assert_eq!(plan.series.len(), 1);
        assert_eq!(plan.series[0].new_cover, None);
    }

    #[test]
    fn leaves_cover_untouched_when_it_is_a_local_path_outside_the_root() {
        let series = sample_series(r"D:\comics\Vagabond", Some(r"D:\otras-portadas\v.jpg"));
        let library = vec![(series, vec![])];

        let plan = compute_root_remap_plan(r"D:\comics", r"E:\biblioteca", &library, &[]);

        assert_eq!(plan.series[0].new_cover, None);
    }

    #[test]
    fn rewrites_cover_when_it_is_a_local_path_inside_the_root() {
        let series = sample_series(r"D:\comics\Vagabond", Some(r"D:\comics\Vagabond\cover.jpg"));
        let library = vec![(series, vec![])];

        let plan = compute_root_remap_plan(r"D:\comics", r"E:\biblioteca", &library, &[]);

        assert_eq!(
            plan.series[0].new_cover,
            Some(r"E:\biblioteca\Vagabond\cover.jpg".to_string())
        );
    }

    #[test]
    fn missing_files_reports_titles_whose_new_path_does_not_exist_on_disk() {
        let dir = tempfile::tempdir().unwrap();
        let present = dir.path().join("presente.pdf");
        std::fs::write(&present, b"%PDF-1.4 fake").unwrap();
        let missing = dir.path().join("ausente.pdf");

        let plan = RootRemapPlan {
            old_root: "old".to_string(),
            new_root: "new".to_string(),
            series: vec![],
            titles: vec![
                TitleRemap {
                    old_id: "a".to_string(),
                    new_id: "a-nuevo".to_string(),
                    new_series_id: "s".to_string(),
                    new_file_path: present.to_string_lossy().to_string(),
                },
                TitleRemap {
                    old_id: "b".to_string(),
                    new_id: "b-nuevo".to_string(),
                    new_series_id: "s".to_string(),
                    new_file_path: missing.to_string_lossy().to_string(),
                },
            ],
            excluded_ids: vec![],
        };

        assert_eq!(
            missing_files(&plan),
            vec![missing.to_string_lossy().to_string()]
        );
    }

    #[test]
    fn colliding_ids_flags_a_new_id_that_already_belongs_to_an_unrelated_series_or_title() {
        let moved_series = sample_series(r"D:\comics\Vagabond", None);
        let moved_title = sample_title(r"D:\comics\Vagabond\Tomo 1.pdf", r"D:\comics\Vagabond");
        let unrelated_series = sample_series(r"E:\biblioteca\Vagabond", None);
        let unrelated_title = sample_title(
            r"E:\biblioteca\Vagabond\Tomo 1.pdf",
            r"E:\biblioteca\Vagabond",
        );
        let library = vec![
            (moved_series, vec![(moved_title, None::<Progress>)]),
            (unrelated_series, vec![(unrelated_title, None::<Progress>)]),
        ];

        let plan = compute_root_remap_plan(r"D:\comics", r"E:\biblioteca", &library, &[]);

        let collisions = colliding_ids(&plan, &library);
        assert_eq!(collisions.len(), 2);
        assert!(collisions.contains(&r"E:\biblioteca\Vagabond".to_string()));
        assert!(collisions.contains(&r"E:\biblioteca\Vagabond\Tomo 1.pdf".to_string()));
    }

    #[test]
    fn colliding_ids_is_empty_for_a_normal_non_overlapping_remap() {
        let series = sample_series(r"D:\comics\Vagabond", None);
        let title = sample_title(r"D:\comics\Vagabond\Tomo 1.pdf", r"D:\comics\Vagabond");
        let library = vec![(series, vec![(title, None::<Progress>)])];

        let plan = compute_root_remap_plan(r"D:\comics", r"E:\biblioteca", &library, &[]);

        assert!(colliding_ids(&plan, &library).is_empty());
    }
}
