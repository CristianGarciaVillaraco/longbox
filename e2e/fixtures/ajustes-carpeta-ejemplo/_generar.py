#!/usr/bin/env python3
"""Regenera el PDF de ejemplo de este fixture si se pierde (no debería
pasar: añadir/escanear una carpeta raíz solo lee, nunca borra)."""
from pathlib import Path
from PIL import Image, ImageDraw

BASE = Path(__file__).parent


def make_page(label, size=(600, 850), color=(60, 90, 140)):
    img = Image.new("RGB", size, color=color)
    draw = ImageDraw.Draw(img)
    draw.rectangle([20, 20, size[0] - 20, size[1] - 20], outline=(255, 255, 255), width=4)
    draw.text((40, 40), label, fill=(255, 255, 255))
    return img


if __name__ == "__main__":
    d = BASE / "Vinland Saga"
    d.mkdir(exist_ok=True)
    pages = [make_page("Vinland Saga T1 - pagina 1"), make_page("Vinland Saga T1 - pagina 2")]
    pages[0].save(d / "Tomo 1.pdf", save_all=True, append_images=pages[1:])
    print("Fixture regenerado en", d)
