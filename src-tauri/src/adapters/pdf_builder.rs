use crate::ports::PdfBuilder;
use printpdf::{Image, ImageTransform, Mm, PdfDocument};
use std::fs;
use std::io::BufWriter;
use std::path::Path;

pub struct ImagePdfBuilder;

const IMAGE_EXTENSIONS: [&str; 6] = ["jpg", "jpeg", "png", "gif", "webp", "bmp"];
const DPI: f32 = 96.0;

fn is_image(name: &str) -> bool {
    Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| IMAGE_EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()))
        .unwrap_or(false)
}

/// Mismo criterio de orden natural que el escaneo de la biblioteca: el
/// primer número del nombre de archivo manda, para que "pagina10" no
/// quede antes que "pagina2".
fn extract_leading_number(stem: &str) -> Option<u32> {
    let mut digits = String::new();
    let mut started = false;
    for ch in stem.chars() {
        if ch.is_ascii_digit() {
            digits.push(ch);
            started = true;
        } else if started {
            break;
        }
    }
    if digits.is_empty() {
        None
    } else {
        digits.parse().ok()
    }
}

fn sanitize_path_segment(name: &str) -> String {
    name.chars()
        .map(|c| if r#"/\:*?"<>|"#.contains(c) { '_' } else { c })
        .collect()
}

impl PdfBuilder for ImagePdfBuilder {
    fn list_images(&self, folder: &str) -> Result<Vec<String>, String> {
        let dir = Path::new(folder);
        if !dir.is_dir() {
            return Err(format!("{folder} no es una carpeta válida"));
        }
        let mut names: Vec<String> = fs::read_dir(dir)
            .map_err(|e| e.to_string())?
            .filter_map(|e| e.ok())
            .filter(|e| e.file_type().map(|t| t.is_file()).unwrap_or(false))
            .map(|e| e.file_name().to_string_lossy().to_string())
            .filter(|name| is_image(name))
            .collect();
        names.sort_by(
            |a, b| match (extract_leading_number(a), extract_leading_number(b)) {
                (Some(x), Some(y)) => x.cmp(&y).then_with(|| a.cmp(b)),
                (Some(_), None) => std::cmp::Ordering::Less,
                (None, Some(_)) => std::cmp::Ordering::Greater,
                (None, None) => a.cmp(b),
            },
        );
        Ok(names)
    }

    /// Cada página del PDF resultante tiene el tamaño físico de su imagen
    /// de origen a 96dpi y la imagen se embebe a su resolución completa
    /// (vía `image` + `printpdf`, sin recomprimir ni reescalar) — así no
    /// se pierde nitidez por el camino.
    fn build_pdf(
        &self,
        folder: &str,
        group_name: &str,
        file_names: &[String],
    ) -> Result<String, String> {
        if file_names.is_empty() {
            return Err("el tomo no tiene páginas".into());
        }
        let dir = Path::new(folder);

        let mut pages = Vec::with_capacity(file_names.len());
        for file_name in file_names {
            let path = dir.join(file_name);
            let bytes = fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            let dynamic_image =
                image::load_from_memory(&bytes).map_err(|e| format!("{}: {e}", path.display()))?;
            let width_mm = dynamic_image.width() as f32 / DPI * 25.4;
            let height_mm = dynamic_image.height() as f32 / DPI * 25.4;
            pages.push((dynamic_image, width_mm, height_mm));
        }

        let (_, first_w, first_h) = &pages[0];
        let (doc, first_page, first_layer) =
            PdfDocument::new(group_name, Mm(*first_w), Mm(*first_h), "Página 1");

        let mut layer_ids = vec![(first_page, first_layer)];
        for (i, (_, w, h)) in pages.iter().enumerate().skip(1) {
            let (page, layer) = doc.add_page(Mm(*w), Mm(*h), format!("Página {}", i + 1));
            layer_ids.push((page, layer));
        }

        for ((dynamic_image, _, _), (page_id, layer_id)) in pages.iter().zip(layer_ids) {
            let layer = doc.get_page(page_id).get_layer(layer_id);
            let image = Image::from_dynamic_image(dynamic_image);
            image.add_to_layer(
                layer,
                ImageTransform {
                    dpi: Some(DPI),
                    ..Default::default()
                },
            );
        }

        let output_path = dir.join(format!("{}.pdf", sanitize_path_segment(group_name)));
        let file = fs::File::create(&output_path).map_err(|e| e.to_string())?;
        doc.save(&mut BufWriter::new(file))
            .map_err(|e| e.to_string())?;

        Ok(output_path.to_string_lossy().to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_fake_jpeg(path: &Path, width: u32, height: u32) {
        let img = image::RgbImage::from_pixel(width, height, image::Rgb([200, 120, 60]));
        img.save(path).unwrap();
    }

    #[test]
    fn lists_images_in_natural_order() {
        let dir = tempfile::tempdir().unwrap();
        write_fake_jpeg(&dir.path().join("pagina10.png"), 4, 4);
        write_fake_jpeg(&dir.path().join("pagina2.png"), 4, 4);
        fs::write(dir.path().join("notas.txt"), b"no es imagen").unwrap();

        let names = ImagePdfBuilder
            .list_images(dir.path().to_str().unwrap())
            .unwrap();

        assert_eq!(names, vec!["pagina2.png", "pagina10.png"]);
    }

    #[test]
    fn builds_a_pdf_with_one_page_per_image() {
        let dir = tempfile::tempdir().unwrap();
        write_fake_jpeg(&dir.path().join("p1.png"), 300, 400);
        write_fake_jpeg(&dir.path().join("p2.png"), 300, 400);

        let path = ImagePdfBuilder
            .build_pdf(
                dir.path().to_str().unwrap(),
                "Tomo 1",
                &["p1.png".to_string(), "p2.png".to_string()],
            )
            .unwrap();

        assert!(Path::new(&path).exists());
        let bytes = fs::read(&path).unwrap();
        assert!(bytes.starts_with(b"%PDF"));
    }
}
