#!/usr/bin/env python3
"""Genera las carpetas/zips/PDFs de prueba para el import por arrastrar y
soltar de Longbox. Se ejecuta para dejar los fixtures listos; no toca la
app ni la base de datos, solo crea archivos en disco bajo esta carpeta,
para que el usuario los arrastre a mano sobre la ventana.

Progresión de casos (de más simple a más compuesto):
  01 - carpeta con PDF directo (básico, sin zip)
  02 - carpeta con un zip dentro, y ese zip trae un PDF ya empaquetado
  03 - carpeta de carpetas: cada subcarpeta trae un zip, y cada zip trae
       un formato final distinto (pdf, cbz, fotos sueltas de varios tipos)
  04 - lo mismo que 03, pero todo envuelto en un .zip exterior (se arrastra
       el .zip, no una carpeta)
  05 - orden: tomos y páginas numerados sin padding (1..12), para
       comprobar que no se ordenan como texto (1,10,11,12,2,3...)
"""
import io
import os
import shutil
import zipfile
from pathlib import Path

from PIL import Image, ImageDraw

BASE = Path(__file__).parent


def make_page(label: str, size=(600, 850), color=(60, 90, 140)):
    img = Image.new("RGB", size, color=color)
    draw = ImageDraw.Draw(img)
    draw.rectangle([20, 20, size[0] - 20, size[1] - 20], outline=(255, 255, 255), width=4)
    draw.text((40, 40), label, fill=(255, 255, 255))
    return img


def write_image(path: Path, label: str, fmt="JPEG", color=(60, 90, 140)):
    path.parent.mkdir(parents=True, exist_ok=True)
    make_page(label, color=color).save(path, fmt)


def write_pdf(path: Path, labels: list[str]):
    path.parent.mkdir(parents=True, exist_ok=True)
    pages = [make_page(label) for label in labels]
    pages[0].save(path, save_all=True, append_images=pages[1:])


def zip_dir(src_dir: Path, zip_path: Path):
    zip_path.parent.mkdir(parents=True, exist_ok=True)
    with zipfile.ZipFile(zip_path, "w", zipfile.ZIP_DEFLATED) as zf:
        for root, _dirs, files in os.walk(src_dir):
            for f in files:
                full = Path(root) / f
                zf.write(full, full.relative_to(src_dir))


def zip_files(entries: dict, zip_path: Path):
    zip_path.parent.mkdir(parents=True, exist_ok=True)
    with zipfile.ZipFile(zip_path, "w", zipfile.ZIP_DEFLATED) as zf:
        for name, data in entries.items():
            zf.writestr(name, data)


def pdf_bytes(labels: list[str]) -> bytes:
    pages = [make_page(label) for label in labels]
    buf = io.BytesIO()
    pages[0].save(buf, format="PDF", save_all=True, append_images=pages[1:])
    return buf.getvalue()


def reset():
    for child in BASE.iterdir():
        if child.name in ("_generar.py", "GUIA.md"):
            continue
        shutil.rmtree(child) if child.is_dir() else child.unlink()


# ---------------------------------------------------------------------------
# 01 — carpeta con PDF directo, sin zip (básico)
# ---------------------------------------------------------------------------
def build_01():
    d = BASE / "01-carpeta-con-pdf" / "Dr. Stone"
    write_pdf(d / "Tomo 1.pdf", ["Dr. Stone T1 - pagina 1", "Dr. Stone T1 - pagina 2"])
    write_pdf(d / "Tomo 2.pdf", ["Dr. Stone T2 - pagina 1", "Dr. Stone T2 - pagina 2"])


# ---------------------------------------------------------------------------
# 02 — carpeta con un zip dentro, y ese zip trae un PDF ya empaquetado
#      (no imágenes: se extrae el zip y el PDF queda tal cual, sin pasar
#      por el empaquetado de imágenes)
# ---------------------------------------------------------------------------
def build_02():
    root = BASE / "02-carpeta-con-zip-de-pdf" / "Oyasumi Punpun"
    pdf_data = pdf_bytes(["Oyasumi Punpun T1 - pagina 1", "Oyasumi Punpun T1 - pagina 2"])
    zip_files({"Tomo 1.pdf": pdf_data}, root / "Tomo 1.zip")


# ---------------------------------------------------------------------------
# 03 — carpeta de carpetas: 3 subcarpetas, cada una con su zip, y cada zip
#      con un formato final distinto:
#        Tomo 1 -> zip que trae un PDF ya empaquetado
#        Tomo 2 -> zip que trae un .cbz ya empaquetado (formato final típico)
#        Tomo 3 -> zip que trae fotos sueltas de varios tipos (jpg/png/gif/webp/bmp)
# ---------------------------------------------------------------------------
def build_03(target: Path):
    # Tomo 1: zip -> pdf final
    pdf_data = pdf_bytes(["Vagabond T1 - pagina 1", "Vagabond T1 - pagina 2"])
    zip_files({"Tomo 1.pdf": pdf_data}, target / "Tomo 1" / "Tomo 1.zip")

    # Tomo 2: zip -> cbz final (un cbz real es, por dentro, un zip con
    # imágenes de página; aquí basta con que exista y tenga esa extensión:
    # el import NO debe tocarlo, es formato final igual que el pdf).
    cbz_inner = io.BytesIO()
    with zipfile.ZipFile(cbz_inner, "w", zipfile.ZIP_DEFLATED) as zf:
        buf = io.BytesIO()
        make_page("Vagabond T2 - pagina 1").save(buf, "JPEG")
        zf.writestr("p1.jpg", buf.getvalue())
    zip_files({"Tomo 2.cbz": cbz_inner.getvalue()}, target / "Tomo 2" / "Tomo 2.zip")

    # Tomo 3: zip -> fotos sueltas de varios tipos (se deben empaquetar en 1 PDF)
    photos = {}
    for name, fmt, color in [
        ("p1.jpg", "JPEG", (60, 90, 140)),
        ("p2.png", "PNG", (140, 60, 90)),
        ("p3.gif", "GIF", (90, 140, 60)),
        ("p4.webp", "WEBP", (140, 140, 60)),
        ("p5.bmp", "BMP", (60, 140, 140)),
    ]:
        buf = io.BytesIO()
        make_page(f"Vagabond T3 - {name}", color=color).save(buf, fmt)
        photos[name] = buf.getvalue()
    zip_files(photos, target / "Tomo 3" / "Tomo 3.zip")


def build_03_case():
    build_03(BASE / "03-carpeta-de-carpetas-con-zip" / "Vagabond")


# ---------------------------------------------------------------------------
# 04 — lo mismo que el caso 03, pero envuelto en un .zip exterior: se
#      arrastra directamente el ARCHIVO .zip, no una carpeta.
# ---------------------------------------------------------------------------
def build_04():
    staging = BASE / "_build" / "04"
    if staging.exists():
        shutil.rmtree(staging)
    build_03(staging / "Vagabond")
    zip_dir(staging, BASE / "04-zip-de-todo-lo-anterior" / "Vagabond.zip")
    shutil.rmtree(staging)


# ---------------------------------------------------------------------------
# 05 — orden: tomos y páginas numerados sin padding (1..12), para comprobar
#      que no se ordenan como texto plano (1, 10, 11, 12, 2, 3...)
# ---------------------------------------------------------------------------
def build_05():
    # 5a: lista de tomos — carpeta con 12 PDFs ya empaquetados, "Tomo 1".."Tomo 12"
    tomos_dir = BASE / "05-orden-tomos-y-paginas" / "05a-orden-de-tomos" / "Kingdom"
    for n in range(1, 13):
        write_pdf(tomos_dir / f"Tomo {n}.pdf", [f"Kingdom T{n} - pagina 1"])

    # 5b: orden de páginas — carpeta de fotos sueltas "pagina 1".."pagina 12"
    # (sin ceros de relleno), a empaquetar en 1 PDF y comprobar el orden.
    paginas_dir = BASE / "05-orden-tomos-y-paginas" / "05b-orden-de-paginas" / "Kingdom - sin empaquetar"
    for n in range(1, 13):
        write_image(paginas_dir / f"pagina {n}.jpg", f"Kingdom - pagina {n}")


if __name__ == "__main__":
    reset()
    build_01()
    build_02()
    build_03_case()
    build_04()
    build_05()
    build_dir = BASE / "_build"
    if build_dir.exists():
        shutil.rmtree(build_dir)
    print("Fixtures generados en", BASE)
